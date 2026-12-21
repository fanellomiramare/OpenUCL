//! Trend sheet: Mann-Kendall, Theil-Sen, least squares, on the times of the series or, without
//! them, in file order.

use openucl_core::format::significant;
use openucl_core::trend::Trend;
use openucl_data::Series;

use crate::sheet::{Fact, Sheet, Tone};
use crate::ucl::values_fact;
use crate::{Pick, Report, Source, cell, identification, num, p_value, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 13] = [
    "point", "parameter", "n", "nd", "nd_pct", "mk_s", "mk_z", "mk_p_one_sided", "trend", "theil_sen_slope",
    "ols_slope", "ols_intercept", "ols_r2",
];

/// `pick`: Mann-Kendall or Theil-Sen, as ProUCL's menu, or All; `alpha`: the level of the
/// conclusion and of the Theil-Sen limits.
pub fn report(s: &Series, source: &Source, alpha: f64, pick: Pick) -> Result<Report, String> {
    let values: Vec<f64> = s.observations.iter().map(|o| o.value).collect();
    let t = Trend::compute(&s.times, &values, alpha).map_err(|e| e.to_string())?;
    let mk = t.mann_kendall;
    let level = significant(alpha, 2);
    let trend = match (mk.p_value < alpha, mk.s > 0.0) {
        (false, _) => "no trend",
        (true, true) => "increasing",
        (true, false) => "decreasing",
    };
    let mut warnings = Vec::new();
    let title = match pick {
        Pick::TheilSen => "THEIL-SEN TREND TEST",
        Pick::MannKendall => "MANN-KENDALL TREND TEST",
        _ => "TREND ANALYSIS",
    };
    let confidence = format!("confidence {}%", significant(100.0 * (1.0 - alpha), 4));
    let mut sheet =
        Sheet::new(title, vec![("input", source.to_string()), series_header(s), ("options", confidence)]);
    let order = if s.times.is_empty() {
        "no time column: the rows are taken in file order, at times 0, 1, 2 and so on"
    } else {
        "in the order of the time column; values at the same time are not compared by Mann-Kendall"
    };
    let notes = sheet.section("notes", &[]);
    notes.note(format!("{order}."));
    notes.note("nondetects enter with their detection limit value.");

    sheet.key.push(values_fact(s));
    let (word, tone) = match trend {
        "increasing" => ("Increasing trend", Tone::Failed),
        "decreasing" => ("Decreasing trend", Tone::Passed),
        _ => ("No trend shown", Tone::Plain),
    };
    let detail = format!("p = {} (one-sided), alpha {level}", p_value(mk.p_value));
    sheet.key.push(Fact::new("Mann-Kendall", word, detail, tone));

    let section = sheet.section("mann-kendall trend test", &["statistic", "value"]);
    section.row(["S", &num(mk.s)]);
    section.row(["sd of S", &num(mk.sd)]);
    section.row(["z (continuity corrected)", &num(mk.z)]);
    section.row(["p (one-sided, normal approximation)", &p_value(mk.p_value)]);
    section.row([&format!("trend at alpha {level}"), trend]);
    section.note("the p-value is one-sided, in the direction of S, as ProUCL's approximate p-value.");

    if let (Some(ts), true) = (&t.theil_sen, pick.shows(Pick::TheilSen)) {
        let percent = significant(100.0 * (1.0 - alpha), 4);
        let section = sheet.section("theil-sen trend line", &["statistic", "value"]);
        section.row(["times", &ts.times.to_string()]);
        section.row(["replicates averaged", &ts.replicates.to_string()]);
        section.row(["slopes", &ts.slopes.to_string()]);
        section.row(["slope (median of the slopes)", &num(ts.slope)]);
        section.row(["intercept", &num(ts.intercept)]);
        section.row([&format!("one-sided {percent}% lower limit of the slope"), &num(ts.lower_one_sided)]);
        section.row([&format!("{percent}% LCL of the slope"), &num(ts.lower)]);
        section.row([&format!("{percent}% UCL of the slope"), &num(ts.upper)]);
        section.row(["Mann-Kendall S of the averaged values", &num(ts.mann_kendall.s)]);
        section.note("values at the same time are averaged first, as ProUCL's default (Average Replicates).");
        section.note("intercept = median of the values - slope x median of the times.");
        section.note(
            "limits by Gilbert (1987): the UCL is the slope of rank M2 + 1; ProUCL 5.2 takes rank M2, which \
             gives a smaller UCL.",
        );
        sheet.key.push(Fact::new(
            "Theil-Sen slope",
            num(ts.slope),
            format!("{percent}% limits {} to {}", num(ts.lower), num(ts.upper)),
            Tone::Plain,
        ));
        if pick == Pick::TheilSen {
            let columns = ["time", "value", "estimate", "residual"];
            let section = sheet.section("theil-sen estimates and residuals", &columns);
            for (time, value) in &ts.points {
                let estimate = ts.intercept + ts.slope * time;
                section.row([&num(*time), &num(*value), &num(estimate), &num(value - estimate)]);
            }
        }
    }
    if t.theil_sen.is_none() {
        warnings.push("Theil-Sen not computed above n = 5000".into());
    }
    let r = t.regression;
    let section = sheet.section("least squares line", &["statistic", "value"]);
    section.row(["slope", &num(r.slope)]);
    section.row(["intercept", &num(r.intercept)]);
    section.row(["R-squared", &num(r.r2)]);
    section.row(["slope p (two-sided)", &p_value(r.p_value)]);

    let mut cells = identification(s);
    cells.extend([mk.s, mk.z, mk.p_value].map(cell));
    cells.extend([trend.to_string(), cell(t.theil_sen.as_ref().map(|ts| ts.slope))]);
    cells.extend([r.slope, r.intercept, r.r2].map(cell));
    Ok(Report { sheet, cells, warnings })
}
