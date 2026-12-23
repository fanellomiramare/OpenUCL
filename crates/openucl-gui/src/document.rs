//! Open documents: a data table or the results of a module, with the name shown in the
//! documents panel, and how they are saved. Kept apart from the window so that it can be tested.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use openucl_data::{Cell, Table};
use openucl_report::Report;
use openucl_report::workbook::{self, Entry};

use crate::analysis::DataCheck;
use crate::fit::Fit;
use crate::graphs::{Graphs, Picture};
use crate::grid::GridState;
use crate::results::View;
use crate::sizes::Sizes;
use crate::trend::Trends;

#[derive(Clone)]
pub enum Content {
    Data(Table),
    Results(Results),
    Graphs(Box<Graphs>),
    /// Sample sizes, which need no data.
    Sizes(Box<Sizes>),
}

/// What a module computed: one item per variable and group, in the order of the index.
#[derive(Clone)]
pub struct Results {
    /// Such as "UCLs and EPCs · all methods".
    pub module: String,
    /// Input and options, for the summary sheet.
    pub info: Vec<(&'static str, String)>,
    /// Names of the summary cells of each report.
    pub header: &'static [&'static str],
    pub items: Vec<Item>,
    /// The item shown in the window; None: the summary.
    pub shown: Option<usize>,
    pub view: View,
    /// Goodness of fit and trends: their graphs and choices.
    pub plots: Option<Box<Plots>>,
}

#[derive(Clone)]
pub enum Plots {
    Fit(Fit),
    Trend(Trends),
}

impl Plots {
    pub fn graphs(&self) -> &Graphs {
        match self {
            Plots::Fit(fit) => &fit.graphs,
            Plots::Trend(trends) => &trends.graphs,
        }
    }
}

#[derive(Clone)]
pub struct Item {
    /// Such as "Zn · Alluvial Fan".
    pub name: String,
    /// The first cells of the summary when there is no report.
    pub identification: Vec<String>,
    /// The report, or why there is none.
    pub outcome: Result<Report, String>,
}

pub struct Document {
    /// Unique among the open documents.
    pub name: String,
    /// The file it was read from or last saved to; None for a document never saved.
    pub path: Option<PathBuf>,
    /// Worksheet it was read from, when the workbook has several.
    pub sheet: Option<String>,
    pub content: Content,
    /// Changes not saved yet.
    pub modified: bool,
    /// Of the data; empty for results.
    pub check: DataCheck,
    /// The data hold one series per row.
    pub packed: bool,
    pub grid: GridState,
    /// The data before each change, and after each undone one, with their `modified`.
    undo: Vec<(Table, bool)>,
    redo: Vec<(Table, bool)>,
    /// OpenUCL wrote the file: writing it again loses nothing.
    written: bool,
}

/// Cells kept for Undo, all copies together: about 200 MB at most.
// shortcut: whole copies of the table; keep the changes only, if large tables need more steps.
const UNDO_CELLS: usize = 6_000_000;

impl Document {
    pub fn new(
        name: String,
        path: Option<PathBuf>,
        sheet: Option<String>,
        content: Content,
        modified: bool,
    ) -> Self {
        let packed = matches!(&content, Content::Data(table) if table.is_packed());
        let check = match &content {
            Content::Data(table) => DataCheck::new(table, packed),
            _ => DataCheck::default(),
        };
        let (grid, undo, redo) = (GridState::default(), Vec::new(), Vec::new());
        Self { name, path, sheet, content, modified, check, packed, grid, undo, redo, written: false }
    }

    /// Changes the data so that Undo can take them back; nothing changes on an error.
    pub fn change<T>(&mut self, f: impl FnOnce(&mut Table) -> Result<T, String>) -> Result<T, String> {
        let Content::Data(table) = &mut self.content else { return Err("only data change".into()) };
        let mut changed = table.clone();
        let out = f(&mut changed)?;
        if changed != *table {
            if table.rows.is_empty() {
                self.packed = changed.is_packed();
            }
            self.check = DataCheck::new(&changed, self.packed);
            self.undo.push((std::mem::replace(table, changed), self.modified));
            self.redo.clear();
            self.modified = true;
            let cells = |(t, _): &(Table, bool)| t.rows.len() * t.columns.len();
            while self.undo.len() > 1 && self.undo.iter().map(cells).sum::<usize>() > UNDO_CELLS {
                self.undo.remove(0);
            }
        }
        Ok(out)
    }

    /// Reads the data as one series per row, or as ordinary columns; the data do not change.
    pub fn read_as(&mut self, packed: bool) {
        let Content::Data(table) = &self.content else { return };
        (self.check, self.packed) = (DataCheck::new(table, packed), packed);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        let Some(before) = self.undo.pop() else { return };
        let after = self.restore(before);
        self.redo.extend(after);
    }

    pub fn redo(&mut self) {
        let Some(after) = self.redo.pop() else { return };
        let before = self.restore(after);
        self.undo.extend(before);
    }

    fn restore(&mut self, (saved, modified): (Table, bool)) -> Option<(Table, bool)> {
        let Content::Data(table) = &mut self.content else { return None };
        self.check = DataCheck::new(&saved, self.packed);
        Some((std::mem::replace(table, saved), std::mem::replace(&mut self.modified, modified)))
    }

