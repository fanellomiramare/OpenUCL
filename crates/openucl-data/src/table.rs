use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use calamine::{Data, Reader, Sheets, XlsxError};
use openucl_core::{Observation, date};

use crate::text::{
    Commas, cells, column_commas, decode, detect_separator, is_ambiguous, parse_number, records,
};
use crate::{Clock, DataError, MISSING_CODE, Result, Series};

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Number(f64),
    /// A number written in another way than the shortest, such as "1.10" or "007": the text tells
    /// apart the names of groups.
    Written(f64, String),
    Text(String),
}

impl Cell {
    /// What a text by itself stands for: a number, also with a decimal comma, a blank or a text.
    /// "1,234" alone may be 1.234 or 1234, and stays a text.
    pub fn parse(text: &str) -> Self {
        Self::read(text, Commas::Unknown)
    }

    pub(crate) fn read(text: &str, commas: Commas) -> Self {
        let text = text.trim();
        if let Some((value, written)) = commas.read(text) {
            let shortest = value.to_string() == written;
            return if shortest { Cell::Number(value) } else { Cell::Written(value, written.into_owned()) };
        }
        let limit = text.strip_prefix('<').filter(|limit| is_ambiguous(limit));
        match limit.and_then(|limit| commas.read(limit)) {
            Some((_, limit)) => Cell::Text(format!("<{limit}")),
            None if text.is_empty() => Cell::Empty,
            None => Cell::Text(text.to_string()),
        }
    }

    /// The number of a cell that is one.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Cell::Number(v) | Cell::Written(v, _) => Some(*v),
            Cell::Empty | Cell::Text(_) => None,
        }
    }
}

/// What a cell of a value column is for the computations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    Blank,
    Value(f64),
    /// "<0.5": a nondetect with its limit.
    Below(f64),
    /// Not a number: left out.
    Text,
    /// "1,234" in a column that does not tell what the comma is: left out.
    Ambiguous,
    /// 1E31 and over, ProUCL's code of a missing value: left out.
    MissingCode,
}

/// How to read a file; Excel files always have a header and use `sheet` only.
#[derive(Debug, Clone)]
pub struct TableOptions {
    /// None: detected from the first line.
    pub separator: Option<char>,
    pub has_header: bool,
    /// Worksheet of an Excel file, by name or by position from 1. None: the first.
    pub sheet: Option<String>,
    /// CSV: this many columns, from the first, hold names, which stay as written even when they
    /// are numbers.
    pub name_columns: usize,
}

impl Default for TableOptions {
    fn default() -> Self {
        Self { separator: None, has_header: true, sheet: None, name_columns: 0 }
    }
}

/// A long table: one observation per row, one variable per column.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// Rows of the CSV file with fewer fields than the header, counted from 1.
    pub short_rows: Vec<usize>,
}

/// The column of the flags, the text that marks a nondetect, and whether a blank beside a
/// value marks it too, as in ProUCL's status columns (User Guide 1.2.4 c).
struct Flag {
    column: usize,
    marker: String,
    blank_marks: bool,
}

/// What a selected column holds besides plain numbers; the rows are counted from 1.
#[derive(Default)]
struct Notes {
    texts: Vec<(String, Vec<usize>)>,
    /// "1,234" in a column that does not tell what the comma is.
    commas: Vec<(String, Vec<usize>)>,
    missing_code: Vec<usize>,
    blank_flags: Vec<usize>,
    /// "<0.5" flagged as detected.
    contradicted: Vec<usize>,
    /// Nondetects with a detection limit of 0, most often a slip.
    zero_limits: Vec<usize>,
    /// Without a number or a date in the time column.
    no_time: Vec<usize>,
}

