//! Open documents: a data table with the name shown in the documents panel, and how it is
//! saved. Kept apart from the window so that it can be tested.

use std::path::{Path, PathBuf};

use openucl_data::{Cell, Table};

pub struct Document {
    /// Unique among the open documents.
    pub name: String,
    /// The file it was read from or last saved to; None for a document never saved.
    pub path: Option<PathBuf>,
    /// Worksheet it was read from, when the workbook has several.
    pub sheet: Option<String>,
    pub table: Table,
    /// Changes not saved yet.
    pub modified: bool,
}

impl Document {
    /// Same file and same sheet: opening it again selects it instead.
    pub fn is_source(&self, path: &Path, sheet: Option<&str>) -> bool {
        self.path.as_deref() == Some(path) && self.sheet.as_deref() == sheet
    }

    /// Save writes back only to the formats OpenUCL writes; a .xls file needs Save As.
    pub fn can_save_in_place(&self) -> bool {
        self.path.as_deref().and_then(Format::of).is_some()
    }
}

/// "file.xlsx" or, for one sheet of a workbook with several, "file.xlsx [sheet]".
pub fn base_name(path: &Path, sheet: Option<&str>) -> String {
    let file =
        path.file_name().map_or_else(|| path.display().to_string(), |f| f.to_string_lossy().into_owned());
    match sheet {
        Some(sheet) => format!("{file} [{sheet}]"),
        None => file,
    }
}

/// `wanted`, or `wanted (2)`, `wanted (3)`... the first one no open document has.
pub fn unique_name<'a>(wanted: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let free = |name: &str| !taken.clone().any(|t| t == name);
    if free(wanted) {
        return wanted.to_string();
    }
    (2..).map(|i| format!("{wanted} ({i})")).find(|name| free(name)).expect("an unused number exists")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Xlsx,
    Csv,
}

impl Format {
    /// The format is the extension, so a saved file is always what its name says.
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_string_lossy().to_lowercase().as_str() {
            "xlsx" => Some(Self::Xlsx),
            "csv" => Some(Self::Csv),
            _ => None,
        }
    }
}

/// Writes the table as the extension says. The file is written beside the target and then
/// renamed over it, so a failure never leaves half a file.
pub fn save(table: &Table, sheet: Option<&str>, path: &Path) -> Result<(), String> {
    let format = Format::of(path).ok_or("OpenUCL saves .xlsx or .csv files: choose one of the two.")?;
    let partial = path.with_extension("openucl-partial");
    let written = match format {
        Format::Xlsx => write_xlsx(table, sheet, &partial),
        Format::Csv => std::fs::write(&partial, csv(table)).map_err(|e| e.to_string()),
    };
    let result = written.and_then(|()| std::fs::rename(&partial, path).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result.map_err(|e| format!("{}: {e}", path.display()))
}

fn write_xlsx(table: &Table, sheet: Option<&str>, path: &Path) -> Result<(), String> {
    use rust_xlsxwriter::{Format as Style, Workbook};
    let fail = |e: rust_xlsxwriter::XlsxError| e.to_string();
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    // Excel refuses some sheet names; the data matter more than the name.
    if worksheet.set_name(sheet.unwrap_or("Data")).is_err() {
        worksheet.set_name("Data").map_err(fail)?;
    }
    let bold = Style::new().set_bold();
    for (column, name) in table.columns.iter().enumerate() {
        worksheet.write_string_with_format(0, column as u16, name, &bold).map_err(fail)?;
    }
    for (row, cells) in table.rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let (row, column) = (row as u32 + 1, column as u16);
            match cell {
                Cell::Number(v) => worksheet.write_number(row, column, *v).map(|_| ()),
                Cell::Text(t) => worksheet.write_string(row, column, t).map(|_| ()),
                Cell::Empty => Ok(()),
            }
            .map_err(fail)?;
        }
    }
    workbook.save(path).map_err(fail)
}

/// Comma-separated, decimal point, quotes where needed: what `Table::read` reads back.
fn csv(table: &Table) -> String {
    let field = |text: &str| {
        if text.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text.to_string()
        }
    };
    let mut out = table.columns.iter().map(|c| field(c)).collect::<Vec<_>>().join(",");
    out.push('\n');
    for row in &table.rows {
        out.push_str(&row.iter().map(|c| field(&display(c))).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

/// The shortest text that reads back as the same number.
pub fn display(cell: &Cell) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Number(v) => v.to_string(),
        Cell::Text(t) => t.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openucl_data::TableOptions;

    fn table() -> Table {
        Table {
            columns: vec!["Zn".into(), "Zone, name".into()],
            rows: vec![
                vec![Cell::Number(0.0030725), Cell::Text("Basin \"Trough\"".into())],
                vec![Cell::Empty, Cell::Text("A".into())],
            ],
        }
    }

    #[test]
    fn names_are_unique_and_say_the_sheet() {
        let taken = ["a.xls", "a.xls (2)"];
        assert_eq!(unique_name("a.xls", taken.iter().copied()), "a.xls (3)");
        assert_eq!(unique_name("b.xls", taken.iter().copied()), "b.xls");
        assert_eq!(base_name(Path::new("dir/T1.xlsx"), Some("Trend")), "T1.xlsx [Trend]");
    }

    #[test]
    fn saved_files_read_back_the_same_numbers() {
        let dir = std::env::temp_dir().join(format!("openucl-gui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["t.xlsx", "t.csv"] {
            let path = dir.join(name);
            save(&table(), Some("Zn"), &path).unwrap();
            let back = Table::read(&path, &TableOptions::default()).unwrap();
            assert_eq!(back, table(), "{name}");
            assert!(!path.with_extension("openucl-partial").exists());
        }
        assert!(save(&table(), None, &dir.join("t.xls")).is_err());
        assert!(!dir.join("t.xls").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
