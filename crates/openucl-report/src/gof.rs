//! Goodness-of-fit sheet, as ProUCL's Statistical Tests → Goodness-of-Fit Tests: the tests of the
//! normal, gamma and lognormal distributions for every treatment of the nondetects that ProUCL
//! offers, with the line and the correlation of their Q-Q plots.

use openucl_core::format::significant;
use openucl_core::gof::Conclusion;
use openucl_core::qq::{Distribution, QqPlot};
use openucl_data::Series;

use crate::graph::Nondetects;
use crate::sheet::{Section, Sheet};
use crate::ucl::{fit_fact, goodness_of_fit, values_fact};
use crate::{Focus, Report, Source, identification, nondetects, num, series_header};

/// The conclusions on the detects, then for each other treatment, in the order of [`TREATMENTS`];
/// the first [`WITHOUT_NONDETECTS`] are enough for data without any.
#[rustfmt::skip]
pub const HEADER: [&str; 23] = [
    "point", "parameter", "n", "nd", "nd_pct", "normal", "gamma", "lognormal",
    "normal_nros", "gamma_nros", "lognormal_nros", "normal_gros", "gamma_gros", "lognormal_gros",
    "normal_lros", "gamma_lros", "lognormal_lros", "normal_dl2", "gamma_dl2", "lognormal_dl2",
    "normal_dl", "gamma_dl", "lognormal_dl",
];

pub const WITHOUT_NONDETECTS: usize = 8;

/// Where the conclusions of a treatment begin in [`HEADER`].
pub fn first_column(treatment: Nondetects) -> usize {
    5 + 3 * TREATMENTS.iter().position(|t| *t == treatment).unwrap_or(0)
}

pub const TREATMENTS: [Nondetects; 6] = [
    Nondetects::Hidden,
    Nondetects::NormalRos,
    Nondetects::GammaRos,
    Nondetects::LognormalRos,
    Nondetects::HalfLimit,
    Nondetects::AtLimit,
];

pub const DISTRIBUTIONS: [Focus; 3] = [Focus::Normal, Focus::Gamma, Focus::Lognormal];

/// The name of a treatment and what it does.
pub fn label(treatment: Nondetects) -> (&'static str, &'static str) {
    match treatment {
        Nondetects::Hidden => ("Detects only", "recommended"),
        Nondetects::NormalRos => ("Normal ROS", "imputed"),
        Nondetects::GammaRos => ("Gamma ROS", "imputed"),
        Nondetects::LognormalRos => ("Log ROS", "imputed"),
        Nondetects::HalfLimit => ("DL/2", "substituted"),
        Nondetects::AtLimit => ("DL", "substituted"),
    }
}

/// What to know before trusting a treatment; None for the detects.
pub fn caution(treatment: Nondetects) -> Option<&'static str> {
    match treatment {
        Nondetects::Hidden => None,
        t if t.imputed() => Some(
            "Imputed values follow the distribution used to impute them, so these tests are more \
             favourable to it than the data are. Decide on the detects.",
        ),
        _ => Some(
            "Substituted values come from the detection limits, not from measurements. They are here \
             because ProUCL has them: decide on the detects.",
        ),
    }
}

/// The treatments that differ on these data: without nondetects, one.
pub fn treatments(s: &Series) -> &'static [Nondetects] {
    if nondetects(s) > 0 { &TREATMENTS } else { &TREATMENTS[..1] }
}

/// The conclusion of the two tests of a distribution; None when they are not defined.
pub fn conclusion(values: &[f64], alpha: f64, focus: Focus) -> Option<Conclusion> {
    goodness_of_fit(&mut Section::default(), values, alpha, focus).of(focus)
}

/// "fits approximately"
pub fn phrase(conclusion: Option<Conclusion>) -> &'static str {
    match conclusion {
        Some(Conclusion::Pass) => "fits",
        Some(Conclusion::Approximate) => "fits approximately",
        Some(Conclusion::Fail) => "does not fit",
        None => "not defined",
    }
}

fn values(s: &Series, treatment: Nondetects) -> Result<Vec<f64>, String> {
    Ok(treatment.values(&s.observations)?.into_iter().flatten().collect())
}

/// The tests of a distribution, or of the three, on the values of a treatment.
pub fn tests(s: &Series, treatment: Nondetects, focus: Focus, alpha: f64) -> Result<Section, String> {
    let mut section =
        Section { columns: vec!["test", "statistic", "critical / p", "conclusion"], ..Section::default() };
    goodness_of_fit(&mut section, &values(s, treatment)?, alpha, focus);
    Ok(section)
}

/// A treatment and a distribution: how they fit, with the Q-Q plot when it can be drawn.
pub struct Cell {
    pub conclusion: Option<Conclusion>,
    pub plot: Option<QqPlot>,
}

/// The three distributions for one treatment; the reason when it gives no values.
pub fn cells(s: &Series, treatment: Nondetects, alpha: f64) -> Result<[Cell; 3], String> {
    let values = values(s, treatment)?;
    let fits = goodness_of_fit(&mut Section::default(), &values, alpha, Focus::All);
    Ok(DISTRIBUTIONS.map(|focus| {
        let plot = match focus {
            Focus::Gamma => QqPlot::gamma(&values),
            Focus::Lognormal => QqPlot::lognormal(&values),
            _ => QqPlot::normal(&values),
        };
        Cell { conclusion: fits.of(focus), plot: plot.ok() }
    }))
}