/// Columns that make up the series.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// One series per column ("Select Variables" in ProUCL).
    pub value_columns: Vec<String>,
    /// Splits every variable by group.
    pub group_column: Option<String>,
    /// Columns flagging the nondetects: none, one for every variable, or one per value
    /// column in the same order, blank for a variable without one.
    pub nd_flag_columns: Vec<String>,
    /// Value of the flag that marks a nondetect. None: 0 for a ProUCL status column
    /// ("D_" name, 0/1 values), "ND" otherwise; any other column is an error.
    pub nd_flag_value: Option<String>,
    /// Detection limits of the nondetects. None: the value column carries them, as in ProUCL.
    pub detection_limit_column: Option<String>,
    /// Times of the observations, for trends: numbers, or dates such as 2026-01-31. A row without
    /// one is missing.
    pub time_column: Option<String>,
}

impl Table {
    /// Reads .xls, .xlsx, .xlsm (one worksheet), or CSV for any other extension.
    pub fn read(path: &Path, options: &TableOptions) -> Result<Self> {
        let table = match (is_excel(path), &options.sheet) {
            (true, None) => read_excel(path, 0),
            (true, Some(sheet)) => return Self::read_sheet(path, find_sheet(path, sheet)?),
            (false, Some(_)) => Err(DataError("not an Excel file: it has no worksheets.".into())),
            (false, None) => read_csv(path, options),
        };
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
        with_workbook(path, |workbook| Ok(workbook.sheet_names()))
            .map_err(|e| DataError(format!("{}: {e}", path.display())))
    }

    pub fn column_index(&self, name: &str) -> Result<usize> {
        let wanted = name.trim().to_lowercase();
        self.columns.iter().position(|c| c.trim().to_lowercase() == wanted).ok_or_else(|| {
            DataError(format!("Column '{name}' not found. Available: {}", self.columns.join(", ")))
        })
    }

    pub fn reading(&self, row: usize, column: usize) -> Reading {
        let number = |v: f64| if v >= MISSING_CODE { Reading::MissingCode } else { Reading::Value(v) };
        match &self.rows[row][column] {
            Cell::Empty => Reading::Blank,
            Cell::Number(v) | Cell::Written(v, _) => number(*v),
            Cell::Text(s) => match (s.trim(), s.trim().strip_prefix('<').and_then(parse_number)) {
                ("", _) => Reading::Blank,
                (text, _) if is_ambiguous(text) => Reading::Ambiguous,
                (_, Some(limit)) => match number(limit) {
                    Reading::Value(limit) => Reading::Below(limit),
                    other => other,
                },
                (text, None) => parse_number(text).map_or(Reading::Text, number),
            },
        }
    }

    /// The number of a cell that holds one; None for "<0.5" too.
    pub fn number(&self, row: usize, column: usize) -> Option<f64> {
        match self.reading(row, column) {
            Reading::Value(v) => Some(v),
            _ => None,
        }
    }

    /// Whether the value is a nondetect: written "<0.5", or marked by its status column.
    pub fn is_nondetect(&self, row: usize, column: usize, status: Option<usize>) -> bool {
        match self.reading(row, column) {
            Reading::Below(_) => true,
            Reading::Value(_) => status.is_some_and(|s| matches!(&*self.text(row, s), "0" | "")),
            _ => false,
        }
    }

