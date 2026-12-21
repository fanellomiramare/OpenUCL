use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use calamine::{Data, Reader};
use openucl_core::Observation;

use crate::{DataError, Result, Series, detect_separator, parse_number, split_line};

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Number(f64),
    Text(String),
}

/// How to read a CSV file; Excel files always have a header and ignore it.
#[derive(Debug, Clone)]
pub struct TableOptions {
    /// None: detected from the first line.
    pub separator: Option<char>,
    pub has_header: bool,
}

impl Default for TableOptions {
    fn default() -> Self {
        Self { separator: None, has_header: true }
    }
}

/// A long table: one observation per row, one variable per column.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Columns that make up the series.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// One series per column ("Select Variables" in ProUCL).
    pub value_columns: Vec<String>,
    /// Splits every variable by group.
    pub group_column: Option<String>,
    /// Columns flagging the nondetects: none, one for every variable, or one per value
    /// column in the same order.
    pub nd_flag_columns: Vec<String>,
    /// Value of the flag that marks a nondetect. None: 0 for a ProUCL status column
    /// ("D_" name, 0/1 values), "ND" otherwise; any other column is an error.
    pub nd_flag_value: Option<String>,
    /// Detection limits of the nondetects. None: the value column carries them, as in ProUCL.
    pub detection_limit_column: Option<String>,
    /// Times of the observations, for trends; a row without a time is missing.
    pub time_column: Option<String>,
}

impl Table {
    /// Reads .xls, .xlsx, .xlsm (first worksheet), or CSV for any other extension.
    pub fn read(path: &Path, options: &TableOptions) -> Result<Self> {
        let table = if is_excel(path) { read_excel(path, 0) } else { read_csv(path, options) };
        table.map_err(|e| DataError(format!("{}: {e}", path.display())))
    }

    /// Reads one worksheet, counted from 0, of an Excel file.
    pub fn read_sheet(path: &Path, sheet: usize) -> Result<Self> {
        read_excel(path, sheet).map_err(|e| DataError(format!("{}: {e}", path.display())))
    }

    /// Names of the worksheets of an Excel file, in order; empty for any other file.
    pub fn sheet_names(path: &Path) -> Result<Vec<String>> {
        if !is_excel(path) {
            return Ok(Vec::new());
        }
        let workbook =
            calamine::open_workbook_auto(path).map_err(|e| DataError(format!("{}: {e}", path.display())))?;
        Ok(workbook.sheet_names())
    }

    pub fn column_index(&self, name: &str) -> Result<usize> {
        let wanted = name.trim().to_lowercase();
        self.columns.iter().position(|c| c.trim().to_lowercase() == wanted).ok_or_else(|| {
            DataError(format!("Column '{name}' not found. Available: {}", self.columns.join(", ")))
        })
    }

    pub fn number(&self, row: usize, column: usize) -> Option<f64> {
        match &self.rows[row][column] {
            Cell::Empty => None,
            Cell::Number(v) => Some(*v),
            Cell::Text(s) => parse_number(s),
        }
    }