    /// The content is now what the file holds; the other steps of Undo and Redo are not.
    pub fn saved(&mut self, name: String, path: PathBuf) {
        (self.name, self.path, self.sheet) = (name, Some(path), None);
        (self.modified, self.written) = (false, true);
        self.undo.iter_mut().chain(&mut self.redo).for_each(|(_, modified)| *modified = true);
    }

    /// Same file and same sheet: opening it again selects it instead.
    pub fn is_source(&self, path: &Path, sheet: Option<&str>) -> bool {
        self.path.as_deref() == Some(path) && self.sheet.as_deref() == sheet
    }

    /// Save writes back only to files OpenUCL wrote. A workbook of others would lose its other
    /// sheets, formulas and formats, a CSV its separator, encoding and way of writing numbers.
    pub fn can_save_in_place(&self) -> bool {
        let format = self.path.as_deref().and_then(Format::of);
        self.written && format.is_some_and(|f| f.fits(&self.content))
    }

    /// What Export writes: the graph shown, whatever document it is in.
    pub fn picture(&self) -> Option<Picture> {
        match &self.content {
            Content::Graphs(graphs) => Some(graphs.picture()),
            Content::Results(results) => results.plots.as_ref().map(|plots| plots.graphs().picture()),
            Content::Sizes(sizes) => Some(sizes.picture()),
            Content::Data(_) => None,
        }
    }