    /// Trimmed text of a cell; a number in its shortest form.
    pub fn text(&self, row: usize, column: usize) -> Cow<'_, str> {
        match &self.rows[row][column] {
            Cell::Empty => Cow::Borrowed(""),
            Cell::Number(v) | Cell::Written(v, _) => Cow::Owned(v.to_string()),
            Cell::Text(s) => Cow::Borrowed(s.trim()),
        }
    }

    /// A row without anything in it is not an observation, as when reading an Excel file.
    pub fn is_blank(&self, row: usize) -> bool {
        self.rows[row].iter().all(|c| match c {
            Cell::Empty => true,
            Cell::Text(s) => s.trim().is_empty(),
            Cell::Number(_) | Cell::Written(..) => false,
        })
    }

    /// The group of a row, for the group column, as written: "1.10" is not "1.1".
    pub fn group_of(&self, row: usize, column: usize) -> String {
        match (&self.rows[row][column], self.text(row, column)) {
            (Cell::Written(_, text), _) => text.clone(),
            (_, Cow::Borrowed("")) => "(missing group)".to_string(),
            (_, text) => one_line(&text),
        }
    }

    /// Columns with a number, or a "<0.5", in one of their first 100 filled cells, without
    /// `excluded`. An ambiguous "1,234" counts too, so that its warning is seen.
    pub fn numeric_columns(&self, excluded: &[&str]) -> Vec<String> {
        let excluded: Vec<usize> = excluded.iter().filter_map(|name| self.column_index(name).ok()).collect();
        let numeric = |column: usize| {
            let filled = (0..self.rows.len()).filter(|row| self.rows[*row][column] != Cell::Empty);
            filled.take(100).any(|row| match self.reading(row, column) {
                Reading::Value(_) | Reading::Below(_) | Reading::Ambiguous => true,
                Reading::Blank | Reading::Text | Reading::MissingCode => false,
            })
        };
        let columns = (0..self.columns.len()).filter(|c| !excluded.contains(c) && numeric(*c));
        columns.map(|c| self.columns[c].clone()).collect()
    }

    /// Whether one of the first 100 filled cells is a date.
    pub fn holds_dates(&self, column: usize) -> bool {
        let texts = (0..self.rows.len()).map(|row| self.text(row, column)).filter(|text| !text.is_empty());
        texts.take(100).any(|text| date::parse(&text).is_some())
    }

    /// ProUCL's status column of a variable, when it marks some nondetects: "D_" and the
    /// name of the variable, with values 0 or blank (nondetect) and 1.
    pub fn status_column(&self, variable: &str) -> Option<&str> {
        let value = self.column_index(variable).ok()?;
        let column = self.column_index(&format!("D_{}", variable.trim())).ok()?;
        let marks = |row| match &*self.text(row, column) {
            "0" => true,
            "" => self.number(row, value).is_some(),
            _ => false,
        };
        let used = self.holds_status(column) && (0..self.rows.len()).any(marks);
        used.then(|| self.columns[column].trim())
    }

    /// The columns named "D_Zn" when there is a "Zn" too.
    pub fn flag_columns(&self) -> Vec<String> {
        let flags = |c: &&String| {
            let name = c.trim();
            let rest = name.get(2..).filter(|_| name[..2].eq_ignore_ascii_case("D_"));
            rest.is_some_and(|rest| self.column_index(rest).is_ok())
        };
        self.columns.iter().filter(flags).cloned().collect()
    }

    /// Only 0 and 1, blanks aside, and at least one of them.
    fn holds_status(&self, column: usize) -> bool {
        let values = || (0..self.rows.len()).map(|row| self.text(row, column)).filter(|v| !v.is_empty());
        values().next().is_some() && values().all(|v| v == "0" || v == "1")
    }

    /// The "D_" columns that cannot mark nondetects, and why, in words.
    pub fn unused_flags(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, name) in self.columns.iter().map(|c| c.trim()).enumerate() {
            let Some(rest) =
                name.get(2..).filter(|_| name.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("D_")))
            else {
                continue;
            };
            if self.column_index(rest).is_err() {
                out.push(format!("{name} marks no nondetects: there is no column {rest}."));
                continue;
            }
            let mut texts = (0..self.rows.len()).map(|row| self.text(row, i));
            let why = match texts.find(|v| !matches!(&**v, "" | "0" | "1")) {
                Some(other) => format!("it holds values other than 0 and 1, such as \"{other}\""),
                None if !self.holds_status(i) => "it is empty".into(),
                None => continue,
            };
            out.push(format!("{name} is not used: {why}. Its nondetects, if any, count as detected."));
        }
        out
    }

    /// The incomplete rows of a CSV file, in words.
    pub fn short_rows_note(&self) -> Option<String> {
        let what = match self.short_rows.len() {
            0 => return None,
            1 => "1 row has".to_string(),
            n => format!("{n} rows have"),
        };
        let rows = rows_text(&self.short_rows);
        Some(format!("{what} fewer cells than the header: the last ones are read as blank ({rows})"))
    }

    /// One series per group and variable, groups in order of appearance.
    pub fn series(&self, selection: &Selection) -> Result<Vec<Series>> {
        Ok(self.series_and_notes(selection)?.0)
    }

    /// The series, and what the selected columns hold besides plain numbers, in words.
    pub fn series_and_notes(&self, selection: &Selection) -> Result<(Vec<Series>, Vec<String>)> {
        let (series, notes) = self.select(selection)?;
        let names = selection.value_columns.iter().enumerate();
        let flag = |i: usize| {
            let flags = &selection.nd_flag_columns;
            flags.get(i).or(flags.first()).map_or("", |f| f.trim())
        };
        let time = selection.time_column.as_deref().unwrap_or_default().trim();
        let notes = names.zip(notes).flat_map(|((i, name), n)| n.sentences(name.trim(), flag(i), time));
        Ok((series, notes.collect()))
    }

    fn select(&self, selection: &Selection) -> Result<(Vec<Series>, Vec<Notes>)> {
        let optional = |name: &Option<String>| name.as_ref().map(|n| self.column_index(n)).transpose();
        let values: Vec<usize> =
            selection.value_columns.iter().map(|c| self.column_index(c)).collect::<Result<_>>()?;
        let group = optional(&selection.group_column)?;
        let limit = optional(&selection.detection_limit_column)?;
        let time = optional(&selection.time_column)?;
        let clock = match time {
            Some(column) if self.holds_dates(column) => Clock::Dates,
            Some(_) => Clock::Numbers,
            None => Clock::Events,
        };
        let flags = selection.nd_flag_columns.iter().map(|name| {
            if name.is_empty() {
                return Ok(None);
            }
            let column = self.column_index(name)?;
            let marker = match &selection.nd_flag_value {
                Some(value) => value.trim().to_string(),
                None => self.default_flag_value(column)?,
            };
            let blank_marks = marker == "0" && self.is_status(column);
            Ok(Some(Flag { column, marker, blank_marks }))
        });
        let flags: Vec<Option<Flag>> = flags.collect::<Result<_>>()?;
        if flags.len() > 1 && flags.len() != values.len() {
            return Err(DataError(format!(
                "{} nondetect flag columns for {} value columns: give one for all, or one each in the same \
                 order.",
                flags.len(),
                values.len()
            )));
        }

        let mut notes: Vec<Notes> = values.iter().map(|_| Notes::default()).collect();
        let mut series: Vec<Series> = Vec::new();
        // Position in `series` of the first variable of each group.
        let mut first: HashMap<String, usize> = HashMap::new();
        for row in (0..self.rows.len()).filter(|row| !self.is_blank(*row)) {
            let key = group.map_or(String::new(), |g| self.group_of(row, g));
            let start = *first.entry(key).or_insert_with_key(|key| {
                series.extend(selection.value_columns.iter().map(|name| Series {
                    point: key.clone(),
                    parameter: name.trim().to_string(),
                    observations: Vec::new(),
                    missing: 0,
                    left_out: 0,
                    times: Vec::new(),
                    clock,
                    rows: Vec::new(),
                }));
                series.len() - values.len()
            });
            for (i, (target, column)) in series[start..].iter_mut().zip(&values).enumerate() {
                let reading = self.reading(row, *column);
                let flag = flags.get(i).or(flags.first()).and_then(Option::as_ref);
                let text = flag.map_or(Cow::Borrowed(""), |f| self.text(row, f.column));
                let flagged = flag.is_some_and(|f| text.eq_ignore_ascii_case(&f.marker));
                let blank_flag = text.is_empty() && flag.is_some_and(|f| f.blank_marks);
                let limit = || match self.reading(row, limit?) {
                    Reading::Value(v) | Reading::Below(v) => Some(v),
                    _ => None,
                };
                let (notes, number) = (&mut notes[i], row + 1);
                let observation = match reading {
                    Reading::Below(v) => {
                        if !flagged && !text.is_empty() {
                            notes.contradicted.push(number);
                        }
                        Some(Observation::nondetect(v))
                    }
                    Reading::Value(v) if flagged || blank_flag => {
                        if blank_flag {
                            notes.blank_flags.push(number);
                        }
                        Some(Observation::nondetect(limit().unwrap_or(v)))
                    }
                    Reading::Value(v) => Some(Observation::detect(v)),
                    Reading::Text | Reading::Ambiguous => {
                        let list =
                            if reading == Reading::Text { &mut notes.texts } else { &mut notes.commas };
                        let text = self.text(row, *column);
                        match list.iter_mut().find(|(t, _)| *t == text) {
                            Some((_, rows)) => rows.push(number),
                            None => list.push((text.into_owned(), vec![number])),
                        }
                        None
                    }
                    Reading::MissingCode => {
                        notes.missing_code.push(number);
                        None
                    }
                    Reading::Blank => None,
                };
                let at = match (time, clock) {
                    (Some(t), Clock::Dates) => date::parse(&self.text(row, t)),
                    (Some(t), _) => self.number(row, t),
                    (None, _) => Some((target.observations.len() + target.missing + 1) as f64),
                };
                if observation.is_some() && at.is_none() {
                    notes.no_time.push(number);
                }
                if observation.is_some_and(|o| o.nondetect && o.value == 0.0) {
                    notes.zero_limits.push(number);
                }
                let (Some(observation), Some(at)) = (observation, at) else {
                    target.missing += 1;
                    target.left_out += usize::from(reading != Reading::Blank);
                    continue;
                };
                target.times.push(at);
                target.observations.push(observation);
                target.rows.push(row + 1);
            }
        }
        Ok((series, notes))
    }

    /// A status column of ProUCL: only the "D_" name fixes the meaning of 0/1, elsewhere 1
    /// may mark the censored rows.
    fn is_status(&self, column: usize) -> bool {
        let prefix = self.columns[column].trim().get(..2);
        prefix.is_some_and(|p| p.eq_ignore_ascii_case("D_")) && self.holds_status(column)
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
        if self.is_status(column) {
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

impl Notes {
    fn sentences(&self, name: &str, flag: &str, time: &str) -> Vec<String> {
        let mut out = Vec::new();
        let kinds = [
            (&self.texts, "is not a number and is left out", "are not numbers and are left out"),
            (
                &self.commas,
                "is left out, because its comma may mark decimals or thousands (write it without)",
                "are left out, because their comma may mark decimals or thousands (write them without)",
            ),
        ];
        for (texts, one, many) in kinds {
            let count = texts.iter().map(|(_, rows)| rows.len()).sum::<usize>();
            if count == 0 {
                continue;
            }
            let shown = texts.iter().take(4).map(|(text, rows)| format!("\"{text}\" ({})", rows_text(rows)));
            let more = texts.len().saturating_sub(4);
            let more = if more > 0 { format!(" and {more} other texts") } else { String::new() };
            let shown = shown.collect::<Vec<_>>().join(", ");
            let what = if count == 1 { format!("cell {one}") } else { format!("cells {many}") };
            out.push(format!("{name}: {count} {what}: {shown}{more}"));
        }
        let mut say = |rows: &[usize], one: &str, many: &str| match rows.len() {
            0 => {}
            1 => out.push(format!("1 {one} ({})", rows_text(rows))),
            n => out.push(format!("{n} {many} ({})", rows_text(rows))),
        };
        say(
            &self.missing_code,
            &format!("value of {name} is 1E31 or more and counts as missing, as in ProUCL"),
            &format!("values of {name} are 1E31 or more and count as missing, as in ProUCL"),
        );
        say(
            &self.blank_flags,
            &format!("blank in {flag} beside a value of {name} marks a nondetect, as in ProUCL"),
            &format!("blanks in {flag} beside values of {name} mark nondetects, as in ProUCL"),
        );
        say(
            &self.contradicted,
            &format!("value of {name} is written with < but {flag} says detected: it counts as a nondetect"),
            &format!(
                "values of {name} are written with < but {flag} says detected: they count as nondetects"
            ),
        );
        say(
            &self.zero_limits,
            &format!("nondetect of {name} has a detection limit of 0: check it"),
            &format!("nondetects of {name} have a detection limit of 0: check them"),
        );
        say(
            &self.no_time,
            &format!("value of {name} has no number or date in {time} and is left out"),
            &format!("values of {name} have no number or date in {time} and are left out"),
        );
        out
    }
}

/// "row 3", "rows 3, 4, 5, 6, 7 and 88 more"
fn rows_text(rows: &[usize]) -> String {
    let shown = rows.iter().take(5).map(usize::to_string).collect::<Vec<_>>().join(", ");
    match rows.len() {
        1 => format!("row {shown}"),
        n if n > 5 => format!("rows {shown} and {} more", n - 5),
        _ => format!("rows {shown}"),
    }
}

/// Position from 0 of a worksheet given by name, or by number from 1.
fn find_sheet(path: &Path, wanted: &str) -> Result<usize> {
    let names = Table::sheet_names(path)?;
    let named = names.iter().position(|n| n.trim().eq_ignore_ascii_case(wanted.trim()));
    let numbered = || wanted.trim().parse::<usize>().ok().filter(|n| (1..=names.len()).contains(n));
    named.or_else(|| numbered().map(|n| n - 1)).ok_or_else(|| {
        DataError(format!(
            "{}: worksheet '{wanted}' not found. Available: {}",
            path.display(),
            names.join(", ")
        ))
    })
}

/// A second column with the same name would never be reached: it becomes "Zn (2)".
pub(crate) fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut taken: HashSet<String> = HashSet::new();
    let unique = |name: String| {
        let copies = (2..).map(|i| format!("{} ({i})", name.trim()));
        let mut names = std::iter::once(name.clone()).chain(copies);
        names.find(|n| taken.insert(n.trim().to_lowercase())).expect("an unused number exists")
    };
    names.into_iter().map(unique).collect()
}

fn column_name(text: &str, index: usize) -> String {
    let text = one_line(text);
    if text.is_empty() { format!("V{}", index + 1) } else { text }
}

/// Trimmed, with a space for each line end: a name takes one line of a sheet.
fn one_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

fn is_excel(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    matches!(extension.as_str(), "xls" | "xlsx" | "xlsm")
}

/// A workbook by its extension. calamine 0.38 may panic on a damaged file (RUSTSEC-2026-0628).
fn with_workbook<T>(path: &Path, read: impl FnOnce(&mut Workbook) -> Result<T>) -> Result<T> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut workbook = calamine::open_workbook_auto(path).map_err(|e| DataError(e.to_string()))?;
        read(&mut workbook)
    }));
    result.unwrap_or_else(|_| Err(DataError("the file is damaged.".into())))
}

