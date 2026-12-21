//! General statistics sheet, as ProUCL's Stats/Sample Sizes → General Statistics: the
//! detected values, Kaplan-Meier with nondetects, percentiles of all values.

use openucl_core::censored::KaplanMeier;
use openucl_core::sample::{kurtosis, mean, median, percentile, scaled_mad, skewness, standard_deviation};
use openucl_data::Series;

use crate::sheet::{Fact, Sheet, Tone};
use crate::{
    Report, Source, cell, detect_cells, identification, nondetect_percent, nondetects, num, series_header,
};

#[rustfmt::skip]
pub const HEADER: [&str; 12] =
    ["point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd", "km_mean", "km_sd"];

const PERCENTILES: [(f64, &str); 9] = [
    (0.10, "10%"),
    (0.20, "20%"),
    (0.25, "25% (Q1)"),
    (0.50, "50% (median)"),
    (0.75, "75% (Q3)"),
    (0.80, "80%"),
    (0.90, "90%"),
    (0.95, "95%"),
    (0.99, "99%"),
];

/// `log`: the statistics of the natural logarithms, as ProUCL's Log-Transformed.
pub fn report(s: &Series, source: &Source, log: bool) -> Result<Report, String> {
    let mut s = s.clone();
    if log {
        let below = s.observations.iter().filter(|o| o.value <= 0.0).count();
        if below > 0 {
            return Err(format!("{below} values are zero or negative: logarithms need positive values"));
        }
        for o in &mut s.observations {
            o.value = o.value.ln();
        }
    }
    let s = &s;
    let detects = s.detects();
    if detects.is_empty() {
        return Err("no detected values".into());
    }
    let title = if log { "GENERAL STATISTICS, LOG-TRANSFORMED" } else { "GENERAL STATISTICS" };
    let mut sheet = Sheet::new(title, vec![("input", source.to_string()), series_header(s)]);
    let nd = nondetects(s);
    let (n, low, high) = (detects.len(), min(&detects), max(&detects));
    let (m, sd, middle) = (mean(&detects), standard_deviation(&detects), median(detects.clone()));
    let km = (nd > 0).then(|| KaplanMeier::compute(&s.observations).ok()).flatten();

    let missing = if s.missing > 0 { format!("; {} missing", s.missing) } else { String::new() };
    let counts = if nd == 0 {
        format!("all detected{missing}")
    } else {
        format!("{n} detected, {nd} ND ({}%){missing}", nondetect_percent(s))
    };
    sheet.key.push(Fact::new("Values", s.observations.len().to_string(), counts, Tone::Plain));
    sheet.key.push(match &km {
        Some(k) => Fact::new("KM mean", num(k.mean), format!("KM sd {}", num(k.sd)), Tone::Plain),
        None if nd > 0 => Fact::new("KM mean", "-", "not computed", Tone::Plain),
        None => Fact::new("Mean", num(m), format!("sd {}", num(sd)), Tone::Plain),
    });
    let median_label = if nd > 0 { "Median of the detects" } else { "Median" };
    sheet.key.push(Fact::new(
        median_label,
        num(middle),
        format!("range {} to {}", num(low), num(high)),
        Tone::Plain,
    ));

    let columns = ["statistic", "value"];
    if nd > 0 {
        let limits: Vec<f64> = s.observations.iter().filter(|o| o.nondetect).map(|o| o.value).collect();
        let section = sheet.section("Kaplan-Meier (nondetects at their detection limits)", &columns);
        section.row(["detects", &n.to_string()]);
        section.row(["nondetects", &nd.to_string()]);
        section.row(["% nondetects", &format!("{}%", nondetect_percent(s))]);
        section.row(["smallest nondetect", &num(min(&limits))]);
        section.row(["largest nondetect", &num(max(&limits))]);
        if let Some(k) = &km {
            section.row(["KM mean", &num(k.mean)]);
            section.row(["KM variance", &num(k.sd * k.sd)]);
            section.row(["KM sd", &num(k.sd)]);
            section.row(["KM CV", &num(k.sd / k.mean)]);
        }
    }
    let name = match (nd > 0, log) {
        (true, true) => "detected values (logarithms)",
        (true, false) => "detected values",
        (false, true) => "values (logarithms)",
        (false, false) => "values",
    };
    let section = sheet.section(name, &columns);
    section.row(["number", &n.to_string()]);
    section.row(["missing", &s.missing.to_string()]);
    section.row(["minimum", &num(low)]);
    section.row(["maximum", &num(high)]);
    section.row(["mean", &num(m)]);
    if !log && low > 0.0 {
        let logs: Vec<f64> = detects.iter().map(|v| v.ln()).collect();
        section.row(["geometric mean", &num(mean(&logs).exp())]);
    }
    section.row(["median", &num(middle)]);
    section.row(["variance", &num(sd * sd)]);
    section.row(["sd", &num(sd)]);
    section.row(["SEM", &num(sd / (n as f64).sqrt())]);
    section.row(["MAD/0.675", &num(scaled_mad(&detects))]);
    section.row(["skewness", &num((n > 2).then(|| skewness(&detects)))]);
    section.row(["kurtosis", &num((n > 3).then(|| kurtosis(&detects)))]);
    section.row(["CV", &num(sd / m)]);
    section.note("MAD/0.675: the median absolute deviation divided by 0.6745, as ProUCL computes it.");

    let all: Vec<f64> = s.observations.iter().map(|o| o.value).collect();
    let name =
        if nd > 0 { "percentiles (all values, nondetects at their detection limits)" } else { "percentiles" };
    let section = sheet.section(name, &["percentile", "value"]);
    for (p, label) in PERCENTILES {
        section.row([label, &num(percentile(&all, p))]);
    }
    section.note("between ordered values, as ProUCL and Excel's PERCENTILE.");

    let mut cells = identification(s);
    cells.extend(detect_cells(&detects));
    cells.extend([cell(km.map(|k| k.mean)), cell(km.map(|k| k.sd))]);
    Ok(Report { sheet, cells, warnings: vec![] })
}

fn min(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::INFINITY, f64::min)
}

fn max(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}
