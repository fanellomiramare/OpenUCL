//! Result sheets and batch summaries, shared by the front ends so that the numbers and
//! their labels are the same everywhere.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use openucl_core::format::significant;
use openucl_core::sample::{mean, median, standard_deviation};
use openucl_data::Series;

pub mod batch;
pub mod btv;
pub mod figure;
pub mod gof;
pub mod graph;
pub mod hypothesis;
pub mod listing;
pub mod outliers;
pub mod parallel;
pub mod sheet;
pub mod stats;
pub mod trend;
pub mod ucl;
pub mod workbook;

use sheet::Sheet;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One distribution at a time, as the ProUCL menus offer, or every method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    All,
    Normal,
    Gamma,
    Lognormal,
    Nonparametric,
}

impl Focus {
    /// In the order of the menus.
    pub const MENU: [Focus; 5] =
        [Focus::Normal, Focus::Gamma, Focus::Lognormal, Focus::Nonparametric, Focus::All];

    pub fn label(self) -> &'static str {
        match self {
            Focus::All => "All",
            Focus::Normal => "Normal",
            Focus::Gamma => "Gamma",
            Focus::Lognormal => "Lognormal",
            Focus::Nonparametric => "Nonparametric",
        }
    }

    /// Whether a row of `family` belongs on the sheet; rows of no family are on every sheet.
    fn shows(self, family: Option<Focus>) -> bool {
        self == Focus::All || family.is_none_or(|f| f == self)
    }
}

/// The test a menu entry asks for, as ProUCL offers one at a time; All for every test of the
/// module, as the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pick {
    #[default]
    All,
    /// Student's t; with two samples also Satterthwaite and the F test, as ProUCL.
    T,
    Sign,
    SignedRank,
    Wmw,
    Gehan,
    TaroneWare,
    Anova,
    KruskalWallis,
    MannKendall,
    TheilSen,
}

impl Pick {
    pub fn shows(self, test: Pick) -> bool {
        self == Pick::All || self == test
    }
}

/// What a module produces for one series or comparison.
#[derive(Debug, Clone)]
pub struct Report {
    pub sheet: Sheet,
    /// Cells of the summary row, in the order of the module's header.
    pub cells: Vec<String>,
    pub warnings: Vec<String>,
}

/// The input file as named on the sheets.
#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    /// First bytes of its SHA-256, to recognise the same data later.
    pub hash: String,
}

impl Source {
    pub fn new(path: &Path) -> Result<Self, String> {
        let name = path.display().to_string();
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        Ok(Self::of_bytes(name, &bytes))
    }

    /// Data that are not a file on disk, such as a table changed in the window.
    pub fn of_bytes(name: String, bytes: &[u8]) -> Self {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(bytes).iter().take(4).map(|b| format!("{b:02x}")).collect();
        Self { name, hash }
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (sha256 {}...)", self.name, self.hash)
    }
}

thread_local! {
    static DIGITS: std::cell::Cell<usize> = const { std::cell::Cell::new(6) };
}

/// The significant digits of [`num`] and [`cell`] in the sheets made on this thread: 6, or
/// [`FULL_PRECISION`] when the window asks for it (decision #113).
pub fn set_digits(digits: usize) {
    DIGITS.set(digits);
}

fn digits() -> usize {
    DIGITS.get()
}

/// The window's Full Precision; ProUCL's shows 7 decimals.
pub const FULL_PRECISION: usize = 10;

/// Six significant digits for the sheets (see [`set_digits`]), "-" for a missing value.
pub fn num(v: impl Into<Option<f64>>) -> String {
    match v.into().filter(|v| !v.is_nan()) {
        Some(v) => significant(v, DIGITS.get()),
        None => "-".into(),
    }
}

/// As [`num`] for the summaries, where a missing value is an empty cell.
pub fn cell(v: impl Into<Option<f64>>) -> String {
    v.into().filter(|v| !v.is_nan()).map_or_else(String::new, |v| significant(v, DIGITS.get()))
}

/// 0.95 as "95".
fn percent(fraction: f64) -> String {
    significant(100.0 * fraction, 4)
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn p_value(p: f64) -> String {
    if p < 1e-4 { "<1e-4".into() } else { num(p) }
}

fn nondetects(s: &Series) -> usize {
    s.observations.iter().filter(|o| o.nondetect).count()
}

/// Share of nondetects, "0" for an empty series.
fn nondetect_percent(s: &Series) -> String {
    percent(nondetects(s) as f64 / s.observations.len().max(1) as f64)
}

/// Point, parameter, n, nondetects and their share: how the summary rows begin.
pub fn identification(s: &Series) -> Vec<String> {
    let counts = [s.observations.len(), nondetects(s)].map(|n| n.to_string());
    [s.point.clone(), s.parameter.clone()].into_iter().chain(counts).chain([nondetect_percent(s)]).collect()
}

/// Minimum, maximum, median, mean and sd of the detects, for the summaries.
fn detect_cells(detects: &[f64]) -> [String; 5] {
    let min = detects.iter().copied().fold(f64::INFINITY, f64::min);
    let max = detects.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [min, max, median(detects.to_vec()), mean(detects), standard_deviation(detects)].map(cell)
}

/// "MW-01 / TCE", or the parameter alone without a point.
pub fn series_name(point: &str, parameter: &str) -> String {
    if point.is_empty() { parameter.into() } else { format!("{point} / {parameter}") }
}

fn series_header(s: &Series) -> (&'static str, String) {
    let (n, nd) = (s.observations.len(), nondetects(s));
    let share = nondetect_percent(s);
    let name = series_name(&s.point, &s.parameter);
    let text = format!("{name}    n = {n}    detects = {}    ND = {nd} ({share}%)", n - nd);
    ("series", text)
}

/// "2026-12-19 15:04 UTC"
pub fn utc_now() -> String {
    utc(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn utc(seconds: u64) -> String {
    // Civil date from the days since 1970, counting years from 1 March (H. Hinnant).
    let days = seconds / 86400 + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    let (hour, minute) = (seconds / 3600 % 24, seconds / 60 % 60);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
#[test]
fn utc_dates() {
    assert_eq!(utc(0), "1970-01-01 00:00 UTC");
    assert_eq!(utc(1_709_210_096), "2024-02-29 12:34 UTC");
    assert_eq!(utc(1_798_761_599), "2026-12-31 23:59 UTC");
}
