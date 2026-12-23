//! Command line options and the input they describe.

use std::ops::RangeBounds;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use openucl_data::packed::{self, PackedOptions};
use openucl_data::{Selection, Series, Table, TableOptions};
use openucl_report::{Source, series_name};

use crate::help::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const FLAGS: [&str; 8] =
    ["--no-header", "--long", "--bundle", "--workbook", "--lower", "--two-sided", "--lognormal", "--gamma"];
/// Accepted by every command.
const INPUT: [&str; 11] = [
    "--sheet",
    "--col-sep",
    "--value-sep",
    "--no-header",
    "--long",
    "--value-col",
    "--group-col",
    "--nd-flag-col",
    "--nd-flag-value",
    "--dl-col",
    "--time-col",
];

pub struct Options {
    pub files: Vec<PathBuf>,
    given: Vec<(String, String)>,
}

impl Options {
    pub fn parse(args: &[String], command: &Command) -> Result<Self> {
        let mut options = Self { files: Vec::new(), given: Vec::new() };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let name = if arg == "-o" { "--out" } else { arg.as_str() };
            if !name.starts_with("--") {
                options.files.push(arg.into());
                continue;
            }
            if !INPUT.contains(&name) && !command.options.contains(&name) {
                return Err(format!("unexpected option '{arg}' (see openucl {} --help)", command.name).into());
            }
            let value = if FLAGS.contains(&name) {
                String::new()
            } else {
                args.next().ok_or_else(|| format!("{arg} needs a value"))?.clone()
            };
            options.given.push((name.to_string(), value));
        }
        if options.files.is_empty() {
            return Err("no input file given".into());
        }
        for dependent in ["--nd-flag-value", "--dl-col"] {
            if options.has(dependent) && !options.has("--nd-flag-col") {
                return Err(format!("{dependent} requires --nd-flag-col").into());
            }
        }
        for dependent in ["--bundle", "--workbook"] {
            if options.has(dependent) && !options.has("--out") {
                return Err(format!("{dependent} requires --out").into());
            }
        }
        Ok(options)
    }

    /// The input of the commands that take one file.
    pub fn file(&self) -> Result<&Path> {
        match self.files.as_slice() {
            [file] => Ok(file),
            files => Err(format!("unexpected argument '{}'", files[1].display()).into()),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| n == name)
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.given.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.all(name).pop()
    }

    pub fn number<T: FromStr + PartialOrd>(
        &self,
        name: &str,
        range: impl RangeBounds<T>,
        expected: &str,
    ) -> Result<Option<T>> {
        let Some(text) = self.text(name) else { return Ok(None) };
        match text.parse().ok().filter(|v| range.contains(v)) {
            Some(value) => Ok(Some(value)),
            None => Err(format!("{name} must be {expected}, got '{text}'").into()),
        }
    }

    fn separator(&self, name: &str) -> Result<Option<char>> {
        let Some(text) = self.text(name) else { return Ok(None) };
        let mut chars = text.chars();
        match (text.as_str(), chars.next(), chars.next()) {
            ("\\t" | "tab", ..) => Ok(Some('\t')),
            (_, Some(c), None) => Ok(Some(c)),
            _ => Err(format!("{name} must be a single character, got '{text}'").into()),
        }
    }

    pub fn table(&self, file: &Path) -> Result<Table> {
        let options = TableOptions {
            separator: self.separator("--col-sep")?,
            has_header: !self.has("--no-header"),
            sheet: self.text("--sheet"),
            ..Default::default()
        };
        if options.sheet.is_none() {
            let names = Table::sheet_names(file)?;
            let holds_data = |&i: &usize| Table::read_sheet(file, i).is_ok_and(|t| !t.rows.is_empty());
            if (1..names.len()).any(|i| holds_data(&i)) {
                eprintln!(
                    "warning: {} has {} worksheets ({}): only the first is read; --sheet <name> selects \
                     another",
                    file.display(),
                    names.len(),
                    names.join(", ")
                );
            }
        }
        Ok(Table::read(file, &options)?)
    }

    /// The input as named on the sheets.
    pub fn source(&self, file: &Path) -> Result<Source> {
        let mut source = Source::new(file)?;
        if let Some(sheet) = self.text("--sheet") {
            source.name += &format!(", worksheet {sheet}");
        }
        Ok(source)
    }

    /// Every series of `file`; an unreadable row stops the command before any result.
    pub fn series(&self, file: &Path) -> Result<Vec<Series>> {
        let extension = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let long = ["xls", "xlsx", "xlsm"].contains(&extension.as_str())
            || ["--long", "--sheet", "--value-col", "--group-col", "--nd-flag-col"]
                .iter()
                .any(|o| self.has(o));
        if !long {
            let options = PackedOptions {
                separator: self.separator("--col-sep")?,
                value_separator: self.separator("--value-sep")?,
                has_header: !self.has("--no-header"),
            };
            let series: Vec<Series> = packed::read(file, options)?.collect::<std::result::Result<_, _>>()?;
            for s in series.iter().filter(|s| s.left_out > 0) {
                eprintln!("warning: {}: {}", series_name(&s.point, &s.parameter), left_out(s.left_out));
            }
            for (s, note) in series.iter().filter_map(|s| Some((s, s.zero_limits()?))) {
                eprintln!("warning: {}: {note}", series_name(&s.point, &s.parameter));
            }
            return Ok(series);
        }
        let table = self.table(file)?;
        let mut selection = Selection {
            value_columns: self.all("--value-col"),
            group_column: self.text("--group-col"),
            nd_flag_columns: self.all("--nd-flag-col"),
            nd_flag_value: self.text("--nd-flag-value"),
            detection_limit_column: self.text("--dl-col"),
            time_column: self.text("--time-col"),
        };
        if selection.value_columns.is_empty() {
            if selection.nd_flag_columns.len() > 1 {
                return Err("several --nd-flag-col need as many --value-col, in the same order".into());
            }
            let others = [&selection.group_column, &selection.detection_limit_column, &selection.time_column];
            let others = others.into_iter().flatten();
            let others: Vec<&str> = others.chain(&selection.nd_flag_columns).map(String::as_str).collect();
            selection.value_columns = table.numeric_columns(&others);
            let flags = table.flag_columns();
            selection.value_columns.retain(|c| !flags.contains(c));
        }
        if selection.value_columns.is_empty() {
            return Err("no numeric value column found; use --value-col to select one".into());
        }
        // As ProUCL and the window: "D_Zn" marks the nondetects of "Zn" without being named.
        if selection.nd_flag_columns.is_empty() {
            let status = selection.value_columns.iter().map(|v| (v, table.status_column(v)));
            for (variable, status) in status.clone().filter_map(|(v, s)| Some((v, s?))) {
                eprintln!("note: {variable}: its nondetects are the ones marked by the column {status}");
            }
            selection.nd_flag_columns = status.map(|(_, s)| s.unwrap_or_default().to_string()).collect();
        }
        // "none": the values count as detected, whatever their status column says.
        for flag in &mut selection.nd_flag_columns {
            if flag.eq_ignore_ascii_case("none") && table.column_index(flag).is_err() {
                flag.clear();
            }
        }
        let flags = &selection.nd_flag_columns;
        for (i, variable) in selection.value_columns.iter().enumerate() {
            let used = flags.get(i).or(flags.first()).map_or("", |f| f.trim());
            let status = table.status_column(variable).filter(|s| !s.eq_ignore_ascii_case(used));
            if let Some(status) = status {
                eprintln!(
                    "warning: {variable}: column {status} marks nondetects but is not used, so they count as \
                     detected values; to use it: --value-col \"{variable}\" --nd-flag-col \"{status}\""
                );
            }
        }
        for note in table.unused_flags().into_iter().chain(table.short_rows_note()) {
            eprintln!("warning: {note}");
        }
        let (series, notes) = table.series_and_notes(&selection)?;
        for note in notes {
            eprintln!("warning: {note}");
        }
        Ok(series)
    }
}

/// What is missing from a series though its cells are not blank, in words.
pub fn left_out(count: usize) -> String {
    let values = if count == 1 { "value" } else { "values" };
    format!(
        "{count} {values} left out: not a number, a comma that may mark decimals or thousands, or 1E31 and over"
    )
}
