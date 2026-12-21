//! Goodness-of-fit sheet, as ProUCL's Statistical Tests → Goodness-of-Fit Tests: the tests of
//! one distribution, or of the three with GOF Statistics, on the detected values.

use openucl_core::format::significant;
use openucl_core::gof::Conclusion;
use openucl_data::Series;

use crate::sheet::Sheet;
use crate::ucl::{Fits, fit_fact, goodness_of_fit, values_fact};
use crate::{Focus, Report, Source, identification, nondetects, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 8] = ["point", "parameter", "n", "nd", "nd_pct", "normal", "gamma", "lognormal"];

/// `focus`: Normal, Gamma or Lognormal, or All for the three (GOF Statistics).
pub fn report(s: &Series, source: &Source, alpha: f64, focus: Focus) -> Result<Report, String> {
    let detects = s.detects();
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let title = match focus {
        Focus::All | Focus::Nonparametric => "GOODNESS-OF-FIT STATISTICS".to_string(),
        _ => format!("GOODNESS OF FIT, {}", focus.label().to_uppercase()),
    };
    let confidence = format!("confidence {}%", significant(100.0 * (1.0 - alpha), 4));
    let mut sheet =
        Sheet::new(&title, vec![("input", source.to_string()), series_header(s), ("options", confidence)]);
    let columns = ["test", "statistic", "critical / p", "conclusion"];
    let section = sheet.section("goodness of fit (detected observations)", &columns);
    let fits = goodness_of_fit(section, &detects, alpha, focus);
    if nondetects(s) > 0 {
        section.note("nondetects are left out: the tests use the detected values only (Exclude NDs).");
    }
    sheet.key.push(values_fact(s));
    let shown = match focus {
        Focus::Normal | Focus::Gamma | Focus::Lognormal => vec![focus],
        Focus::All | Focus::Nonparametric => vec![Focus::Normal, Focus::Gamma, Focus::Lognormal],
    };
    for focus in shown {
        sheet.key.push(fit_fact(focus, Some(&fits), alpha).0);
    }
    let mut cells = identification(s);
    cells.extend([Focus::Normal, Focus::Gamma, Focus::Lognormal].map(|f| conclusion(&fits, f)));
    Ok(Report { sheet, cells, warnings: vec![] })
}

fn conclusion(fits: &Fits, focus: Focus) -> String {
    let text = match fits.of(focus) {
        Some(Conclusion::Pass) => "fits",
        Some(Conclusion::Approximate) => "approximately",
        Some(Conclusion::Fail) => "does not fit",
        None => "not tested",
    };
    text.into()
}