    pub fn table(&self) -> Option<&Table> {
        match &self.content {
            Content::Data(table) => Some(table),
            _ => None,
        }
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
    Text,
    Png,
    Svg,
}

impl Format {
    /// The format is the extension, so a saved file is always what its name says.
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_string_lossy().to_lowercase().as_str() {
            "xlsx" => Some(Self::Xlsx),
            "csv" => Some(Self::Csv),
            "txt" => Some(Self::Text),
            "png" => Some(Self::Png),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    /// Data are saved as a workbook or CSV, results as a workbook or text, graphs as pictures.
    fn fits(self, content: &Content) -> bool {
        matches!(
            (self, content),
            (Self::Xlsx | Self::Csv, Content::Data(_))
                | (Self::Xlsx | Self::Text, Content::Results(_) | Content::Sizes(_))
                | (Self::Png | Self::Svg, Content::Graphs(_))
        )
    }
}

/// Writes the content as the extension says. The file is written beside the target and then
/// renamed over it, so a failure never leaves half a file.
pub fn save(content: &Content, sheet: Option<&str>, path: &Path) -> Result<(), String> {
    let allowed = match content {
        Content::Data(_) => "OpenUCL saves data as .xlsx or .csv files: choose one of the two.",
        Content::Results(_) | Content::Sizes(_) => {
            "OpenUCL saves results as .xlsx or .txt files: choose one of the two."
        }
        Content::Graphs(_) => PICTURES,
    };
    let format = Format::of(path).filter(|f| f.fits(content)).ok_or(allowed)?;
    if let Content::Sizes(sizes) = content {
        return save(&Content::Results(sizes.results()), sheet, path);
    }
    replace(path, |partial| match (format, content) {
        (Format::Xlsx, Content::Data(table)) => write_xlsx(table, sheet, partial),
        (Format::Csv, Content::Data(table)) => std::fs::write(partial, csv(table)).map_err(|e| e.to_string()),
        (Format::Xlsx, Content::Results(results)) => {
            let entries: Vec<Entry> = results
                .items
                .iter()
                .map(|item| Entry {
                    name: &item.name,
                    outcome: item.outcome.as_ref().map_err(String::as_str),
                })
                .collect();
            workbook::write(partial, &results.module, &results.info, results.header, &entries)
                .map_err(|e| e.to_string())
        }
        (_, Content::Results(results)) => std::fs::write(partial, text(results)).map_err(|e| e.to_string()),
        (format, Content::Graphs(graphs)) => {
            graphs.picture().file(format).and_then(|b| std::fs::write(partial, b).map_err(|e| e.to_string()))
        }
        (_, Content::Data(_) | Content::Sizes(_)) => unreachable!("refused or saved above"),
    })
}

const PICTURES: &str = "OpenUCL saves graphs as .png or .svg files: choose one of the two.";

/// The graph alone; the document it is in stays as it is.
pub fn save_picture(picture: &Picture, path: &Path) -> Result<(), String> {
    let format = Format::of(path).filter(|f| matches!(f, Format::Png | Format::Svg)).ok_or(PICTURES)?;
    replace(path, |partial| std::fs::write(partial, picture.file(format)?).map_err(|e| e.to_string()))
}

fn replace(path: &Path, write: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    openucl_report::batch::replace(path, |partial| write(partial).map_err(std::io::Error::other))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether a column holds names such as the wells "1.1" and "1.10", the same number for Excel. In a
/// column of measures "0.5" and "0.50" are one value: names repeat, and have no nondetects.
fn names_alike(table: &Table, column: usize) -> bool {
    let cells = || table.rows.iter().filter_map(|row| row.get(column)).filter(|c| **c != Cell::Empty);
    let flags = format!("D_{}", table.columns[column]);
    if table.columns.iter().any(|c| c.eq_ignore_ascii_case(&flags))
        || cells().any(|c| matches!(c, Cell::Text(t) if t.starts_with('<')))
    {
        return false;
    }
    let written: BTreeSet<String> = cells().filter(|c| c.as_number().is_some()).map(display).collect();
    let numbers: BTreeSet<u64> = cells().filter_map(Cell::as_number).map(f64::to_bits).collect();
    numbers.len() < written.len() && 2 * written.len() <= cells().count()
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
    let names: Vec<bool> = (0..table.columns.len()).map(|column| names_alike(table, column)).collect();
    for (row, cells) in table.rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let name = names.get(column) == Some(&true);
            let (row, column) = (row as u32 + 1, column as u16);
            match cell {
                Cell::Number(_) | Cell::Written(..) if name => {
                    worksheet.write_string(row, column, display(cell)).map(|_| ())
                }
                // "007" is a name.
                Cell::Written(_, t) if t.starts_with('0') && !t.starts_with("0.") => {
                    worksheet.write_string(row, column, t).map(|_| ())
                }
                Cell::Number(v) | Cell::Written(v, _) => worksheet.write_number(row, column, *v).map(|_| ()),
                Cell::Text(t) => worksheet.write_string(row, column, t).map(|_| ()),
                Cell::Empty => Ok(()),
            }
            .map_err(fail)?;
        }
    }
    workbook.save(path).map_err(fail)
}

/// The sheets one after the other, as the command line writes them.
pub fn text(results: &Results) -> String {
    let parts = results.items.iter().map(|item| match &item.outcome {
        Ok(report) => report.sheet.render_text(),
        Err(problem) => format!("{}: no result: {problem}\n", item.name),
    });
    parts.collect::<Vec<_>>().join("\n")
}

/// Comma-separated, decimal point, quotes where needed: what `Table::read` reads back.
pub fn csv(table: &Table) -> String {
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
        Cell::Number(v) if v.abs() >= 1e15 => format!("{v:E}"),
        Cell::Number(v) => v.to_string(),
        Cell::Text(t) | Cell::Written(_, t) => t.clone(),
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
            short_rows: vec![],
        }
    }

    #[test]
    fn names_are_unique_and_say_the_sheet() {
        assert_eq!([1e31, 0.0030725].map(|v| display(&Cell::Number(v))), ["1E31", "0.0030725"]);
        let taken = ["a.xls", "a.xls (2)"];
        assert_eq!(unique_name("a.xls", taken.iter().copied()), "a.xls (3)");
        assert_eq!(unique_name("b.xls", taken.iter().copied()), "b.xls");
        assert_eq!(base_name(Path::new("dir/T1.xlsx"), Some("Trend")), "T1.xlsx [Trend]");
    }

    #[test]
    fn save_asks_before_replacing_a_file_of_others() {
        let document =
            |path: &str| Document::new("a".into(), Some(path.into()), None, Content::Data(table()), false);
        for (name, ours) in [("a.csv", true), ("a.xlsx", true), ("a.xls", false)] {
            let mut document = document(name);
            assert!(!document.can_save_in_place(), "{name}");
            document.saved(name.into(), name.into());
            assert_eq!(document.can_save_in_place(), ours, "{name}");
        }
    }

    #[test]
    fn the_wells_1_1_and_1_10_stay_two_in_excel_and_the_measures_stay_numbers() {
        let dir = std::env::temp_dir().join(format!("openucl-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "Well,X,Y,D_Y\n1.1,0.5,0.5,1\n1.1,<0.50,0.50,1\n1.10,0.50,0.5,0\n1.10,0.5,0.50,1\n";
        std::fs::write(dir.join("a.csv"), text).unwrap();
        let table = Table::read(&dir.join("a.csv"), &TableOptions::default()).unwrap();
        let path = dir.join("b.xlsx");
        save(&Content::Data(table), None, &path).unwrap();
        let back = Table::read(&path, &TableOptions::default()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let column = |c: usize| back.rows.iter().map(|r| display(&r[c])).collect::<Vec<_>>();
        assert_eq!(column(0), ["1.1", "1.1", "1.10", "1.10"]);
        assert_eq!(column(1), ["0.5", "<0.50", "0.5", "0.5"]);
        assert_eq!(column(2), ["0.5"; 4]);
    }

    #[test]
    fn saved_files_read_back_the_same_numbers() {
        let dir = std::env::temp_dir().join(format!("openucl-gui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["t.xlsx", "t.csv"] {
            let path = dir.join(name);
            save(&Content::Data(table()), Some("Zn"), &path).unwrap();
            let back = Table::read(&path, &TableOptions::default()).unwrap();
            assert_eq!(back, table(), "{name}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
            std::fs::remove_file(&path).unwrap();
        }
        for refused in ["t.xls", "t.txt"] {
            assert!(save(&Content::Data(table()), None, &dir.join(refused)).is_err());
            assert!(!dir.join(refused).exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