type Workbook = Sheets<BufReader<File>>;

/// Most cells of a worksheet, blank ones between the others included.
const MOST_CELLS: usize = 50_000_000;

fn read_excel(path: &Path, index: usize) -> Result<Table> {
    let mut rows = with_workbook(path, |workbook| filled_rows(workbook, index))?.into_iter();
    // The used range may start after column A.
    let (offset, header) = rows.next().unwrap_or_default();
    let columns = header.iter().enumerate().map(|(i, cell)| column_name(&cell.to_string(), offset + i));
    let columns = unique_names(columns.collect());
    let mut rows: Vec<Vec<Cell>> = rows
        .map(|(_, row)| row.iter().map(excel_cell).collect::<Vec<_>>())
        .filter(|row| row.iter().any(|c| *c != Cell::Empty))
        .collect();
    for column in 0..columns.len() {
        let texts = rows.iter().filter_map(|row| match &row[column] {
            Cell::Text(text) => Some(text.as_str()),
            _ => None,
        });
        let commas = column_commas(texts, Commas::Unknown);
        for cell in rows.iter_mut().map(|row| &mut row[column]) {
            if let Cell::Text(text) = cell
                && is_ambiguous(text)
            {
                *cell = Cell::read(text, commas);
            }
        }
    }
    Ok(Table { columns, rows, short_rows: Vec::new() })
}

