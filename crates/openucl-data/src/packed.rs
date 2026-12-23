//! Packed files: one series per row (point, parameter, value list; see
//! docs/format-packed.md). Rows are read one at a time, whatever the file size.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use openucl_core::Observation;

use crate::text::{Commas, decode, detect_separator, is_ambiguous, split_line};
use crate::{Clock, DataError, MISSING_CODE, Result, Series, Table, TableOptions};

#[derive(Debug, Clone)]
pub struct PackedOptions {
    /// Separator of the columns. None: detected from the first line.
    pub separator: Option<char>,
    /// Separator of the values inside their cell. None: detected for every row.
    pub value_separator: Option<char>,
    pub has_header: bool,
}

impl Default for PackedOptions {
    fn default() -> Self {
        Self { separator: None, value_separator: None, has_header: true }
    }
}

/// Reads the series one by one; after an error the iteration can go on.
pub fn read(path: &Path, options: PackedOptions) -> Result<impl Iterator<Item = Result<Series>>> {
    let name = path.display().to_string();
    let file = File::open(path).map_err(|e| DataError(format!("{name}: {e}")))?;
    let mut lines = BufReader::new(file).split(b'\n');
    let mut separator = options.separator;
    let mut skip_header = options.has_header;
    let mut number = 0;
    Ok(std::iter::from_fn(move || {
        loop {
            number += 1;
            let failed = |e: String| Some(Err(DataError(format!("{name}, line {number}: {e}"))));
            let bytes = match lines.next()? {
                Ok(bytes) => bytes,
                Err(e) => return failed(e.to_string()),
            };
            if number == 1 && (bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF])) {
                return failed("UTF-16 text is not supported, save the file as UTF-8".into());
            }
            let line = decode(&bytes);
            let line = line.trim_start_matches('\u{feff}').trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let separator = *separator.get_or_insert_with(|| detect_separator(line));
            if std::mem::take(&mut skip_header) {
                continue;
            }
            match parse_row(&split_line(line, separator), options.value_separator) {
                Ok(series) => return Some(Ok(series)),
                Err(e) => return failed(e),
            }
        }
    }))
}

/// Reads a CSV file as a table to show and correct, whatever its layout. In a packed file the
/// names stay as written, and a first line that already holds values is not a header.
pub fn read_table(path: &Path) -> Result<Table> {
    let table = Table::read(path, &TableOptions::default())?;
    if !table.is_packed() {
        return Ok(table);
    }
    let has_header = !table.columns.get(2).is_some_and(|name| is_list(name));
    Table::read(path, &TableOptions { has_header, name_columns: 2, ..Default::default() })
}

impl Table {
    /// Most rows are series: a point, a parameter and a list of values.
    pub fn is_packed(&self) -> bool {
        let rows = (0..self.rows.len()).filter(|row| !self.is_blank(*row));
        let (lists, others): (Vec<_>, Vec<_>) = rows.partition(|row| self.holds_list(*row));
        !lists.is_empty() && lists.len() >= others.len()
    }

    /// At least one row could be a series.
    pub fn may_be_packed(&self) -> bool {
        (0..self.rows.len()).any(|row| self.holds_list(row))
    }

    fn holds_list(&self, row: usize) -> bool {
        self.columns.len() >= 3 && is_list(&self.text(row, 2))
    }

    /// The table read as a packed file: for each row, but the blank ones, its series or why it
    /// has none.
    pub fn packed_rows(&self) -> Vec<(usize, std::result::Result<Series, String>)> {
        let rows = (0..self.rows.len()).filter(|row| !self.is_blank(*row));
        let fields = |row| -> Vec<String> {
            (0..self.columns.len().min(3)).map(|c| self.text(row, c).into_owned()).collect()
        };
        rows.map(|row| (row, parse_row(&fields(row), None))).collect()
    }
}

/// The nondetects of a list of values, as the byte ranges of their tokens.
pub fn nondetect_ranges(values: &str) -> Vec<std::ops::Range<usize>> {
    let mut start = 0;
    let mut found = Vec::new();
    for token in values.split(detect_value_separator(values)) {
        if matches!(parse_token(token, Commas::Decimal), Ok(Some(o)) if o.nondetect) {
            found.push(start..start + token.len());
        }
        start += token.len() + 1;
    }
    found
}

/// Two or more values, most of them readable.
fn is_list(cell: &str) -> bool {
    let tokens: Vec<&str> = cell.split(detect_value_separator(cell)).collect();
    let read =
        tokens.iter().filter(|token| matches!(parse_token(token, Commas::Decimal), Ok(Some(_)))).count();
    read >= 2 && read * 2 >= tokens.len()
}

fn parse_row(fields: &[String], value_separator: Option<char>) -> std::result::Result<Series, String> {
    let [point, parameter, values, ..] = fields else {
        return Err(format!("expected at least 3 columns, found {}", fields.len()));
    };
    let (point, parameter) = (point.trim(), parameter.trim());
    if point.is_empty() {
        return Err("empty point id (column 1)".into());
    }
    if parameter.is_empty() {
        return Err("empty parameter (column 2)".into());
    }
    let separator = value_separator.unwrap_or_else(|| detect_value_separator(values));
    // Where ';' parts the values, the comma marks the decimals.
    let hint = if separator == ';' { Commas::Decimal } else { Commas::Unknown };
    let commas = Commas::of(values.split(separator), hint);
    let (mut observations, mut times) = (Vec::new(), Vec::new());
    let (mut missing, mut left_out) = (0, 0);
    for token in values.split(separator) {
        match parse_token(token, commas)? {
            Some(o) => {
                observations.push(o);
                times.push((observations.len() + missing) as f64);
            }
            None => {
                missing += 1;
                left_out += usize::from(!token.trim().is_empty());
            }
        }
    }
    let (rows, clock) = (Vec::new(), Clock::Events);
    let (point, parameter) = (point.into(), parameter.into());
    Ok(Series { point, parameter, observations, missing, left_out, times, clock, rows })
}

/// `<DL` is a nondetect; an empty token, NA, ND, NaN or 1E31 and over is a missing value (None),
/// and so is "1,234" when nothing tells what the comma is.
fn parse_token(token: &str, commas: Commas) -> std::result::Result<Option<Observation>, String> {
    let token = token.trim().trim_matches('"').trim();
    if token.is_empty() || ["NA", "ND", "NaN"].iter().any(|m| token.eq_ignore_ascii_case(m)) {
        return Ok(None);
    }
    let (number, nondetect) = match token.strip_prefix('<') {
        Some(limit) => (limit, true),
        None => (token, false),
    };
    match commas.read(number) {
        Some((value, _)) if value >= MISSING_CODE => Ok(None),
        None if is_ambiguous(number) => Ok(None),
        Some((value, _)) => Ok(Some(Observation { value, nondetect })),
        None => Err(format!("'{number}' is not a valid number")),
    }
}

/// The most frequent separator that leaves only valid tokens. ',' comes last because it is
/// also the decimal comma: "1,2;0,8" splits on ';', while a lone "1,5" splits on ','.
fn detect_value_separator(cell: &str) -> char {
    let count = |c: char| cell.matches(c).count();
    let mut candidates: Vec<char> = [';', '|', '\t'].into_iter().filter(|c| count(*c) > 0).collect();
    candidates.sort_by_key(|c| std::cmp::Reverse(count(*c)));
    if cell.contains(',') {
        candidates.push(',');
    }
    let valid = |c: &char| cell.split(*c).all(|token| parse_token(token, Commas::Unknown).is_ok());
    candidates.iter().copied().find(valid).or(candidates.first().copied()).unwrap_or(';')
}