    /// Trimmed text of a cell.
    pub fn text(&self, row: usize, column: usize) -> Cow<'_, str> {
        match &self.rows[row][column] {
            Cell::Empty => Cow::Borrowed(""),
            Cell::Number(v) => Cow::Owned(v.to_string()),
            Cell::Text(s) => Cow::Borrowed(s.trim()),
        }
    }

    /// Columns with a number in one of their first 100 filled cells, without `excluded`.
    pub fn numeric_columns(&self, excluded: &[&str]) -> Vec<String> {
        let excluded: Vec<usize> = excluded.iter().filter_map(|name| self.column_index(name).ok()).collect();
        let numeric = |column: usize| {
            let filled = (0..self.rows.len()).filter(|row| self.rows[*row][column] != Cell::Empty);
            filled.take(100).any(|row| self.number(row, column).is_some())
        };
        let columns = (0..self.columns.len()).filter(|c| !excluded.contains(c) && numeric(*c));
        columns.map(|c| self.columns[c].clone()).collect()
    }

    /// ProUCL's status column of a variable, when it marks some nondetects: "D_" and the
    /// name of the variable, with values 0 (nondetect) and 1.
    pub fn status_column(&self, variable: &str) -> Option<&str> {
        let column = self.column_index(&format!("D_{}", variable.trim())).ok()?;
        let values = || (0..self.rows.len()).map(|row| self.text(row, column)).filter(|v| !v.is_empty());
        let marks = values().all(|v| v == "0" || v == "1") && values().any(|v| v == "0");
        marks.then(|| self.columns[column].trim())
    }

    /// One series per group and variable, groups in order of appearance.
    pub fn series(&self, selection: &Selection) -> Result<Vec<Series>> {
        let optional = |name: &Option<String>| name.as_ref().map(|n| self.column_index(n)).transpose();
        let values: Vec<usize> =
            selection.value_columns.iter().map(|c| self.column_index(c)).collect::<Result<_>>()?;
        let group = optional(&selection.group_column)?;
        let limit = optional(&selection.detection_limit_column)?;
        let time = optional(&selection.time_column)?;
        let flags = selection.nd_flag_columns.iter().map(|name| {
            let column = self.column_index(name)?;
            Ok(match &selection.nd_flag_value {
                Some(value) => (column, value.trim().to_string()),
                None => (column, self.default_flag_value(column)?),
            })
        });
        let flags: Vec<(usize, String)> = flags.collect::<Result<_>>()?;
        if flags.len() > 1 && flags.len() != values.len() {
            return Err(DataError(format!(
                "{} nondetect flag columns for {} value columns: give one for all, or one each in the same \
                 order.",
                flags.len(),
                values.len()
            )));
        }

        let mut series: Vec<Series> = Vec::new();
        // Position in `series` of the first variable of each group.
        let mut first: HashMap<String, usize> = HashMap::new();
        for row in 0..self.rows.len() {
            let key = match group {
                None => String::new(),
                Some(g) => match self.text(row, g) {
                    Cow::Borrowed("") => "(missing group)".to_string(),
                    text => text.into_owned(),
                },
            };
            let start = *first.entry(key).or_insert_with_key(|key| {
                series.extend(selection.value_columns.iter().map(|name| Series {
                    point: key.clone(),
                    parameter: name.trim().to_string(),
                    observations: Vec::new(),
                    missing: 0,
                    times: Vec::new(),
                }));
                series.len() - values.len()
            });
            for (i, (target, column)) in series[start..].iter_mut().zip(&values).enumerate() {
                let flag = flags.get(i).or(flags.first());
                let nondetect = flag.is_some_and(|(c, v)| self.text(row, *c).eq_ignore_ascii_case(v));
                let at = time.map(|t| self.number(row, t));
                let (Some(value), false) = (self.number(row, *column), at == Some(None)) else {
                    target.missing += 1;
                    continue;
                };
                if let Some(Some(t)) = at {
                    target.times.push(t);
                }
                target.observations.push(if nondetect {
                    Observation::nondetect(limit.and_then(|c| self.number(row, c)).unwrap_or(value))
                } else {
                    Observation::detect(value)
                });
            }
        }
        Ok(series)
    }

    fn default_flag_value(&self, column: usize) -> Result<String> {
        let name = self.columns[column].trim();
        let mut values: Vec<Cow<str>> = Vec::new();
        for row in 0..self.rows.len() {
            let text = self.text(row, column);
            if !text.is_empty() && !values.iter().any(|v| v.eq_ignore_ascii_case(&text)) {
                values.push(text);
            }
        }
        if values.is_empty() || values.iter().any(|v| v.eq_ignore_ascii_case("ND")) {
            return Ok("ND".into());
        }
        // Only the "D_" name fixes the meaning of 0/1: elsewhere 1 may mark the censored rows.
        let status_name = name.get(..2).is_some_and(|prefix| prefix.eq_ignore_ascii_case("D_"));
        if status_name && values.iter().all(|v| v == "0" || v == "1") {
            return Ok("0".into());
        }
        let more = if values.len() > 5 { ", ..." } else { "" };
        values.truncate(5);
        Err(DataError(format!(
            "Nondetect flag column '{name}' has no \"ND\" value (found: {}{more}). State which value marks \
             a nondetect (command line: --nd-flag-value).",
            values.join(", ")
        )))
    }
}

