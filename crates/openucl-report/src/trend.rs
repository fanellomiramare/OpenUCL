//! Trend sheet: Mann-Kendall, Theil-Sen, least squares, on the times of the series or, without
//! them, on the place of each value in its series.

use openucl_core::format::significant;
use openucl_core::gof::ShapiroWilk;
use openucl_core::trend::{MannKendall, Trend};
use openucl_core::{date, student_t};
use openucl_data::{Clock, Series};

use crate::sheet::{Fact, Sheet, Tone};
use crate::ucl::values_fact;
use crate::{Report, Source, cell, identification, num, p_value, percent, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 17] = [
    "point", "parameter", "n", "nd", "nd_pct", "mk_s", "mk_z", "mk_p_one_sided", "trend", "theil_sen_slope",
    "ols_slope", "ols_intercept", "ols_r2", "theil_sen_lcl", "theil_sen_ucl", "ols_p_two_sided", "slope_per",
];

/// The slopes of a series: how many of its times make a unit, and the unit.
pub fn per(clock: Clock) -> (f64, &'static str) {
    match clock {
        Clock::Events => (1.0, "event"),
        Clock::Numbers => (1.0, "unit of time"),
        Clock::Dates => (365.25, "year"),
    }
}

/// A time as it is written: a date, or a number.
pub fn time_text(clock: Clock, t: f64) -> String {
    if clock == Clock::Dates { date::text(t) } else { num(t) }
}

pub fn compute(s: &Series, alpha: f64) -> Result<Trend, String> {
    let values: Vec<f64> = s.observations.iter().map(|o| o.value).collect();
    Trend::compute(&s.times, &values, alpha).map_err(|e| e.0)
}

/// "p = 0.0191"
pub fn p_text(p: f64) -> String {
    if p < 1e-4 { "p < 0.0001".into() } else { format!("p = {}", significant(p, 3)) }
}

/// The conclusion of the Mann-Kendall test.
pub fn conclusion(mk: &MannKendall, alpha: f64) -> &'static str {
    direction(mk.p_value(), mk.s, alpha)
}

fn direction(p: f64, sign: f64, alpha: f64) -> &'static str {
    match (p <= alpha, sign > 0.0) {
        (false, _) => "no trend",
        (true, true) => "increasing",
        (true, false) => "decreasing",
    }
}

/// Where the straight lines go below zero, which no concentration does.
pub fn below_zero(s: &Series, t: &Trend, theil_sen: bool, ols: bool) -> Option<String> {
    if s.observations.iter().any(|o| o.value < 0.0) {
        return None;
    }
    let first = s.times.iter().copied().fold(f64::INFINITY, f64::min);
    let last = s.times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let sen = t.theil_sen.as_ref().filter(|_| theil_sen).map(|l| ("Theil-Sen", l.slope, l.intercept));
    let ols = ols.then_some(("OLS", t.regression.slope, t.regression.intercept));
    let below: Vec<String> = (sen.into_iter().chain(ols))
        .map(|(name, slope, intercept)| (name, slope, -intercept / slope))
        .filter(|(_, _, zero)| first < *zero && *zero < last)
        .map(|(name, slope, zero)| {
            let when = if slope < 0.0 { "from" } else { "until" };
            let zero = if s.clock == Clock::Dates { date::text(zero) } else { significant(zero, 4) };
            format!("{name} {when} {zero}")
        })
        .collect();
    (!below.is_empty()).then(|| {
        format!(
            "A straight line goes below zero ({}): it does not describe that part of the data. The \
             Mann-Kendall test does not depend on it.",
            below.join(", ")
        )
    })
}

/// What the user must know before trusting the straight lines.
fn cautions(s: &Series, t: &Trend, alpha: f64) -> Vec<String> {
    let (mk, r) = (&t.mann_kendall, &t.regression);
    let disagree = conclusion(mk, alpha) != direction(r.p_value / 2.0, r.slope, alpha);
    let disagree = disagree.then(|| {
        format!(
            "Mann-Kendall and the OLS line disagree (one-sided p {} and {}). The OLS line can depend on a few \
             far values; Mann-Kendall uses only the order of the values.",
            p_value(mk.p_value()),
            p_value(r.p_value / 2.0)
        )
    });
    below_zero(s, t, true, true).into_iter().chain(disagree).collect()
}

