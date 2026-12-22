//! Readers of the OpenUCL input files: long tables, one observation per row, as ProUCL
//! uses them ([`Table`]), with the changes the window makes to them; packed files, one
//! series per row ([`packed`]).

use openucl_core::Observation;

mod edit;
pub mod packed;
mod table;

pub use edit::{Imputed, Model};
pub use table::{Cell, Reading, Selection, Table, TableOptions};

/// A file that cannot be read, or a selection that does not fit it.
#[derive(Debug, Clone, PartialEq)]
pub struct DataError(pub String);

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DataError {}

pub type Result<T> = std::result::Result<T, DataError>;

/// One series: the observations of a parameter at a point (or group).
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub point: String,
    pub parameter: String,
    pub observations: Vec<Observation>,
    /// Cells or tokens skipped because no value is there.
    pub missing: usize,
    /// How many of the missing ones held something: a text, 1E31 and over, a value without time.
    pub left_out: usize,
    /// The time of each observation, as [`Clock`] says.
    pub times: Vec<f64>,
    pub clock: Clock,
    /// The row of each observation in the table, from 1; empty for a packed file, where the
    /// series is one row.
    pub rows: Vec<usize>,
}

/// What the times of a series are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Clock {
    /// The place of the observation in its series, from 1; a missing value keeps its own.
    #[default]
    Events,
    /// The numbers of a time column.
    Numbers,
    /// The dates of a time column, in days as [`openucl_core::date`].
    Dates,
}

impl Series {
    /// Detected values in file order.
    pub fn detects(&self) -> Vec<f64> {
        self.observations.iter().filter(|o| !o.nondetect).map(|o| o.value).collect()
    }
}

/// ProUCL's code of a missing value, with everything above it (User Guide 1.2.4).
pub(crate) const MISSING_CODE: f64 = 1e31;

/// A finite number with '.' or ',' as decimal separator. "NaN", "Infinity" and
/// overflowing tokens such as "1e999" are not numbers.
pub(crate) fn parse_number(token: &str) -> Option<f64> {
    let token = token.trim();
    token.parse().or_else(|_| token.replace(',', ".").parse()).ok().filter(|v: &f64| v.is_finite())
}

/// Splits a CSV line; quoted fields may hold the separator, and `""` is a quote.
pub(crate) fn split_line(line: &str, separator: char) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let field = fields.last_mut().expect("there is always a current field");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            _ if c == separator && !quoted => fields.push(String::new()),
            _ => field.push(c),
        }
    }
    fields
}

/// The separator among ';', ',' and tab that gives the most fields, ';' on ties. '|' is
/// left out: it is the recommended separator of packed values.
pub(crate) fn detect_separator(line: &str) -> char {
    [',', '\t']
        .into_iter()
        .fold(';', |best, c| if split_line(line, c).len() > split_line(line, best).len() { c } else { best })
}
