//! Batch output: the sheets in `<dir>/<command>/` and one summary, as CSV and XLSX, in `<dir>`.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rust_xlsxwriter::{Format, Workbook, XlsxError};

use crate::sheet::Sheet;
use crate::workbook::{self, Entry};
use crate::{Report, VERSION};

/// UTF-8 mark: without it Excel misreads the accents of a CSV file.
const BOM: &str = "\u{feff}";

pub struct Batch {
    command: &'static str,
    /// Name of the summary without extension.
    summary: String,
    dir: PathBuf,
    sheets: PathBuf,
    bundle: bool,
    used_names: HashSet<String>,
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}

impl Batch {
    /// `bundle`: all the sheets in one file. The column "warnings" is added to `header`.
    pub fn new(
        dir: &Path,
        command: &'static str,
        input: &Path,
        bundle: bool,
        header: &[&'static str],
    ) -> io::Result<Self> {
        let input = safe_name(&input.file_stem().unwrap_or_default().to_string_lossy());
        fs::create_dir_all(dir)?;
        Ok(Self {
            command,
            summary: format!("{input}_{command}_summary"),
            dir: dir.to_path_buf(),
            sheets: dir.join(command),
            bundle,
            used_names: HashSet::new(),
            header: header.iter().copied().chain(["warnings"]).collect(),
            rows: Vec::new(),
        })
    }

    pub fn sheets_dir(&self) -> &Path {
        &self.sheets
    }

    /// A row of the summary; missing cells (a series that failed) are left empty.
    pub fn row(&mut self, mut cells: Vec<String>, warnings: &[String]) {
        cells.resize(self.header.len() - 1, String::new());
        cells.push(warnings.join("; "));
        self.rows.push(cells);
    }

    pub fn write_sheet(&mut self, point: &str, parameter: &str, sheet: &Sheet) -> io::Result<()> {
        let text = sheet.render_text();
        fs::create_dir_all(&self.sheets)?;
        if self.bundle {
            let path = self.sheets.join(self.summary.replace("_summary", "_bundle.txt"));
            // The first sheet replaces the file of an earlier run.
            let first = self.used_names.insert(String::new());
            let mut file =
                if first { fs::File::create(path)? } else { fs::File::options().append(true).open(path)? };
            return write!(file, "{}{text}", if first { BOM } else { "\n" });
        }
        let parameter = safe_name(parameter);
        let base = if point.is_empty() { parameter } else { format!("{}__{parameter}", safe_name(point)) };
        let mut name = base.clone();
        let mut copy = 1;
        // File names differing only in case are the same file on Windows and macOS.
        while !self.used_names.insert(name.to_lowercase()) {
            copy += 1;
            name = format!("{base}({copy})");
        }
        replace(&self.sheets.join(name + ".txt"), |partial| fs::write(partial, format!("{BOM}{text}")))
    }

    /// How many sheets in the folder this run did not write: they may be of earlier data.
    pub fn earlier_sheets(&self) -> usize {
        let bundle = self.summary.replace("_summary", "_bundle").to_lowercase();
        let earlier = |entry: &fs::DirEntry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let ours = |name: &str| if self.bundle { name == bundle } else { self.used_names.contains(name) };
            name.strip_suffix(".txt").is_some_and(|name| !ours(name))
        };
        fs::read_dir(&self.sheets).map_or(0, |entries| entries.flatten().filter(earlier).count())
    }

    fn info(&self, arguments: &str, series: usize) -> [(&'static str, String); 4] {
        [
            ("command", self.command.to_string()),
            ("arguments", arguments.to_string()),
            ("generated", crate::utc_now()),
            ("series", series.to_string()),
        ]
    }

    /// The workbook of the window: a summary that links to one worksheet per result.
    pub fn write_workbook(
        &self,
        arguments: &str,
        header: &[&str],
        results: &[(String, Result<Report, String>)],
    ) -> io::Result<PathBuf> {
        let entries: Vec<Entry> = results
            .iter()
            .map(|(name, outcome)| Entry { name, outcome: outcome.as_ref().map_err(String::as_str) })
            .collect();
        let path = self.dir.join(format!("{}.xlsx", self.summary.replace("_summary", "_results")));
        let title = format!("openucl {VERSION}: {}", self.command);
        let info = self.info(arguments, results.len());
        replace(&path, |partial| {
            workbook::write(partial, &title, &info, header, &entries).map_err(io::Error::other)
        })?;
        Ok(path)
    }

    /// Writes the summaries and gives the path of the CSV.
    pub fn finish(self, arguments: &str, series: usize) -> io::Result<PathBuf> {
        let info = self.info(arguments, series);
        let mut csv = String::from(BOM);
        for (key, value) in &info {
            csv += &format!("# {key}: {value}\n");
        }
        csv += &csv_line(&mut self.header.iter().copied());
        for row in &self.rows {
            csv += &csv_line(&mut row.iter().map(String::as_str));
        }
        let path = self.dir.join(format!("{}.csv", self.summary));
        replace(&path, |partial| fs::write(partial, csv))?;
        let xlsx = self.dir.join(format!("{}.xlsx", self.summary));
        replace(&xlsx, |partial| self.write_xlsx(partial, &info).map_err(io::Error::other))?;
        Ok(path)
    }

    fn write_xlsx(&self, path: &Path, info: &[(&str, String)]) -> Result<(), XlsxError> {
        let bold = Format::new().set_bold();
        let mut book = Workbook::new();
        let sheet = book.add_worksheet().set_name("summary")?;
        sheet.set_freeze_panes(1, 0)?;
        for (column, name) in (0u16..).zip(&self.header) {
            sheet.write_with_format(0, column, *name, &bold)?;
            let text = workbook::holds_names(name);
            for (row, cells) in (1u32..).zip(&self.rows) {
                let cell = &cells[usize::from(column)];
                match cell.parse::<f64>().ok().filter(|v| !text && v.is_finite()) {
                    Some(number) => sheet.write(row, column, number)?,
                    None => sheet.write(row, column, cell)?,
                };
            }
        }
        sheet.autofit();
        let sheet = book.add_worksheet().set_name("run info")?;
        for (row, (key, value)) in (0u32..).zip(info) {
            sheet.write_with_format(row, 0, *key, &bold)?.write(row, 1, value)?;
        }
        sheet.autofit();
        book.save(path)
    }
}

/// Writes a file beside its place and then moves it there: an interrupted run leaves no half file.
pub fn replace(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let partial = path.with_added_extension("openucl-partial");
    let result = write(&partial).and_then(|()| fs::rename(&partial, path));
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn csv_line(cells: &mut dyn Iterator<Item = &str>) -> String {
    let quote = |c: &str| {
        if c.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", c.replace('"', "\"\""))
        } else {
            c.to_string()
        }
    };
    cells.map(quote).collect::<Vec<_>>().join(",") + "\n"
}

/// Letters, digits, '.', '_' and '-' are kept, the rest becomes '_'; at most 60 characters.
fn safe_name(name: &str) -> String {
    let safe = |c: char| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' };
    let name: String = name.chars().map(safe).take(60).collect();
    if name.is_empty() { "_".into() } else { name }
}