/// The rows of a worksheet that hold something, all as wide as the used range, and its first
/// column.
fn filled_rows(workbook: &mut Workbook, index: usize) -> Result<Vec<(usize, Vec<Data>)>> {
    let missing = || DataError(format!("no worksheet {}", index + 1));
    let fail = |e: calamine::Error| DataError(e.to_string());
    let Sheets::Xlsx(xlsx) = workbook else {
        let sheet = workbook.worksheet_range_at(index).ok_or_else(missing)?.map_err(fail)?;
        let offset = sheet.start().map_or(0, |(_, column)| column as usize);
        return Ok(sheet.rows().map(|row| (offset, row.to_vec())).collect());
    };
    // Cell by cell: calamine makes room for the whole used range, and one cell forgotten in the
    // last row and column would take 550 GB.
    let name = xlsx.sheet_names().get(index).cloned().ok_or_else(missing)?;
    let mut filled: BTreeMap<u32, Vec<(usize, Data)>> = BTreeMap::new();
    let mut reader = match xlsx.worksheet_cells_reader(&name) {
        Err(XlsxError::NotAWorksheet(_)) => return Ok(Vec::new()),
        reader => reader.map_err(|e| fail(e.into()))?,
    };
    while let Some(cell) = reader.next_cell().map_err(|e| fail(e.into()))? {
        let (row, column) = cell.get_position();
        let value = Data::from(cell.get_value().clone());
        if value != Data::Empty {
            filled.entry(row).or_default().push((column as usize, value));
        }
    }
    let columns = || filled.values().flatten().map(|(column, _)| *column);
    let (Some(first), Some(last)) = (columns().min(), columns().max()) else { return Ok(Vec::new()) };
    let width = last - first + 1;
    if filled.len().saturating_mul(width) > MOST_CELLS {
        return Err(DataError(format!(
            "worksheet '{name}' is too large: {} rows of {width} columns. Look for a cell forgotten far from \
             the data.",
            filled.len()
        )));
    }
    let row = |cells: Vec<(usize, Data)>| {
        let mut row = vec![Data::Empty; width];
        cells.into_iter().for_each(|(column, value)| row[column - first] = value);
        (first, row)
    };
    Ok(filled.into_values().map(row).collect())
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
    let text = decode(&bytes);
    let first_line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let separator = options.separator.unwrap_or_else(|| detect_separator(first_line));
    let mut records = records(&text, separator);
    records.retain(|(_, fields)| fields.len() > 1 || !fields[0].trim().is_empty());
    let Some((_, first)) = records.first() else {
        return Ok(Table { columns: Vec::new(), rows: Vec::new(), short_rows: Vec::new() });
    };
    let name = |(i, field): (usize, &String)| column_name(if options.has_header { field } else { "" }, i);
    let columns: Vec<String> = first.iter().enumerate().map(name).collect();
    let width = columns.len();
    let records = records.split_off(usize::from(options.has_header));
    if let Some((line, fields)) = records.iter().find(|(_, fields)| fields.len() > width) {
        return Err(DataError(format!(
            "line {line}: {} fields but the header declares {width} columns.",
            fields.len()
        )));
    }
    let short = records.iter().enumerate().filter(|(_, (_, fields))| fields.len() < width);
    let short_rows = short.map(|(i, _)| i + 1).collect();
    let records: Vec<Vec<String>> = records.into_iter().map(|(_, fields)| fields).collect();
    // Where ';' parts the columns, the comma marks the decimals. A file of one column has no
    // separator to tell.
    let hint = if separator == ';' && (width > 1 || options.separator.is_some()) {
        Commas::Decimal
    } else {
        Commas::Unknown
    };
    let mut rows = cells(&records, hint, options.name_columns);
    rows.iter_mut().for_each(|row| row.resize(width, Cell::Empty));
    Ok(Table { columns: unique_names(columns), rows, short_rows })
}