/// The line of the censored plot, OpenUCL's and ProUCL's.
fn censored(s: &Series, focus: Focus) -> Option<[QqPlot; 2]> {
    let distribution = match focus {
        Focus::Gamma => Distribution::Gamma,
        Focus::Lognormal => Distribution::Lognormal,
        _ => Distribution::Normal,
    };
    let plot = |as_proucl| QqPlot::censored(&s.observations, distribution, as_proucl).ok();
    Some([plot(false)?, plot(true)?])
}

/// What the censored plot says, with ProUCL's numbers where they differ.
pub fn censored_note(s: &Series, focus: Focus) -> Option<String> {
    let [own, proucl] = censored(s, focus).filter(|_| nondetects(s) > 0)?;
    let line = |p: &QqPlot| {
        format!("slope {}, intercept {}, R {}", num(p.slope), num(p.intercept), significant(p.r, 4))
    };
    let begin = "The plot counts the nondetects in the quantiles; the tests are still those of the detects.";
    if own == proucl {
        return Some(format!("{begin} As in ProUCL 5.2: {}.", line(&own)));
    }
    Some(format!(
        "{begin} ProUCL 5.2 ranks each nondetect at its detection limit, as if measured there: {}. OpenUCL uses \
         the positions for several detection limits (Helsel-Cohn): {}.",
        line(&proucl),
        line(&own)
    ))
}

pub fn report(s: &Series, source: &Source, alpha: f64) -> Result<Report, String> {
    let detects = s.detects();
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let confidence = format!("confidence {}%", significant(100.0 * (1.0 - alpha), 4));
    let header = vec![("input", source.to_string()), series_header(s), ("options", confidence)];
    let mut sheet = Sheet::new("GOODNESS-OF-FIT STATISTICS", header);
    sheet.key.push(values_fact(s));
    let fits = goodness_of_fit(&mut Section::default(), &detects, alpha, Focus::All);
    for focus in DISTRIBUTIONS {
        sheet.key.push(fit_fact(focus, Some(&fits), alpha).0);
    }
    let all: Vec<_> = treatments(s).iter().map(|&t| (t, cells(s, t, alpha))).collect();
    let mut summary = identification(s);
    if all.len() > 1 {
        let columns = ["nondetects", "normal", "gamma", "lognormal"];
        let section = sheet.section("goodness of fit by treatment of the nondetects", &columns);
        for (treatment, cells) in &all {
            let (name, what) = label(*treatment);
            let name = format!("{name} ({what})");
            let texts = match cells {
                Ok(cells) => cells.each_ref().map(|c| phrase(c.conclusion)),
                Err(_) => ["not defined"; 3],
            };
            section.row_if_suggested(*treatment == Nondetects::Hidden, [&name, texts[0], texts[1], texts[2]]);
        }
        section.note(
            "the detects are the ones to decide on (ProUCL User Guide, Exclude NDs). Imputed values follow the \
             distribution used to impute them; substituted ones come from the limits, not from measurements.",
        );
    }
    for (treatment, cells) in &all {
        let texts = match cells {
            Ok(cells) => cells.each_ref().map(|c| match c.conclusion {
                Some(Conclusion::Approximate) => "approximately",
                other => phrase(other),
            }),
            Err(_) => ["not defined"; 3],
        };
        summary.extend(texts.map(String::from));
        let name = match treatment {
            Nondetects::Hidden => "detected observations",
            t => label(*t).0,
        };
        let mut section = tests(s, *treatment, Focus::All, alpha).unwrap_or_else(|problem| Section {
            notes: vec![format!("not computed: {problem}")],
            ..Section::default()
        });
        section.name = format!("goodness of fit ({name})");
        if *treatment != Nondetects::Hidden {
            // The conclusions; how to read the rows is written once, under the detects.
            section.notes.truncate(1);
        }
        sheet.sections.push(section);
    }
    // Without nondetects every treatment leaves the values as they are.
    while summary.len() < HEADER.len() {
        summary.extend_from_within(5..8);
    }

    let section = sheet.section("Q-Q plots", &["nondetects", "distribution", "slope", "intercept", "R"]);
    let mut row = |name: &str, focus: Focus, plot: &QqPlot| {
        let [slope, intercept, r] = [plot.slope, plot.intercept, plot.r].map(num);
        section.row([name, focus.label(), &slope, &intercept, &r]);
    };
    for (treatment, cells) in &all {
        for (focus, cell) in DISTRIBUTIONS.into_iter().zip(cells.iter().flatten()) {
            if let Some(plot) = &cell.plot {
                row(label(*treatment).0, focus, plot);
            }
        }
    }
    if all.len() > 1 {
        for focus in DISTRIBUTIONS {
            if let Some([own, proucl]) = censored(s, focus) {
                row("Censored plot", focus, &own);
                if own != proucl {
                    row("Censored plot, as ProUCL 5.2", focus, &proucl);
                }
            }
        }
        section.note(
            "censored plot: the detects at quantiles that count the nondetects. ProUCL ranks each nondetect at its \
             detection limit, as if measured there; OpenUCL uses the positions for several limits (Helsel-Cohn).",
        );
    }
    section.note("least squares lines; the lognormal ones are on the natural logarithms.");
    Ok(Report { sheet, cells: summary, warnings: vec![] })
}
