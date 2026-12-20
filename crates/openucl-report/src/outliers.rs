//! Outlier sheet: Dixon up to 25 detects, Rosner from 25 on.

use openucl_core::outliers::{Dixon, Rosner};
use openucl_data::Series;

use crate::sheet::Sheet;
use crate::{Report, Source, cell, identification, num, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 12] = [
    "point", "parameter", "n", "nd", "nd_pct", "dixon_low_statistic", "dixon_low_outlier",
    "dixon_high_statistic", "dixon_high_outlier", "rosner_outliers_5pct", "rosner_outliers_1pct",
    "rosner_first_outlier",
];

/// The error is the reason why the series has no sheet.
pub fn report(s: &Series, source: &Source, max_outliers: usize) -> Result<Report, String> {
    let detects = s.detects();
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let mut warnings = Vec::new();
    let mut sheet = Sheet::new("OUTLIER TESTS", vec![("input", source.to_string()), series_header(s)]);
    let section = sheet.section("notes", &[]);
    section.note("the tests use the detected values only.");
    section.note(
        "outlier tests are exploratory: confirm flagged values with site knowledge before exclusion (TG \
         section 7.2).",
    );
    section.note("both tests assume normality of the data without the suspected outliers.");

    let mut cells = identification(s);
    if detects.len() <= 25 {
        let dixon = Dixon::compute(&detects).map_err(|e| warnings.push(format!("Dixon: {e}"))).ok();
        if let Some(d) = &dixon {
            let columns = ["tail", "observation", "statistic", "variant", "critical (10/5/1%)", "outlier"];
            let section = sheet.section("dixon extreme value test (n <= 25)", &columns);
            let [c10, c5, c1] = d.critical.map(num);
            let critical = format!("10% {c10} | 5% {c5} | 1% {c1}");
            for (tail, value, statistic) in
                [("low", d.low, d.low_statistic), ("high", d.high, d.high_statistic)]
            {
                let outlier = outlier(statistic, d.critical);
                section.row([tail, &num(value), &num(statistic), d.variant, &critical, outlier]);
                cells.extend([cell(statistic), outlier.to_string()]);
            }
            section.note(
                "exact critical values, by numerical integration of the distribution of the order-statistic ratio.",
            );
        }
    }
    // Dixon's four cells stay empty without the test.
    cells.resize(9, String::new());

    if detects.len() >= 25 {
        match Rosner::compute(&detects, max_outliers) {
            Err(e) => warnings.push(format!("Rosner: {e}")),
            Ok(r) => {
                let columns =
                    ["#", "remaining", "mean", "sd", "potential outlier", "R", "crit 5%", "crit 1%"];
                let name = format!("rosner test (n >= 25, up to {} outliers)", r.steps.len());
                let section = sheet.section(name, &columns);
                for (stage, s) in (1..).zip(&r.steps) {
                    let [mean, sd, value, statistic, c5, c1] =
                        [s.mean, s.sd, s.value, s.statistic, s.critical_5, s.critical_1].map(num);
                    let (stage, remaining) = (stage.to_string(), s.remaining.to_string());
                    section.row([&stage, &remaining, &mean, &sd, &value, &statistic, &c5, &c1]);
                }
                let (at_5, at_1) = (r.outliers_5(), r.outliers_1());
                section.note(format!(
                    "at 5%: {at_5} potential outliers; at 1%: {at_1} potential outliers (critical values: \
                     generalized ESD, Rosner 1983)."
                ));
                section.note(
                    "every stage uses the sample standard deviation; ProUCL 5.2 uses the population one at \
                     the first stage, which makes its first R slightly larger.",
                );
                let first = r.steps.first().filter(|_| at_5 > 0).map(|s| s.value);
                cells.extend([at_5.to_string(), at_1.to_string(), cell(first)]);
            }
        }
    }
    if sheet.sections.len() == 1 {
        return Err(warnings.join("; "));
    }
    Ok(Report { sheet, cells, warnings })
}

/// The strictest level at which the statistic exceeds its critical value.
fn outlier(statistic: f64, [c10, c5, c1]: [f64; 3]) -> &'static str {
    if statistic > c1 {
        "yes (1%)"
    } else if statistic > c5 {
        "yes (5%)"
    } else if statistic > c10 {
        "yes (10%)"
    } else {
        "no"
    }
}