fn column_name(text: &str, index: usize) -> String {
    let text = text.trim();
    if text.is_empty() { format!("V{}", index + 1) } else { text.to_string() }
}

fn is_excel(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    matches!(extension.as_str(), "xls" | "xlsx" | "xlsm")
}

fn read_excel(path: &Path, index: usize) -> Result<Table> {
    let fail = |e: calamine::Error| DataError(e.to_string());
    let mut workbook = calamine::open_workbook_auto(path).map_err(fail)?;
    let sheet =
        workbook.worksheet_range_at(index).ok_or_else(|| DataError(format!("no worksheet {}", index + 1)))?;
    let sheet = sheet.map_err(fail)?;
    // The used range may start after column A.
    let offset = sheet.start().map_or(0, |(_, column)| column as usize);
    let mut rows = sheet.rows();
    let columns = rows
        .next()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, cell)| column_name(&cell.to_string(), offset + i))
        .collect();
    let rows = rows
        .map(|row| row.iter().map(excel_cell).collect::<Vec<_>>())
        .filter(|row| row.iter().any(|c| *c != Cell::Empty))
        .collect();
    Ok(Table { columns, rows })
}

fn excel_cell(cell: &Data) -> Cell {
    match cell {
        Data::Empty => Cell::Empty,
        Data::Float(v) => Cell::Number(*v),
        Data::Int(v) => Cell::Number(*v as f64),
        Data::Bool(v) => Cell::Number(f64::from(*v)),
        Data::DateTime(date) if date.is_datetime() => {
            let (year, month, day, ..) = date.to_ymd_hms_milli();
            Cell::Text(format!("{year:04}-{month:02}-{day:02}"))
        }
        other => {
            let text = other.to_string();
            if text.is_empty() { Cell::Empty } else { Cell::Text(text) }
        }
    }
}

fn read_csv(path: &Path, options: &TableOptions) -> Result<Table> {
    let bytes = std::fs::read(path).map_err(|e| DataError(e.to_string()))?;
    // Honours the byte order mark (UTF-8 and UTF-16), UTF-8 without one.
    let (text, ..) = encoding_rs::UTF_8.decode(&bytes);
    let mut separator = options.separator;
    let mut columns: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let fields = split_line(line, *separator.get_or_insert_with(|| detect_separator(line)));
        let width = match &columns {
            Some(names) => names.len(),
            None => {
                let name = |(i, f): (usize, &String)| column_name(if options.has_header { f } else { "" }, i);
                let names: Vec<String> = fields.iter().enumerate().map(name).collect();
                let width = names.len();
                columns = Some(names);
                if options.has_header {
                    continue;
                }
                width
            }
        };
        if fields.len() > width {
            return Err(DataError(format!(
                "line {}: {} fields but the header declares {width} columns.",
                index + 1,
                fields.len()
            )));
        }
        let mut cells: Vec<Cell> = fields.iter().map(|f| csv_cell(f.trim())).collect();
        cells.resize(width, Cell::Empty);
        rows.push(cells);
    }
    Ok(Table { columns: columns.unwrap_or_default(), rows })
}

fn csv_cell(token: &str) -> Cell {
    match parse_number(token) {
        Some(v) => Cell::Number(v),
        None if token.is_empty() => Cell::Empty,
        None => Cell::Text(token.to_string()),
    }
}