/// `alpha`: the level of the conclusion and of the limits; `values`: also the table with the
/// estimates and the residual of every value.
pub fn report(s: &Series, source: &Source, alpha: f64, values: bool) -> Result<Report, String> {
    let t = compute(s, alpha)?;
    let (mk, r) = (t.mann_kendall, t.regression);
    let level = significant(alpha, 2);
    let trend = conclusion(&mk, alpha);
    let confidence = percent(1.0 - alpha);
    let (unit, name) = per(s.clock);
    let dates = s.clock == Clock::Dates;
    let mut warnings = Vec::new();
    let mut sheet = Sheet::new(
        "TREND ANALYSIS",
        vec![
            ("input", source.to_string()),
            series_header(s),
            ("options", format!("confidence {confidence}%")),
        ],
    );
    let notes = sheet.section("notes", &[]);
    notes.note(match s.clock {
        Clock::Events => {
            "no time column: the times are the events, in file order; a missing value keeps its place."
        }
        Clock::Numbers => "values at the same time are not compared by Mann-Kendall.",
        Clock::Dates => {
            "slopes per year of 365.25 days; values of the same day are not compared by Mann-Kendall."
        }
    });
    notes.note("nondetects enter with their detection limit value.");
    let cautions = cautions(s, &t, alpha);
    sheet.warning = (!cautions.is_empty()).then(|| cautions.join(" "));

    let mut values_fact = values_fact(s);
    if dates {
        let ends = [f64::min, f64::max].map(|f| s.times.iter().copied().reduce(f).unwrap_or(f64::NAN));
        values_fact.detail = format!("{} to {}", date::text(ends[0]), date::text(ends[1]));
    }
    sheet.key.push(values_fact);
    let (word, tone) = match trend {
        "increasing" => ("▲ Increasing", Tone::Failed),
        "decreasing" => ("▼ Decreasing", Tone::Passed),
        _ => ("No trend shown", Tone::Plain),
    };
    let exact = if mk.exact.is_some() { "exact, " } else { "" };
    let detail = format!("{}, {exact}one-sided", p_text(mk.p_value()));
    sheet.key.push(Fact::new("Mann-Kendall", word, detail, tone));

    let section = sheet.section("Mann-Kendall trend test", &["statistic", "value"]);
    section.row(["S", &num(mk.s)]);
    section.row(["sd of S", &num(mk.sd)]);
    section.row(["z (continuity corrected)", &num(mk.z)]);
    if let Some(p) = mk.exact {
        section.row(["p (one-sided, exact)", &p_value(p)]);
    }
    section.row(["p (one-sided, normal approximation)", &p_value(mk.approximate)]);
    section.row([&format!("trend at alpha {level}"), trend]);
    section.note("the p-values are one-sided, in the direction of S, as ProUCL's.");
    section.note(match mk.exact {
        Some(_) => "the conclusion is that of the exact p, as in the Technical Guide below n = 23.",
        None if s.observations.len() < 23 => {
            "no exact p: some values, or some times, are repeated. The conclusion is that of the approximation."
        }
        None => "the exact p is for n below 23; the conclusion is that of the approximation.",
    });

    let slope = |v: f64| num(v * unit);
    if let Some(ts) = &t.theil_sen {
        let section = sheet.section("Theil-Sen trend line", &["statistic", "value"]);
        section.row(["times", &ts.times.to_string()]);
        section.row(["replicates averaged", &ts.replicates.to_string()]);
        section.row(["slopes", &ts.slopes.to_string()]);
        section.row([&format!("slope per {name} (median of the slopes)"), &slope(ts.slope)]);
        if !dates {
            section.row(["intercept", &num(ts.intercept)]);
        }
        let limit = format!("one-sided {confidence}% lower limit of the slope");
        section.row([&limit, &slope(ts.lower_one_sided)]);
        section.row([&format!("{confidence}% LCL of the slope"), &slope(ts.lower)]);
        section.row([&format!("{confidence}% UCL of the slope"), &slope(ts.upper)]);
        section.row(["Mann-Kendall S of the averaged values", &num(ts.mann_kendall.s)]);
        section.note("values at the same time are averaged first, as ProUCL's default (Average Replicates).");
        section.note("the line passes through the median time and the median value.");
        section.note(
            "limits by Gilbert (1987): the UCL is the slope of rank M2 + 1; ProUCL 5.2 takes rank M2, which \
             gives a smaller UCL.",
        );
        sheet.key.push(Fact::new(
            format!("Theil-Sen slope per {name}"),
            slope(ts.slope),
            format!("{confidence}% limits {} to {}", slope(ts.lower), slope(ts.upper)),
            Tone::Plain,
        ));
    } else {
        warnings.push("Theil-Sen not computed above n = 5000".into());
    }

    sheet.key.push(Fact::new(
        format!("OLS slope per {name}"),
        slope(r.slope),
        format!("{} · R² {}", p_text(r.p_value), significant(r.r2, 3)),
        Tone::Plain,
    ));
    let columns = ["parameter", "estimate", "standard error", "t", "p (two-sided)"];
    let section = sheet.section("OLS regression", &columns);
    let df = r.n as f64 - 2.0;
    let mut estimate = |name: &str, value: f64, error: f64, unit: f64| {
        let t = value / error;
        let p = 2.0 * student_t::cdf(-t.abs(), df);
        let test = if error > 0.0 { [num(t), p_value(p)] } else { ["-".into(), "-".into()] };
        let [t, p] = test;
        section.row([name, &num(value * unit), &num(error * unit), &t, &p]);
    };
    estimate(&format!("slope per {name}"), r.slope, r.slope_error, unit);
    if !dates {
        estimate("intercept", r.intercept, r.intercept_error, 1.0);
    }
    let error = r.scale * r.scale * df;
    let columns = ["source", "sum of squares", "df", "mean square", "F"];
    let section = sheet.section("OLS analysis of variance", &columns);
    let model = r.total - error;
    let f = if r.scale > 0.0 { num(model / (r.scale * r.scale)) } else { "-".into() };
    section.row(["regression", &num(model), "1", &num(model), &f]);
    section.row(["error", &num(error), &num(df), &num(r.scale * r.scale), ""]);
    section.row(["total", &num(r.total), &num(df + 1.0), "", ""]);
    let section = sheet.section("OLS fit and residuals", &["statistic", "value"]);
    section.row(["R-squared", &num(r.r2)]);
    section.row(["adjusted R-squared", &num(1.0 - (1.0 - r.r2) * (df + 1.0) / df)]);
    section.row(["scale (square root of the mean squared error)", &num(r.scale)]);
    let residuals: Vec<f64> = residuals(s, &t).collect();
    if let Some(w) = ShapiroWilk::compute(&residuals).ok().filter(|_| r.scale > 0.0) {
        section.row(["Shapiro-Wilk W of the residuals", &num(w.w)]);
        section.row(["Shapiro-Wilk p of the residuals", &p_value(w.p_value)]);
    }
    section.note(
        "the p-values and the limits of the line hold for residuals that follow a normal distribution, \
         scattered around zero with no pattern in time.",
    );

    if values {
        #[rustfmt::skip]
        let columns = [
            "time", "value", "Theil-Sen", "Theil-Sen residual", "OLS", "OLS residual", "residual/scale",
            "LCL", "UCL", "LPL", "UPL",
        ];
        let section = sheet.section("values, estimates and residuals", &columns);
        let k = r.errors(alpha);
        for (i, (&at, o)) in s.times.iter().zip(&s.observations).enumerate() {
            let sen = t.theil_sen.as_ref().map(|ts| ts.at(at));
            let (line, own, new) = (r.at(at), k * r.error(at), k * r.prediction_error(at));
            let scaled = if r.scale > 0.0 { num(residuals[i] / r.scale) } else { "-".into() };
            let below = if o.nondetect { "<" } else { "" };
            section.row([
                &time_text(s.clock, at),
                &format!("{below}{}", num(o.value)),
                &num(sen),
                &num(sen.map(|v| o.value - v)),
                &num(line),
                &num(residuals[i]),
                &scaled,
                &num(line - own),
                &num(line + own),
                &num(line - new),
                &num(line + new),
            ]);
        }
        section.note(format!(
            "LCL and UCL: {confidence}% confidence limits of the OLS line; LPL and UPL: {confidence}% \
             prediction limits of a new value."
        ));
    }

    let mut cells = identification(s);
    cells.extend([mk.s, mk.z, mk.p_value()].map(cell));
    let sen = t.theil_sen.as_ref();
    cells.extend([trend.to_string(), cell(sen.map(|ts| ts.slope * unit))]);
    cells.extend([cell(r.slope * unit), cell((!dates).then_some(r.intercept)), cell(r.r2)]);
    cells.extend([sen.map(|ts| ts.lower * unit), sen.map(|ts| ts.upper * unit)].map(cell));
    cells.extend([cell(r.p_value), name.to_string()]);
    Ok(Report { sheet, cells, warnings })
}

/// The values less the OLS line, in the order of the series.
pub fn residuals<'a>(s: &'a Series, t: &'a Trend) -> impl Iterator<Item = f64> + 'a {
    s.times.iter().zip(&s.observations).map(|(at, o)| o.value - t.regression.at(*at))
}
