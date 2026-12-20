//! Trend sheet: Mann-Kendall, Theil-Sen, least squares.

use openucl_core::trend::Trend;
use openucl_data::Series;

use crate::sheet::Sheet;
use crate::{Report, Source, cell, identification, num, p_value, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 13] = [
    "point", "parameter", "n", "nd", "nd_pct", "mk_s", "mk_z", "mk_p_two_sided", "trend", "theil_sen_slope",
    "ols_slope", "ols_intercept", "ols_r2",
];

/// The observations are taken in file order, as a time series.
pub fn report(s: &Series, source: &Source) -> Result<Report, String> {
    let values: Vec<f64> = s.observations.iter().map(|o| o.value).collect();
    if values.len() < 4 {
        return Err("fewer than 4 observations".into());
    }
    let t = Trend::compute(&values).map_err(|e| e.to_string())?;
    let trend = if t.p_value >= 0.05 {
        "no trend"
    } else if t.s > 0.0 {
        "increasing"
    } else {
        "decreasing"
    };
    let mut warnings = Vec::new();
    let mut sheet = Sheet::new("TREND ANALYSIS", vec![("input", source.to_string()), series_header(s)]);
    sheet
        .section("notes", &[])
        .note("series order = time order; nondetects enter with their detection limit value.");

    let section = sheet.section("mann-kendall trend test", &["statistic", "value"]);
    section.row(["S", &num(t.s)]);
    section.row(["z (continuity corrected)", &num(t.z)]);
    section.row(["p (two-sided)", &p_value(t.p_value)]);
    section.row(["trend at 5% (two-sided)", trend]);

    let section = sheet.section("slopes", &["method", "slope", "extra"]);
    let extra = if t.theil_sen.is_some() {
        "median of all pairwise slopes"
    } else {
        warnings.push("Theil-Sen not computed above n = 5000".into());
        "not computed above n = 5000"
    };
    section.row(["Theil-Sen", &num(t.theil_sen), extra]);
    let r = t.regression;
    section.row(["OLS slope", &num(r.slope), &format!("intercept {}", num(r.intercept))]);
    section.row(["OLS R-squared", &num(r.r2), &format!("slope p (two-sided) = {}", p_value(r.p_value))]);

    let mut cells = identification(s);
    cells.extend([t.s, t.z, t.p_value].map(cell));
    cells.extend([trend.to_string(), cell(t.theil_sen)]);
    cells.extend([r.slope, r.intercept, r.r2].map(cell));
    Ok(Report { sheet, cells, warnings })
}
