//! The modules of the menus: the variables of a table, the
//! dialog that chooses them, and the computation, which runs beside the window so that the
//! window stays usable.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::*;
use openucl_core::Observation;
use openucl_core::btv::BtvOptions;
use openucl_core::ucl::Bootstrap;
use openucl_data::{Clock, Imputed, Model, Reading, Selection, Series, Table};
use openucl_report::graph::{Kind, MOST_PANELS, Nondetects};
use openucl_report::hypothesis::{self, Sample, TestOptions};
use openucl_report::parallel::in_parallel;
use openucl_report::sheet::Tone;
use openucl_report::ucl::{self, UclOptions};
use openucl_report::{Focus, Pick, Report, Source, btv, gof, outliers, stats, trend};

use crate::document::{Item, Plots, Results};
use crate::question;
use crate::results::View;
use crate::trend::First;

/// What to compute, with its options.
#[derive(Debug, Clone, Copy)]
pub enum Analysis {
    Ucl(UclOptions),
    Btv(BtvOptions),
    /// General statistics; `log` for ProUCL's Log-Transformed.
    Stats {
        log: bool,
    },
    /// Goodness of fit at the significance level `alpha`; the document has every treatment of the
    /// nondetects and opens on this one, `censored` for ProUCL's Using Censored Plot.
    Gof {
        alpha: f64,
        nondetects: Nondetects,
        censored: bool,
    },
    /// Outlier tests; `half_dl` for ProUCL's DL/2 Estimates.
    Outliers {
        max: usize,
        half_dl: bool,
    },
    /// One-sample test against the action level `cs`, which the user must give.
    OneSample {
        test: Pick,
        options: TestOptions,
        cs: Option<f64>,
    },
    TwoSample {
        test: Pick,
        options: TestOptions,
    },
    /// One-way ANOVA across the groups of each variable.
    Anova {
        test: Pick,
    },
    /// One document for every entry; it opens on the view of `first`.
    Trend {
        first: First,
        alpha: f64,
    },
    /// Imputed nondetects: new columns of the data, not a result.
    Ros(Model),
    /// Graphs: a document of their own.
    Graph(Kind),
}

/// What one result is computed from.
pub enum Work {
    One(Series),
    /// The groups of one variable, for ANOVA and the graphs.
    Groups(Vec<Series>),
    Pair(Sample, Sample),
}

impl Work {
    fn values(&self) -> usize {
        match self {
            Work::One(s) => s.observations.len(),
            Work::Groups(groups) => groups.iter().map(|s| s.observations.len()).sum(),
            Work::Pair(a, b) => a.observations.len() + b.observations.len(),
        }
    }

    /// Turns the nondetects into detects, and says how many they were.
    fn count_as_detected(&mut self) -> usize {
        let samples: Vec<&mut Vec<Observation>> = match self {
            Work::One(s) => vec![&mut s.observations],
            Work::Groups(groups) => groups.iter_mut().map(|s| &mut s.observations).collect(),
            Work::Pair(a, b) => vec![&mut a.observations, &mut b.observations],
        };
        let marked = samples.into_iter().flatten().filter(|o| o.nondetect);
        marked.map(|o| o.nondetect = false).count()
    }
}

/// The two samples of a two-sample test.
#[derive(Debug, Clone, PartialEq)]
pub enum Samples {
    Variables(String, String),
    Groups { variable: String, column: String, first: String, second: String },
}

fn test_name(test: Pick) -> &'static str {
    match test {
        Pick::T => "t-test",
        Pick::Proportion => "proportion",
        Pick::Sign => "sign test",
        Pick::SignedRank => "Wilcoxon signed rank",
        Pick::Wmw => "Wilcoxon-Mann-Whitney",
        Pick::Gehan => "Gehan",
        Pick::TaroneWare => "Tarone-Ware",
        Pick::Anova => "classical",
        Pick::KruskalWallis => "Kruskal-Wallis",
        Pick::All => "all tests",
    }
}

/// The confidence levels of ProUCL's two-sample dialogs.
const TWO_SAMPLE_LEVELS: [(&str, &str); 6] = [
    ("0.9", "90%"),
    ("0.95", "95%"),
    ("0.975", "97.5%"),
    ("0.99", "99%"),
    ("0.995", "99.5%"),
    ("0.999", "99.9%"),
];

/// The choice of `choices` equal to `value`, or the second one (ProUCL's default 95%).
fn level_of(choices: &[(&str, &str)], value: f64) -> String {
    let found = choices.iter().find(|(v, _)| v.parse::<f64>().is_ok_and(|v| (v - value).abs() < 1e-9));
    found.unwrap_or(&choices[1]).0.into()
}

/// 1 - confidence, rounded so that 0.95 gives 0.05.
fn alpha_of(confidence: f64) -> f64 {
    ((1.0 - confidence) * 1000.0).round() / 1000.0
}

/// An option of step 3; with `choices` (value, label) it is a row of radio buttons.
pub struct Field {
    pub label: &'static str,
    value: String,
    pub hint: &'static str,
    choices: &'static [(&'static str, &'static str)],
}

fn field_of(label: &'static str, value: String, hint: &'static str) -> Field {
    Field { label, value, hint, choices: &[] }
}

/// The fields that every hypothesis test has.
fn test_fields(options: TestOptions) -> Vec<Field> {
    let difference = if options.difference > 0.0 { options.difference.to_string() } else { String::new() };
    let confidence = (1.0 - options.alpha).to_string();
    vec![
        field_of("Hypothesis", question::form_of(options).into(), ""),
        field_of("Confidence level", confidence, "ProUCL uses 0.95"),
        field_of("Substantial difference S", difference, "In the units of the data"),
    ]
}

/// The options in the fields of [`test_fields`], and what is wrong with each.
fn read_test(
    test: Pick,
    two: bool,
    options: TestOptions,
    texts: &[String],
) -> (TestOptions, Vec<Option<&'static str>>) {
    let form = texts[question::FORM].as_str();
    // The levels of two samples are a choice, up to 99.9%.
    let confidence = number(&texts[question::CONFIDENCE]).filter(|c| two || (0.505..=0.995).contains(c));
    let excess = form == "excess" && question::has_difference(test, two);
    let difference =
        if excess { number(&texts[question::DIFFERENCE]).filter(|s| *s > 0.0) } else { Some(0.0) };
    let wrong = vec![
        None,
        confidence.is_none().then_some("Write a number from 0.505 to 0.995, such as 0.95."),
        difference.is_none().then_some("Write a number above 0, such as 5."),
    ];
    let read = TestOptions {
        alpha: confidence.map_or(options.alpha, alpha_of),
        alternative: question::alternative(form),
        difference: difference.unwrap_or(0.0),
        ..options
    };
    (read, wrong)
}

fn test_info(test: Pick, two: bool, options: TestOptions) -> Vec<(&'static str, String)> {
    let confidence = openucl_core::format::significant(100.0 * (1.0 - options.alpha), 4);
    let form = question::form_of(options);
    let mut info = vec![
        ("null hypothesis", question::null_hypothesis(test, two, form)),
        ("confidence", format!("{confidence}%")),
    ];
    if options.difference > 0.0 {
        info.push(("substantial difference S", options.difference.to_string()));
    }
    info
}

/// The confidence levels of ProUCL's GOF dialogs, for which the gamma tables exist.
const GOF_LEVELS: [(&str, &str); 3] = [("0.90", "90%"), ("0.95", "95%"), ("0.99", "99%")];

impl Analysis {
    /// "UCLs and EPCs · gamma"
    pub fn title(self, focus: Focus) -> String {
        let distribution = focus.label().to_lowercase();
        match self {
            Analysis::Ucl(_) | Analysis::Btv(_) => {
                let module = if matches!(self, Analysis::Ucl(_)) {
                    "UCLs and EPCs"
                } else {
                    "Background values (BTVs)"
                };
                match focus {
                    Focus::All => format!("{module} · all methods"),
                    _ => format!("{module} · {distribution}"),
                }
            }
            Analysis::Stats { log: false } => "General statistics · raw values".into(),
            Analysis::Stats { log: true } => "General statistics · log-transformed".into(),
            Analysis::Gof { .. } if focus == Focus::All => "Goodness of fit · GOF statistics".into(),
            Analysis::Gof { censored: true, .. } => {
                format!("Goodness of fit · {distribution} · censored plot")
            }
            Analysis::Gof { nondetects: Nondetects::Hidden, .. } => {
                format!("Goodness of fit · {distribution}")
            }
            Analysis::Gof { nondetects, .. } => {
                format!("Goodness of fit · {distribution} · {}", gof::label(nondetects).0)
            }
            Analysis::Outliers { half_dl: false, .. } => "Outlier tests".into(),
            Analysis::Outliers { half_dl: true, .. } => "Outlier tests · NDs at DL/2".into(),
            Analysis::OneSample { test, .. } => format!("One sample · {}", test_name(test)),
            Analysis::TwoSample { test, .. } => format!("Two samples · {}", test_name(test)),
            Analysis::Anova { test } => format!("One-way ANOVA · {}", test_name(test)),
            Analysis::Trend { first, .. } => format!("Trend · {}", first.label()),
            Analysis::Graph(kind) => {
                format!("Graphs · {}", kind.label().to_lowercase().replace("q-q", "Q-Q"))
            }
            Analysis::Ros(model) => {
                format!("Imputed nondetects · {} ROS", format!("{model:?}").to_lowercase())
            }
        }
    }

    pub fn is_two_sample(self) -> bool {
        matches!(self, Analysis::TwoSample { .. })
    }

    fn is_anova(self) -> bool {
        matches!(self, Analysis::Anova { .. })
    }

    fn is_graph(self) -> bool {
        matches!(self, Analysis::Graph(_))
    }

    fn is_trend(self) -> bool {
        matches!(self, Analysis::Trend { .. })
    }

    fn short(self) -> &'static str {
        match self {
            Analysis::Ucl(_) => "UCL",
            Analysis::Btv(_) => "BTV",
            Analysis::Stats { log: false } => "Stats",
            Analysis::Stats { log: true } => "Stats · Log",
            Analysis::Gof { .. } => "GOF",
            Analysis::Outliers { half_dl: false, .. } => "Outliers",
            Analysis::Outliers { half_dl: true, .. } => "Outliers · DL/2",
            Analysis::OneSample { test, .. } => match test {
                Pick::T => "Test1 · t",
                Pick::Proportion => "Test1 · Prop",
                Pick::Sign => "Test1 · Sign",
                _ => "Test1 · WSR",
            },
            Analysis::TwoSample { test, .. } => match test {
                Pick::T => "Test2 · t",
                Pick::Wmw => "Test2 · WMW",
                Pick::Gehan => "Test2 · Gehan",
                _ => "Test2 · T-W",
            },
            Analysis::Anova { test: Pick::KruskalWallis } => "ANOVA · K-W",
            Analysis::Anova { .. } => "ANOVA",
            Analysis::Trend { .. } => "Trend",
            Analysis::Ros(_) => "ROS",
            Analysis::Graph(kind) => kind.label(),
        }
    }

    /// The option fields of step 3.
    fn fields(self) -> Vec<Field> {
        let confidence = "0.5 to 0.999; ProUCL uses 0.95";
        match self {
            Analysis::Ucl(o) => vec![
                field_of("Confidence level", o.cc.to_string(), confidence),
                field_of("Bootstrap runs", o.bootstrap.runs.to_string(), "100 or more; ProUCL uses 2000"),
                field_of("Random seed", o.bootstrap.seed.to_string(), "Same seed, same results"),
            ],
            Analysis::Btv(o) => vec![
                field_of("Confidence level", o.cc.to_string(), confidence),
                field_of("Coverage", o.coverage.to_string(), "Below the UTL; ProUCL uses 0.95"),
                field_of(
                    "Future observations (K)",
                    o.future_k.to_string(),
                    "New values per UPL; ProUCL uses 1",
                ),
            ],
            Analysis::Stats { .. } => vec![],
            Analysis::Gof { alpha, .. } => vec![Field {
                label: "Confidence level",
                value: format!("{:.2}", 1.0 - alpha),
                hint: "ProUCL uses 95%",
                choices: &GOF_LEVELS,
            }],
            Analysis::Outliers { max, .. } => {
                vec![field_of("Rosner: suspected outliers", max.to_string(), "1 to 10; ProUCL uses 1")]
            }
            // In the order of the constants of `question`.
            Analysis::OneSample { options, cs, .. } => {
                let cs = cs.map(|v| v.to_string()).unwrap_or_default();
                let mut fields = test_fields(options);
                fields.push(field_of("Action level", cs, "The value to compare with"));
                fields.push(field_of(
                    "Proportion P0",
                    options.p0.unwrap_or(0.5).to_string(),
                    "ProUCL starts from 0.5",
                ));
                fields
            }
            Analysis::TwoSample { options, .. } => {
                let mut fields = test_fields(options);
                fields[question::CONFIDENCE] = Field {
                    label: "Confidence level",
                    value: level_of(&TWO_SAMPLE_LEVELS, 1.0 - options.alpha),
                    hint: "ProUCL uses 95%",
                    choices: &TWO_SAMPLE_LEVELS,
                };
                fields
            }
            Analysis::Anova { .. } => vec![],
            Analysis::Trend { alpha, .. } => {
                vec![field_of(
                    "Confidence level",
                    (1.0 - alpha).to_string(),
                    "0.505 to 0.995; ProUCL uses 0.95",
                )]
            }
            Analysis::Ros(_) | Analysis::Graph(_) => vec![],
        }
    }

    /// What step 3 says besides its fields.
    fn note(self) -> Option<&'static str> {
        match self {
            Analysis::Ucl(_) | Analysis::Btv(_) => None,
            Analysis::Stats { log: false } => Some("No options."),
            Analysis::Stats { log: true } => Some(
                "No options. Logarithms need positive values: a variable with zeros or negatives gets the reason instead.",
            ),
            Analysis::Gof { .. } => Some(
                "One document with the tests and the Q-Q plot of the three distributions and, with nondetects, \
                 of every way to treat them.",
            ),
            Analysis::Outliers { .. } => Some(
                "Rosner's test from 25 values; below 25, Dixon's test checks the smallest and the largest \
                 value. Outliers can hide one another: if you fear more than one, ask for more suspects.",
            ),
            Analysis::OneSample { .. } | Analysis::TwoSample { .. } => None,
            Analysis::Anova { .. } => {
                Some("No options: the sheet gives the p-values, with the conclusion at alpha 0.05.")
            }
            Analysis::Trend { .. } => {
                Some("Lines, bands and scale are beside the graph and change it at once.")
            }
            Analysis::Graph(_) => None,
            Analysis::Ros(Model::Normal) => Some(
                "Not for strongly skewed data or data with outliers (ProUCL User Guide 2.2). Normal ROS can \
                 give negative values: UCLs and BTVs do not use it.",
            ),
            Analysis::Ros(_) => {
                Some("Not for strongly skewed data or data with outliers (ProUCL User Guide 2.2).")
            }
        }
    }

    /// The options read from the fields, or what is wrong with each field.
    fn read(self, texts: &[String]) -> Result<Analysis, Vec<Option<&'static str>>> {
        let confidence =
            number(&texts.first().cloned().unwrap_or_default()).filter(|c| (0.5..1.0).contains(c));
        let wrong_confidence = "Write a number from 0.5 to 0.999, such as 0.95.";
        match self {
            Analysis::Ucl(_) => {
                let runs = whole(&texts[1]).filter(|r| *r >= 100).and_then(|r| usize::try_from(r).ok());
                let seed = whole(&texts[2]);
                match (confidence, runs, seed) {
                    (Some(cc), Some(runs), Some(seed)) => {
                        Ok(Analysis::Ucl(UclOptions { cc, bootstrap: Bootstrap { runs, seed } }))
                    }
                    _ => Err(vec![
                        confidence.is_none().then_some(wrong_confidence),
                        runs.is_none().then_some("Write a whole number from 100 up, such as 2000."),
                        seed.is_none().then_some("Write a whole number, such as 381."),
                    ]),
                }
            }
            Analysis::Btv(_) => {
                let coverage = number(&texts[1]).filter(|c| *c > 0.0 && *c < 1.0);
                let k = whole(&texts[2]).filter(|k| *k >= 1).and_then(|k| usize::try_from(k).ok());
                match (confidence, coverage, k) {
                    (Some(cc), Some(coverage), Some(future_k)) => {
                        Ok(Analysis::Btv(BtvOptions { cc, coverage, future_k }))
                    }
                    _ => Err(vec![
                        confidence.is_none().then_some(wrong_confidence),
                        coverage.is_none().then_some("Write a number between 0 and 1, such as 0.95."),
                        k.is_none().then_some("Write a whole number from 1 up, such as 1."),
                    ]),
                }
            }
            Analysis::Stats { .. } => Ok(self),
            Analysis::Gof { nondetects, censored, .. } => match confidence {
                // Rounded, so that 0.95 gives alpha 0.05 and not 0.050000000000000044.
                Some(cc) => {
                    let alpha = ((1.0 - cc) * 100.0).round() / 100.0;
                    Ok(Analysis::Gof { alpha, nondetects, censored })
                }
                None => Err(vec![Some("Choose 90%, 95% or 99%.")]),
            },
            Analysis::Outliers { half_dl, .. } => {
                match whole(&texts[0]).filter(|m| (1..=10).contains(m)).and_then(|m| usize::try_from(m).ok())
                {
                    Some(max) => Ok(Analysis::Outliers { max, half_dl }),
                    None => Err(vec![Some("Write a whole number from 1 to 10, such as 1.")]),
                }
            }
            Analysis::OneSample { test, options, .. } => {
                let (options, mut wrong) = read_test(test, false, options, texts);
                let cs = number(&texts[question::ACTION_LEVEL]);
                let p0 = number(&texts[question::P0]).filter(|p| *p > 0.0 && *p < 1.0);
                wrong.push(cs.is_none().then_some("Write the action level, such as 10."));
                wrong.push(
                    (test == Pick::Proportion && p0.is_none())
                        .then_some("Write a number between 0 and 1, such as 0.1."),
                );
                match wrong.iter().all(Option::is_none) {
                    true => Ok(Analysis::OneSample { test, options: TestOptions { p0, ..options }, cs }),
                    false => Err(wrong),
                }
            }
            Analysis::TwoSample { test, options } => {
                let (options, wrong) = read_test(test, true, options, texts);
                match wrong.iter().all(Option::is_none) {
                    true => Ok(Analysis::TwoSample { test, options }),
                    false => Err(wrong),
                }
            }
            Analysis::Anova { .. } | Analysis::Ros(_) | Analysis::Graph(_) => Ok(self),
            Analysis::Trend { first, .. } => {
                match number(&texts[0]).filter(|c| (0.505..=0.995).contains(c)) {
                    Some(cc) => Ok(Analysis::Trend { first, alpha: alpha_of(cc) }),
                    None => Err(vec![Some("Write a number from 0.505 to 0.995, such as 0.95.")]),
                }
            }
        }
    }

    /// The options as the result document records them.
    fn info(self) -> Vec<(&'static str, String)> {
        let percent = |v: f64| format!("{}%", openucl_core::format::significant(100.0 * v, 4));
        match self {
            Analysis::Ucl(o) => vec![
                ("confidence", percent(o.cc)),
                ("bootstrap", format!("{} runs, seed {}", o.bootstrap.runs, o.bootstrap.seed)),
            ],
            Analysis::Btv(o) => vec![
                ("confidence", percent(o.cc)),
                ("coverage", percent(o.coverage)),
                ("future observations", o.future_k.to_string()),
            ],
            Analysis::Stats { log } => vec![("values", if log { "logarithms" } else { "raw" }.to_string())],
            Analysis::Gof { alpha, .. } => vec![("confidence", percent(1.0 - alpha))],
            Analysis::Outliers { max, half_dl } => {
                let mut info = vec![("Rosner", format!("up to {max} suspected outliers"))];
                if half_dl {
                    info.push(("nondetects in the tests", "at DL/2".to_string()));
                }
                info
            }
            Analysis::OneSample { test, options, cs } => {
                let mut info = test_info(test, false, options);
                info.push(("action level", cs.map(|v| v.to_string()).unwrap_or_default()));
                if let (Pick::Proportion, Some(p0)) = (test, options.p0) {
                    info.push(("proportion P0", p0.to_string()));
                }
                info
            }
            Analysis::TwoSample { test, options } => test_info(test, true, options),
            Analysis::Anova { .. } | Analysis::Ros(_) | Analysis::Graph(_) => vec![],
            Analysis::Trend { alpha, .. } => vec![("confidence", percent(1.0 - alpha))],
        }
    }

    fn header(self) -> &'static [&'static str] {
        match self {
            Analysis::Ucl(_) => &ucl::HEADER,
            Analysis::Btv(_) => &btv::HEADER,
            Analysis::Stats { .. } => &stats::HEADER,
            Analysis::Gof { .. } => &gof::HEADER,
            Analysis::Outliers { .. } => &outliers::HEADER,
            Analysis::OneSample { .. } => &hypothesis::ONE_SAMPLE_HEADER,
            Analysis::TwoSample { .. } => &hypothesis::TWO_SAMPLE_HEADER,
            Analysis::Anova { .. } => &hypothesis::ANOVA_HEADER,
            Analysis::Trend { .. } => &trend::HEADER,
            Analysis::Ros(_) | Analysis::Graph(_) => &[],
        }
    }

    fn report(self, work: &Work, source: &Source, focus: Focus) -> Result<Report, String> {
        match (self, work) {
            (Analysis::Ucl(o), Work::One(s)) => ucl::report(s, source, o, focus).map(count_suggestions),
            (Analysis::Btv(o), Work::One(s)) => btv::report(s, source, o, focus),
            (Analysis::Stats { log }, Work::One(s)) => stats::report(s, source, log),
            (Analysis::Gof { alpha, .. }, Work::One(s)) => gof::report(s, source, alpha),
            (Analysis::Outliers { max, half_dl }, Work::One(s)) => outliers::report(s, source, max, half_dl),
            (Analysis::OneSample { test, options, cs: Some(cs) }, Work::One(s)) => {
                // Kept in the options of the other tests, to be offered again.
                let p0 = options.p0.filter(|_| test == Pick::Proportion);
                hypothesis::one_sample(s, source, cs, TestOptions { p0, ..options }, test)
            }
            (Analysis::TwoSample { test, options }, Work::Pair(first, second)) => {
                let headers = vec![("input", source.to_string())];
                hypothesis::two_sample(first, second, headers, TestOptions { p0: None, ..options }, test)
            }
            (Analysis::Anova { test }, Work::Groups(groups)) => {
                hypothesis::anova(&groups.iter().collect::<Vec<_>>(), source, 0.05, test)
            }
            (Analysis::Trend { alpha, .. }, Work::One(s)) => trend::report(s, source, alpha, true),
            _ => Err("internal error: these data do not fit this module, please report it".into()),
        }
    }
}

/// The summary has room for one suggested UCL: it says when there are two, or none.
fn count_suggestions(mut report: Report) -> Report {
    let count = report.sheet.sections.iter().find(|s| s.name == "recommendation").map_or(1, |s| s.rows.len());
    let method = ucl::HEADER.iter().position(|h| *h == "recommended_method").expect("a column of the header");
    if report.cells[method].is_empty() {
        report.cells[method] = NO_SUGGESTION.into();
        report.warnings.push("no suggested UCL: the sheet says why".into());
    } else if count > 1 {
        report.cells[method] += &format!(" · {count} suggestions");
    }
    report
}

pub const NO_SUGGESTION: &str = "none, see sheet";

/// The user asked to count the nondetects as detected: the sheet and the saved files say so.
fn warn_ignored(report: &mut Report, ignored: usize, values: usize) {
    if ignored == 0 {
        return;
    }
    let (are, were) =
        if ignored == 1 { ("is marked as a nondetect", "was") } else { ("are marked as nondetects", "were") };
    let mut warning = format!(
        "{ignored} of the {values} values {are} in the data, and {were} used here as detected. To use the \
         marks, choose \"{USE_THEM}\" in the dialog."
    );
    if let Some(other) = &report.sheet.warning {
        warning += &format!(" {other}");
    }
    report.sheet.warning = Some(warning);
    if let Some(fact) = report.sheet.key.iter_mut().find(|fact| fact.label == "Values") {
        let marked = format!("{ignored} marked ND, used as detected");
        fact.detail = match fact.detail.strip_prefix("all detected") {
            Some(rest) => marked + rest,
            None => format!("{}; {marked}", fact.detail),
        };
        fact.tone = Tone::Failed;
    }
}

const USE_THEM: &str = "Use them, as marked in the data";

pub struct Variable {
    pub name: String,
    /// Cells with a number, or a "<0.5".
    pub values: usize,
    /// Written "<0.5".
    pub below: usize,
    /// ProUCL's status column of the variable and the other nondetects it marks.
    pub flagged: Option<(String, usize)>,
    /// Cells with something that is not a value.
    pub left_out: usize,
    /// Packed files: the series of the parameter, one per point.
    pub series: Option<usize>,
}

impl Variable {
    fn has_nondetects(&self) -> bool {
        self.below > 0 || self.flagged.is_some()
    }

    /// How many values are marked as nondetects.
    fn marked(&self) -> usize {
        self.below + self.flagged.as_ref().map_or(0, |(_, count)| *count)
    }

    /// The nondetects and what marks them, in words; None without any.
    fn nondetects(&self) -> Option<String> {
        match (self.below, &self.flagged) {
            (0, None) => None,
            (0, Some((column, count))) => Some(format!("{count}, from column {column}")),
            (below, None) => Some(format!("{below}, written with <")),
            (below, Some((column, count))) => {
                Some(format!("{} ({below} with <, {count} from {column})", below + count))
            }
        }
    }
}

/// The numeric columns, without the "D_" columns that flag another column.
pub fn variables(table: &Table) -> Vec<Variable> {
    let flags = table.flag_columns();
    let columns = table.numeric_columns(&[]).into_iter().filter(|c| !flags.contains(c));
    columns
        .map(|name| {
            let column = table.column_index(&name).expect("listed by the table");
            let status = table.status_column(&name).map(String::from);
            let index = status.as_ref().map(|s| table.column_index(s).expect("listed by the table"));
            let (mut values, mut below, mut flagged, mut left_out) = (0, 0, 0, 0);
            for row in 0..table.rows.len() {
                match table.reading(row, column) {
                    Reading::Blank => {}
                    Reading::Text | Reading::Ambiguous | Reading::MissingCode => left_out += 1,
                    Reading::Below(_) => (values, below) = (values + 1, below + 1),
                    Reading::Value(_) => {
                        values += 1;
                        flagged += usize::from(table.is_nondetect(row, column, index));
                    }
                }
            }
            Variable { name, values, below, flagged: status.map(|s| (s, flagged)), left_out, series: None }
        })
        .collect()
}

/// The rows of a packed file that give no series, in words.
fn unread_rows(table: &Table) -> Option<String> {
    let all = table.packed_rows();
    let rows: Vec<String> =
        all.iter().filter(|(_, s)| s.is_err()).map(|(row, _)| (row + 1).to_string()).collect();
    let more = rows.len().saturating_sub(10);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    let listed = rows.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
    let n = rows.len();
    (n > 0).then(|| format!("{n} of {}, not readable: row{} {listed}{more}", all.len(), plural(n)))
}

/// The parameters of a packed file, which take the place of the variables, and its points,
/// which take the place of the groups.
fn parameters(table: &Table) -> (Vec<Variable>, GroupColumn) {
    let mut variables: Vec<Variable> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut points: Vec<String> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    for s in table.packed_rows().into_iter().filter_map(|(_, s)| s.ok()) {
        let i = *at.entry(s.parameter.clone()).or_insert_with(|| {
            let name = s.parameter.clone();
            variables.push(Variable {
                name,
                values: 0,
                below: 0,
                flagged: None,
                left_out: 0,
                series: Some(0),
            });
            variables.len() - 1
        });
        let variable = &mut variables[i];
        variable.values += s.observations.len();
        variable.below += s.observations.iter().filter(|o| o.nondetect).count();
        variable.left_out += s.left_out;
        *variable.series.get_or_insert(0) += 1;
        if known.insert(s.point.clone()) {
            points.push(s.point);
        }
    }
    let shown = points.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    let more = points.len().saturating_sub(3);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    let description = format!("One result per point: {shown}{more}");
    let name = table.columns.first().map_or("point", |c| c.trim()).to_string();
    (variables, GroupColumn { name, groups: points.len(), values: points, description, numeric: false })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    Nondetect,
    LeftOut,
    /// A whole series in a cell of a packed file; its nondetects have their colour.
    Series,
}

/// How the data are read, for the grid; computed once, when the data change.
#[derive(Default)]
pub struct DataCheck {
    /// What needs attention, in words; empty when the data are clean.
    pub notes: Vec<String>,
    pub left_out: usize,
    pub nondetects: bool,
    /// For every column: whether it is a variable, and its status column.
    columns: Vec<Option<Option<usize>>>,
    /// Read as a packed file: what it holds, in words, and the mark of each row, with its column.
    pub packed: Option<String>,
    rows: HashMap<usize, (usize, Mark, String)>,
    /// Some rows could be series: the reading can be chosen.
    pub may_be_packed: bool,
}

impl DataCheck {
    pub fn new(table: &Table, packed: bool) -> Self {
        let mut check = if packed { Self::of_packed(table) } else { Self::of_columns(table) };
        check.may_be_packed = packed || table.may_be_packed();
        check
    }

    fn of_packed(table: &Table) -> Self {
        let mut check = Self::default();
        let mut names: HashMap<(String, String), usize> = HashMap::new();
        let (mut points, mut parameters) = (HashSet::new(), HashSet::new());
        let mut series = 0;
        for (row, read) in table.packed_rows() {
            let number = row + 1;
            let s = match read {
                Ok(s) => s,
                Err(e) => {
                    // The cell to correct: a missing name, otherwise the values.
                    let blank = |c: &usize| *c < table.columns.len() && table.text(row, *c).is_empty();
                    let column = [0, 1].into_iter().find(blank).unwrap_or(2);
                    check.notes.push(format!("Row {number} left out: {e}. Correct it here to compute it."));
                    check.rows.insert(row, (column, Mark::LeftOut, format!("Left out: {e}")));
                    check.left_out += 1;
                    continue;
                }
            };
            series += 1;
            let nondetects = s.observations.iter().filter(|o| o.nondetect).count();
            check.nondetects |= nondetects > 0;
            let mut text = format!("{} values, {nondetects} nondetects", s.observations.len());
            if s.left_out > 0 {
                let n = s.left_out;
                let why = "not a number, a comma that may mark decimals or thousands, or 1E31 and over";
                let out = format!("{n} value{} left out: {why}", plural(n));
                check.notes.push(format!("Row {number}, {} at {}: {out}.", s.parameter, s.point));
                text += &format!(", {out}");
            }
            if let Some(note) = s.zero_limits() {
                check.notes.push(format!("Row {number}, {} at {}: {note}.", s.parameter, s.point));
            }
            check.rows.insert(row, (2, Mark::Series, text));
            points.insert(s.point.clone());
            parameters.insert(s.parameter.clone());
            let first = *names.entry((s.point, s.parameter)).or_insert(number);
            if first != number {
                check.notes.push(format!(
                    "Rows {first} and {number} have the same point and parameter: each gives its own result."
                ));
            }
        }
        let of = |n: usize, what: &str| format!("{n} {what}{}", plural(n));
        let (points, parameters) = (of(points.len(), "point"), of(parameters.len(), "parameter"));
        check.packed = Some(format!("{series} series: {points}, {parameters}"));
        check
    }

    fn of_columns(table: &Table) -> Self {
        let mut check = Self { columns: vec![None; table.columns.len()], ..Self::default() };
        for variable in variables(table) {
            check.left_out += variable.left_out;
            check.nondetects |= variable.has_nondetects();
            let flag = variable.flagged.map(|(column, _)| column);
            let index = |name: &str| table.column_index(name).expect("listed by the table");
            check.columns[index(&variable.name)] = Some(flag.as_deref().map(index));
            let selection = Selection {
                value_columns: vec![variable.name],
                nd_flag_columns: flag.into_iter().collect(),
                ..Selection::default()
            };
            check
                .notes
                .extend(table.series_and_notes(&selection).map(|(_, notes)| notes).unwrap_or_default());
        }
        check.notes.extend(table.unused_flags());
        check.notes.extend(table.short_rows_note());
        check
    }

    pub fn title(&self) -> String {
        match self.left_out {
            0 => "Data check".into(),
            n if self.packed.is_some() => format!("Data check: {n} row{} left out", plural(n)),
            n => format!("Data check: {n} cell{} left out", plural(n)),
        }
    }

    /// The mark of a cell and its reason.
    pub fn mark(&self, table: &Table, row: usize, column: usize) -> Option<(Mark, String)> {
        if self.packed.is_some() {
            let (_, mark, text) = self.rows.get(&row).filter(|(at, ..)| *at == column)?;
            return Some((*mark, text.clone()));
        }
        let status = (*self.columns.get(column)?)?;
        Some(match table.reading(row, column) {
            Reading::Below(limit) => (Mark::Nondetect, format!("Nondetect, detection limit {limit}")),
            Reading::Value(_) if table.is_nondetect(row, column, status) => {
                let status = status?;
                let text = table.text(row, status);
                let text = if text.is_empty() { "blank" } else { &text };
                (Mark::Nondetect, format!("Nondetect: {} is {text}", table.columns[status].trim()))
            }
            Reading::Text => (Mark::LeftOut, "Left out: not a number".into()),
            Reading::Ambiguous => {
                (Mark::LeftOut, "Left out: the comma may mark decimals or thousands. Write it without".into())
            }
            Reading::MissingCode => {
                (Mark::LeftOut, "Left out: 1E31 and over means missing, as in ProUCL".into())
            }
            Reading::Blank | Reading::Value(_) => return None,
        })
    }
}

/// A column that can split the data, and what it would give.
pub struct GroupColumn {
    pub name: String,
    pub groups: usize,
    /// The groups, in the order of the rows.
    pub values: Vec<String>,
    pub description: String,
    /// Numbers, such as a variable: listed apart, after the columns of names.
    pub numeric: bool,
}

fn group_columns(table: &Table) -> Vec<GroupColumn> {
    let flags = table.flag_columns();
    let numeric = table.numeric_columns(&[]);
    let columns = (0..table.columns.len()).filter(|&c| !flags.contains(&table.columns[c]));
    let mut found: Vec<GroupColumn> = columns
        .map(|column| {
            let mut groups: Vec<String> = Vec::new();
            for row in (0..table.rows.len()).filter(|row| !table.is_blank(*row)) {
                let text = table.group_of(row, column);
                if !groups.contains(&text) {
                    groups.push(text);
                }
            }
            let name = table.columns[column].trim().to_string();
            let shown = groups.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            let more = groups.len().saturating_sub(3);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            let description = format!("{name}: {} groups, {shown}{more}", groups.len());
            let numeric = numeric.contains(&table.columns[column]);
            GroupColumn { name, groups: groups.len(), values: groups, description, numeric }
        })
        .collect();
    found.sort_by_key(|g| g.numeric);
    found
}

/// Whether the times repeat, and less within the groups of a column of names.
fn told_apart(table: &Table, time: &str, groups: &[GroupColumn]) -> bool {
    let Ok(time) = table.column_index(time) else { return false };
    let rows: Vec<usize> = (0..table.rows.len()).filter(|row| !table.text(*row, time).is_empty()).collect();
    let distinct = |by: Option<usize>| {
        let key = |row: &usize| (table.text(*row, time), by.map(|column| table.group_of(*row, column)));
        rows.iter().map(key).collect::<HashSet<_>>().len()
    };
    let alone = distinct(None);
    // A name of its own for every row is a sample number, not a well.
    let names =
        groups.iter().filter(|g| !g.numeric && g.name != table.columns[time] && 2 * g.groups <= rows.len());
    alone < rows.len()
        && names.filter_map(|g| table.column_index(&g.name).ok()).any(|column| distinct(Some(column)) > alone)
}

/// What the user chose; checked, so the computation can start.
pub struct Choices {
    /// The rows are series: `variables` are parameters and the groups are points.
    pub packed: bool,
    /// Rows of the packed file that are in no result.
    pub unread: Option<String>,
    pub variables: Vec<String>,
    pub group: Option<String>,
    pub use_nondetects: bool,
    pub analysis: Analysis,
    pub focus: Focus,
    /// Trend: the time column; None for the file order.
    pub time: Option<String>,
    /// Trend without a time column: the first event and the step to the next.
    pub events: (f64, f64),
    /// Two-sample tests: the samples.
    pub samples: Option<Samples>,
}

/// Step 1 of the two-sample tests: the way first, then only its lists.
#[derive(Default)]
struct TwoSamples {
    by_group: bool,
    /// Two variables: indices in `variables`.
    first: Option<usize>,
    second: Option<usize>,
    /// One variable split by a group column (index in `groups`) into two of its groups.
    variable: Option<usize>,
    column: Option<usize>,
    /// Indices in the values of the group column.
    first_group: Option<usize>,
    second_group: Option<usize>,
}

/// The "Select variables" dialog of a module, with its options in the same window.
pub struct ModuleDialog {
    /// The data document it reads.
    pub document: usize,
    file: String,
    rows: usize,
    packed: bool,
    unread: Option<String>,
    variables: Vec<Variable>,
    chosen: Vec<bool>,
    search: String,
    groups: Vec<GroupColumn>,
    group: Option<usize>,
    use_nondetects: bool,
    analysis: Analysis,
    focus: Focus,
    fields: Vec<String>,
    problems: Problems,
    two: TwoSamples,
    /// Trend: the columns that can be the times, numbers or dates, and the one chosen.
    times: Vec<String>,
    time: Option<usize>,
    /// For each of `times`: whether a column of names tells apart its repeated values.
    repeated: Vec<bool>,
    /// Trend: the first event and the step, as written.
    events: [String; 2],
    /// D_ columns not used, and why.
    unused_flags: Vec<String>,
    /// Imputed nondetects: computed while the user chooses, so that the dialog shows what
    /// they are before adding them.
    ros: Option<Ros>,
}

struct Ros {
    model: Model,
    table: Table,
    /// The variables and the group column the columns were computed from.
    chosen: (Vec<String>, Option<String>),
    /// The name of each new column with its values, or why there are none.
    columns: Vec<Result<(String, Imputed), String>>,
}

impl Ros {
    fn update(&mut self, chosen: (Vec<String>, Option<String>)) {
        if self.chosen == chosen {
            return;
        }
        let impute = |variable: &String| {
            let imputed = self.table.impute(variable, chosen.1.as_deref(), self.model).map_err(|e| e.0)?;
            Ok((self.table.free_name(&format!("{}{}", self.model.prefix(), variable.trim())), imputed))
        };
        self.columns = chosen.0.iter().map(impute).collect();
        self.chosen = chosen;
    }

    fn ready(&self) -> Vec<(String, Imputed)> {
        self.columns.iter().flatten().cloned().collect()
    }

    /// What Add will do, in words.
    fn plan(&self) -> String {
        let ready: Vec<String> =
            self.columns.iter().flatten().map(|(name, i)| format!("{name} ({} imputed)", i.count)).collect();
        match ready.len() {
            0 if self.chosen.0.is_empty() => "Tick at least one variable.".into(),
            0 => "Nothing to add.".into(),
            n => format!(
                "Adds {n} column{} to the data: {}. Every value stays in its own row and, in later \
                 computations, the imputed ones count as detected. Undo takes it back.",
                plural(n),
                ready.join(", ")
            ),
        }
    }

    /// What needs attention, in words.
    fn notes(&self) -> Vec<&str> {
        let notes = self.columns.iter().flat_map(|c| match c {
            Ok((_, imputed)) => imputed.notes.iter().map(String::as_str).collect(),
            Err(problem) => vec![problem.as_str()],
        });
        notes.collect()
    }
}

struct Problems {
    variables: Option<&'static str>,
    /// One per field.
    fields: Vec<Option<&'static str>>,
    group: Option<&'static str>,
    samples: Option<&'static str>,
}

pub enum Answer {
    Compute(Box<Choices>),
    /// Imputed nondetects: the name of each new column and its values.
    AddColumns(Vec<(String, Imputed)>),
    Cancel,
}

/// The width of two lists side by side, in the whole dialog or in a column of it.
fn half(ui: &Ui) -> f32 {
    ((ui.available_width() - 34.0) / 2.0).clamp(150.0, 280.0)
}

/// Something to look at before computing.
fn caution(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    Frame::new().fill(crate::pale_amber(ui)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(RichText::new(text).color(crate::amber(ui))).wrap());
    });
}

/// Accepts a decimal comma as well as a point.
pub fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

fn whole(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok()
}

impl ModuleDialog {
    /// `use_nondetects`: from the menu, "With NDs" or "Full (w/o NDs)"; `analysis` holds the
    /// options offered.
    pub fn new(
        document: usize,
        file: &str,
        table: &Table,
        packed: bool,
        use_nondetects: bool,
        analysis: Analysis,
        focus: Focus,
    ) -> Self {
        let (mut variables, groups) = if packed {
            let (parameters, points) = parameters(table);
            (parameters, vec![points])
        } else {
            (variables(table), group_columns(table))
        };
        let is_time = |(i, name): &(usize, &String)| {
            variables.iter().any(|v| v.name == **name) || table.holds_dates(*i)
        };
        let times = match analysis.is_trend() && !packed {
            true => table.columns.iter().enumerate().filter(is_time).map(|(_, name)| name.clone()).collect(),
            false => Vec::new(),
        };
        let repeated = times.iter().map(|time| told_apart(table, time, &groups)).collect();
        let ros = match analysis {
            Analysis::Ros(model) => {
                variables.retain(|v| v.below > 0 || v.flagged.as_ref().is_some_and(|(_, n)| *n > 0));
                Some(Ros { model, table: table.clone(), chosen: Default::default(), columns: vec![] })
            }
            _ => None,
        };
        Self {
            document,
            file: file.to_string(),
            rows: table.rows.len(),
            packed,
            unread: if packed { unread_rows(table) } else { None },
            // A packed file is a batch: everything, unless the user says otherwise.
            chosen: vec![packed; variables.len()],
            variables,
            search: String::new(),
            groups,
            group: packed.then_some(0),
            use_nondetects,
            analysis,
            focus,
            fields: analysis.fields().into_iter().map(|f| f.value).collect(),
            problems: Problems {
                variables: None,
                fields: vec![None; analysis.fields().len()],
                group: None,
                samples: None,
            },
            two: TwoSamples { column: packed.then_some(0), ..TwoSamples::default() },
            times,
            time: None,
            repeated,
            events: ["1".into(), "1".into()],
            unused_flags: if packed { Vec::new() } else { table.unused_flags() },
            ros,
        }
    }

    pub fn has_variables(&self) -> bool {
        !self.variables.is_empty()
    }

    /// What the file calls the variables.
    fn what(&self) -> &'static str {
        if self.packed { "parameter" } else { "variable" }
    }

    fn nothing_ticked(&self) -> &'static str {
        if self.packed { "Tick at least one parameter." } else { "Tick at least one variable." }
    }

    fn any_nondetects(&self) -> bool {
        self.variables.iter().any(Variable::has_nondetects)
    }

    fn selected(&self) -> Vec<&str> {
        self.variables.iter().zip(&self.chosen).filter(|(_, on)| **on).map(|(v, _)| v.name.as_str()).collect()
    }

    /// What Compute will produce, in words.
    fn plan(&self) -> String {
        if self.analysis.is_two_sample() {
            return match self.samples() {
                Ok(_) => format!(
                    "Computes 1 comparison, in one new document: \"{}\". The data stay as they are.",
                    self.document_name()
                ),
                Err(missing) => missing.into(),
            };
        }
        let names = self.selected();
        if names.is_empty() {
            return self.nothing_ticked().into();
        }
        let (n, what) = (names.len(), self.what());
        if self.analysis.is_graph() {
            let mut graphs = format!("Draws {n} graph{}, ", plural(n));
            graphs += &match self.group.map(|g| &self.groups[g]) {
                Some(g) => format!(
                    "{} with the {} groups of {} together; every group also on its own",
                    if n > 1 { "each" } else { names[0] },
                    g.groups,
                    g.name
                ),
                None => format!("one per {what}"),
            };
            if n > 1 {
                graphs += &format!(". One more has all the {what}s");
            }
            return graphs + ". Scale, lines and the rest are beside the graph and change it at once.";
        }
        let results = match (self.group.map(|g| &self.groups[g]), self.analysis.is_anova()) {
            (None, true) => return "Choose the group column: ANOVA compares its groups.".into(),
            (Some(g), true) => {
                format!(
                    "{n} result{}, one per {what} across the {} groups of {}",
                    plural(n),
                    g.groups,
                    g.name
                )
            }
            (None, false) => format!("{n} result{}, one per {what}", plural(n)),
            (Some(_), false) if self.packed => {
                let chosen = self.variables.iter().zip(&self.chosen).filter(|(_, on)| **on);
                let results: usize = chosen.filter_map(|(v, _)| v.series).sum();
                format!("{results} result{}: {n} parameter{}, each at its points", plural(results), plural(n))
            }
            (Some(g), false) => {
                format!("{n} variable{} × {} groups = {} results", plural(n), g.groups, n * g.groups)
            }
        };
        let view = match self.analysis {
            Analysis::Trend { first, .. } => format!(" It opens on {}.", first.view()),
            _ => String::new(),
        };
        format!(
            "Computes {results}, in one new document: \"{}\".{view} The data stay as they are.",
            self.document_name()
        )
    }

    /// The first event and the step to the next; None when they are not numbers, or the step is not
    /// above zero.
    fn events(&self) -> Option<(f64, f64)> {
        let [start, step] = &self.events;
        Some((number(start)?, number(step).filter(|step| *step > 0.0)?))
    }

    /// "UCL · Zn, Cu by Zone · data.xls", "BTV · Gamma · Zn · data.xls"
    pub fn document_name(&self) -> String {
        if self.analysis.is_two_sample() {
            let shown = match self.samples() {
                Ok(Samples::Variables(a, b)) => format!("{a} vs {b}"),
                Ok(Samples::Groups { variable, first, second, .. }) => {
                    format!("{variable}: {first} vs {second}")
                }
                Err(_) => "samples to choose".into(),
            };
            return format!("{} · {shown} · {}", self.analysis.short(), self.file);
        }
        let names = self.selected();
        let shown = if names.len() > 3 {
            format!("{} and {} more", names[..3].join(", "), names.len() - 3)
        } else {
            names.join(", ")
        };
        let by = self.group.map(|g| format!(" by {}", self.groups[g].name)).unwrap_or_default();
        let focus = match self.focus {
            // The same document whichever entry asked for it.
            _ if matches!(self.analysis, Analysis::Gof { .. }) => String::new(),
            Focus::All => String::new(),
            focus => format!("{} · ", focus.label()),
        };
        format!("{} · {focus}{shown}{by} · {}", self.analysis.short(), self.file)
    }

    /// The user counts as detected the nondetects of a chosen variable.
    pub fn ignores_nondetects(&self) -> bool {
        let mut chosen = self.variables.iter().zip(&self.chosen).filter(|(_, on)| **on);
        !self.use_nondetects && chosen.any(|(v, _)| v.has_nondetects())
    }

    /// The chosen variables have nondetects, and the user counts them as detected.
    fn ignored_note(&self) -> Option<String> {
        let chosen: Vec<&Variable> = match self.analysis.is_two_sample() {
            true => self.two_variables(),
            false => self.variables.iter().zip(&self.chosen).filter(|(_, on)| **on).map(|(v, _)| v).collect(),
        };
        let marked: usize = chosen.iter().map(|v| v.marked()).sum();
        if self.use_nondetects || marked == 0 {
            return None;
        }
        let values: usize = chosen.iter().map(|v| v.values).sum();
        let of = match chosen[..] {
            [one] => one.name.clone(),
            _ => format!("the {} chosen {}s", chosen.len(), self.what()),
        };
        let marked = match marked {
            1 => format!("1 of the {values} values of {of} is marked as a nondetect."),
            n => format!("{n} of the {values} values of {of} are marked as nondetects."),
        };
        let effect = match self.analysis.is_anova() {
            true => "Ignoring them can change the answer.",
            false => "Computed this way, each one counts as detected at its detection limit.",
        };
        Some(format!("{marked} {effect} To use the marks, choose \"{USE_THEM}\"."))
    }

    /// The same dates more than once, and a column of names that would tell them apart.
    fn mixed_note(&self) -> Option<&'static str> {
        (self.group.is_none() && self.time.is_some_and(|t| self.repeated[t])).then_some(
            "The same dates appear more than once. If the data come from several wells, choose the well \
             column in \"Split by group\": together, their trends mix.",
        )
    }

    fn check(&mut self) -> Option<Choices> {
        let read = self.analysis.read(&self.fields);
        let two = self.analysis.is_two_sample();
        let samples = self.samples();
        self.problems = Problems {
            variables: (!two && self.selected().is_empty()).then_some(self.nothing_ticked()),
            fields: read.clone().err().unwrap_or_else(|| vec![None; self.fields.len()]),
            group: (self.analysis.is_anova() && self.group.is_none())
                .then_some("Choose the group column: ANOVA compares its groups."),
            samples: if two { samples.clone().err() } else { None },
        };
        if self.problems.variables.is_some()
            || self.problems.group.is_some()
            || self.problems.samples.is_some()
        {
            return None;
        }
        let time = self.time.map(|t| self.times[t].clone());
        // The dialog says it under the fields.
        let events = if time.is_none() { self.events()? } else { (1.0, 1.0) };
        let variables = match &samples {
            Ok(Samples::Variables(a, b)) if two => vec![a.clone(), b.clone()],
            Ok(Samples::Groups { variable, .. }) if two => vec![variable.clone()],
            _ => self.selected().into_iter().map(String::from).collect(),
        };
        Some(Choices {
            packed: self.packed,
            unread: self.unread.clone(),
            variables,
            group: self.group.filter(|_| !two).map(|g| self.groups[g].name.clone()),
            use_nondetects: self.use_nondetects && self.any_nondetects(),
            analysis: read.ok()?,
            focus: self.focus,
            time,
            events,
            samples: samples.ok().filter(|_| two),
        })
    }

    /// The two samples, or what is still to choose.
    fn samples(&self) -> Result<Samples, &'static str> {
        let two = &self.two;
        let name = |i: Option<usize>| i.map(|i| self.variables[i].name.clone());
        if !two.by_group {
            let first = name(two.first).ok_or("Choose sample 1.")?;
            let second = name(two.second).ok_or("Choose sample 2.")?;
            if first == second {
                return Err(match self.packed {
                    true => "Choose two different parameters.",
                    false => "Choose two different variables.",
                });
            }
            return Ok(Samples::Variables(first, second));
        }
        let texts = if self.packed {
            ["Choose the parameter.", "Choose the point of sample 1.", "Choose the point of sample 2."]
        } else {
            ["Choose the variable.", "Choose the group of sample 1.", "Choose the group of sample 2."]
        };
        let variable = name(two.variable).ok_or(texts[0])?;
        let column = two.column.map(|c| &self.groups[c]).ok_or("Choose the group column.")?;
        let group = |i: Option<usize>| i.and_then(|i| column.values.get(i).cloned());
        let first = group(two.first_group).ok_or(texts[1])?;
        let second = group(two.second_group).ok_or(texts[2])?;
        if first == second {
            return Err(match self.packed {
                true => "Choose two different points.",
                false => "Choose two different groups.",
            });
        }
        Ok(Samples::Groups { variable, column: column.name.clone(), first, second })
    }

    fn no_nondetects(&self) -> String {
        let columns = if self.packed { "" } else { "no D_ columns, " };
        format!(
            "{} has no nondetects ({columns}no values written with <): every value counts as detected.",
            self.file
        )
    }

    /// The variables chosen for a two-sample test.
    fn two_variables(&self) -> Vec<&Variable> {
        let two = &self.two;
        let chosen = if two.by_group { [two.variable, None] } else { [two.first, two.second] };
        chosen.into_iter().flatten().map(|i| &self.variables[i]).collect()
    }

    fn samples_step(&mut self, ui: &mut Ui) {
        step(ui, "1 · Samples");
        ui.horizontal(|ui| {
            let texts = match self.packed {
                true => ["Two parameters", "One parameter, two points"],
                false => ["Two variables", "One variable, two groups"],
            };
            for (by_group, text) in [false, true].into_iter().zip(texts) {
                if ui.radio(self.two.by_group == by_group, text).clicked() {
                    self.two.by_group = by_group;
                    self.problems.samples = None;
                }
            }
        });
        let names: Vec<String> = self.variables.iter().map(|v| v.name.clone()).collect();
        let before = (self.two.variable, self.two.column);
        Grid::new("samples").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            if self.two.by_group {
                let packed = self.packed;
                choose(ui, if packed { "Parameter" } else { "Variable" }, &names, &mut self.two.variable);
                let variable = self.two.variable.map(|v| names[v].clone());
                let columns: Vec<String> = self.groups.iter().map(|g| g.description.clone()).collect();
                ui.vertical(|ui| {
                    // The points of a packed file are the only groups.
                    if packed {
                        return;
                    }
                    ui.weak("Group column");
                    let text = self.two.column.map_or("Choose…", |c| columns[c].as_str());
                    ComboBox::from_id_salt("Group column").width(half(ui)).selected_text(text).show_ui(
                        ui,
                        |ui| {
                            for (i, group) in self.groups.iter().enumerate() {
                                if Some(&group.name) != variable.as_ref() {
                                    ui.selectable_value(&mut self.two.column, Some(i), &group.description);
                                }
                            }
                        },
                    );
                });
                ui.end_row();
                let values = self.two.column.map(|c| self.groups[c].values.clone()).unwrap_or_default();
                let labels = match packed {
                    true => ["Sample 1: point", "Sample 2: point"],
                    false => ["Sample 1: group", "Sample 2: group"],
                };
                choose(ui, labels[0], &values, &mut self.two.first_group);
                choose(ui, labels[1], &values, &mut self.two.second_group);
            } else {
                choose(ui, "Sample 1", &names, &mut self.two.first);
                choose(ui, "Sample 2", &names, &mut self.two.second);
            }
            ui.end_row();
        });
        if (self.two.variable, self.two.column) != before {
            if self.two.column != before.1 {
                (self.two.first_group, self.two.second_group) = (None, None);
            }
            if !self.packed
                && self
                    .two
                    .column
                    .is_some_and(|c| Some(&self.groups[c].name) == self.two.variable.map(|v| &names[v]))
            {
                self.two.column = None;
            }
        }
        if self.samples().is_ok() {
            self.problems.samples = None;
        }
        problem(ui, self.problems.samples);
    }

    /// The trends: a time column, or how to number the events.
    fn times_step(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        if !self.packed {
            let free: Vec<bool> = {
                let chosen = self.selected();
                self.times.iter().map(|time| !chosen.contains(&time.as_str())).collect()
            };
            self.time = self.time.filter(|t| free[*t]);
            ui.weak("Time column");
            let none = "None: the rows in file order";
            let text = self.time.map_or(none, |t| self.times[t].as_str());
            ComboBox::from_id_salt("time").width(half(ui)).selected_text(text).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.time, None, none);
                for (i, name) in self.times.iter().enumerate().filter(|(i, _)| free[*i]) {
                    ui.selectable_value(&mut self.time, Some(i), name);
                }
            });
        }
        if self.time.is_some() {
            ui.weak("Numbers or dates. With dates the slopes are per year.");
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Events numbered from");
            ui.add(TextEdit::singleline(&mut self.events[0]).desired_width(44.0));
            ui.label("in steps of");
            ui.add(TextEdit::singleline(&mut self.events[1]).desired_width(44.0));
        });
        ui.weak("A missing value keeps its place, so the events after it do not move.");
        let wrong =
            self.events().is_none().then_some("Write two numbers, with a step above 0, such as 1 and 1.");
        problem(ui, wrong);
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Answer> {
        // The hypotheses beside the data, where there is room: all of it in sight at once.
        let window = ui.ctx().content_rect().size();
        let wide = self.hypothesis().is_some() && window.x >= 1040.0;
        ui.set_width(if wide { 980.0 } else { 600.0 });
        ui.heading(self.analysis.title(self.focus));
        let layout = if self.packed { ", one series per row" } else { "" };
        ui.weak(format!("Data: {} · {} rows{layout}", self.file, self.rows));
        ui.separator();
        // In a low window the steps scroll; the plan and the buttons stay in sight.
        let room = (window.y - 250.0).max(120.0);
        // A bar always in sight, or the hypotheses below the edge would seem not to exist.
        ui.spacing_mut().scroll = style::ScrollStyle::thin();
        let steps = ScrollArea::vertical().id_salt("steps").max_height(room).min_scrolled_height(room);
        steps.show(ui, |ui| {
            if wide {
                let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 28.0);
                ui.columns(2, |columns| {
                    let [left, right] = columns else { return };
                    for (i, column) in [left, right].into_iter().enumerate() {
                        column.spacing_mut().item_spacing.x = gap;
                        // Not the justified layout of the columns, which spaces out the words.
                        column.with_layout(Layout::top_down(Align::Min), |ui| match i {
                            0 => self.data_steps(ui),
                            _ => self.options_step(ui),
                        });
                    }
                });
            } else {
                self.data_steps(ui);
                ui.add_space(6.0);
                self.options_step(ui);
            }
        });
        self.plan_box(ui);
        self.buttons(ui)
    }

    /// The hypothesis test, and whether it compares two samples.
    fn hypothesis(&self) -> Option<(Pick, bool)> {
        match self.analysis {
            Analysis::OneSample { test, .. } => Some((test, false)),
            Analysis::TwoSample { test, .. } => Some((test, true)),
            _ => None,
        }
    }

    fn data_steps(&mut self, ui: &mut Ui) {
        if self.analysis.is_two_sample() {
            self.samples_step(ui);
        } else {
            step(ui, if self.packed { "1 · Parameters" } else { "1 · Variables" });
            ui.horizontal(|ui| {
                let hint = format!("Search {}s", self.what());
                let search = TextEdit::singleline(&mut self.search)
                    .hint_text(hint)
                    .desired_width(ui.available_width().min(540.0));
                ui.add(search);
                if !self.search.is_empty() && ui.button("×").on_hover_text("Clear the search").clicked() {
                    self.search.clear();
                }
            });
            let query = self.search.trim().to_lowercase();
            let shown: Vec<usize> = (0..self.variables.len())
                .filter(|&i| self.variables[i].name.to_lowercase().contains(&query))
                .collect();
            let on = shown.iter().filter(|&&i| self.chosen[i]).count();
            ScrollArea::vertical().max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                Grid::new("variables").num_columns(5).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                    let mut all = !shown.is_empty() && on == shown.len();
                    let label = if query.is_empty() {
                        "Select all".to_string()
                    } else {
                        format!("Select all {} shown", shown.len())
                    };
                    let select_all = Checkbox::new(&mut all, RichText::new(label).strong())
                        .indeterminate(on > 0 && on < shown.len());
                    if ui.add_enabled(!shown.is_empty(), select_all).changed() {
                        let every = on == shown.len();
                        for &i in &shown {
                            self.chosen[i] = !every;
                        }
                        self.problems.variables = None;
                    }
                    if self.packed {
                        ui.label(RichText::new("Points").strong());
                    }
                    ui.label(RichText::new("Values").strong());
                    ui.label(RichText::new("Nondetects").strong());
                    ui.label(RichText::new("Left out").strong());
                    ui.end_row();
                    for &i in &shown {
                        let variable = &self.variables[i];
                        if ui.checkbox(&mut self.chosen[i], &variable.name).changed() {
                            self.problems.variables = None;
                        }
                        for count in variable.series.into_iter().chain([variable.values]) {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(count.to_string())
                            });
                        }
                        match variable.nondetects() {
                            Some(text) => ui.label(text),
                            None => ui.weak("none"),
                        };
                        match variable.left_out {
                            0 => ui.weak("none"),
                            n => ui
                                .colored_label(crate::amber(ui), n.to_string())
                                .on_hover_text("Cells that are not values: see Data check above the data."),
                        };
                        ui.end_row();
                    }
                });
            });
            if shown.is_empty() && !self.variables.is_empty() {
                ui.horizontal(|ui| {
                    ui.weak(format!("No {} matches \"{}\".", self.what(), self.search.trim()));
                    if ui.link("Clear the search").clicked() {
                        self.search.clear();
                    }
                });
            }
            let selected = self.chosen.iter().filter(|c| **c).count();
            let hidden = selected - on;
            let mut count = if query.is_empty() {
                let n = self.variables.len();
                format!("{n} {}{} · {selected} selected", self.what(), plural(n))
            } else {
                format!("{} of {} shown · {selected} selected", shown.len(), self.variables.len())
            };
            if hidden > 0 {
                count += &format!(" ({hidden} not shown by the search, still selected)");
            }
            ui.weak(count);
            if self.variables.iter().any(|v| v.flagged.is_some()) {
                ui.weak(
                    "The D_ columns in use mark nondetects (0 = nondetect) and are not listed as variables.",
                );
            } else if !self.any_nondetects() && self.unused_flags.is_empty() {
                ui.weak(self.no_nondetects());
            }
            problem(ui, self.problems.variables);
        }

        let chosen: Vec<String> = self.selected().into_iter().map(String::from).collect();
        let chosen: Vec<&str> = chosen.iter().map(String::as_str).collect();
        if !self.packed && self.group.is_some_and(|g| chosen.contains(&self.groups[g].name.as_str())) {
            self.group = None;
        }
        ui.add_space(6.0);
        let (two, anova, ros) = (self.analysis.is_two_sample(), self.analysis.is_anova(), self.ros.is_some());
        let trend = self.analysis.is_trend();
        step(
            ui,
            match () {
                _ if two => "2 · Nondetects",
                _ if ros => "2 · Groups",
                _ if trend && self.any_nondetects() => "2 · Groups, nondetects and time",
                _ if trend => "2 · Groups and time",
                _ if self.packed => "2 · Points and nondetects",
                _ => "2 · Groups and nondetects",
            },
        );
        if two && !self.any_nondetects() && self.unused_flags.is_empty() {
            ui.weak(self.no_nondetects());
        }
        for variable in two.then(|| self.two_variables()).into_iter().flatten().filter(|v| v.left_out > 0) {
            let (n, name) = (variable.left_out, &variable.name);
            let text = format!("{name}: {n} cell{} left out, see Data check above the data.", plural(n));
            ui.colored_label(crate::amber(ui), text);
        }
        if let Some(unread) = &self.unread {
            let text = format!("Rows left out: {unread}. See Data check above the data.");
            ui.add(Label::new(RichText::new(text).color(crate::amber(ui))).wrap());
        }
        for note in &self.unused_flags {
            ui.add(Label::new(RichText::new(note).color(crate::red(ui))).wrap());
        }
        ui.horizontal(|ui| {
            if !two {
                ui.vertical(|ui| {
                    ui.weak(match () {
                        _ if self.packed => "Points",
                        _ if anova => "Group column (required)",
                        _ if ros => "Impute each group on its own",
                        _ => "Split by group",
                    });
                    let none = if ros {
                        "No groups: all the values together"
                    } else if self.analysis.is_graph() && !self.packed {
                        "No groups: one graph per variable"
                    } else if self.packed {
                        "All the points together"
                    } else {
                        "No groups: one result per variable"
                    };
                    let across =
                        format!("ANOVA compares the {} points", self.groups.first().map_or(0, |g| g.groups));
                    let describe = |group: &GroupColumn| match self.packed && anova {
                        true => across.clone(),
                        false => group.description.clone(),
                    };
                    let text = self.group.map_or(none.to_string(), |g| describe(&self.groups[g]));
                    ComboBox::from_id_salt("group").width(half(ui)).selected_text(text).show_ui(ui, |ui| {
                        if !(self.packed && anova) {
                            ui.selectable_value(&mut self.group, None, none);
                        }
                        let mut numbers_shown = false;
                        for (i, group) in self.groups.iter().enumerate() {
                            // A variable being computed cannot split itself.
                            if !self.packed && chosen.contains(&group.name.as_str()) {
                                continue;
                            }
                            if group.numeric && !numbers_shown {
                                numbers_shown = true;
                                ui.separator();
                                ui.weak("Columns of numbers");
                            }
                            if ui.selectable_value(&mut self.group, Some(i), describe(group)).clicked() {
                                self.problems.group = None;
                            }
                        }
                    });
                    problem(ui, self.problems.group);
                });
            }
            if self.any_nondetects() && !ros {
                ui.vertical(|ui| {
                    ui.weak("Nondetects");
                    let text = |on: bool| {
                        if on { USE_THEM } else { "Ignore them: every value is detected" }
                    };
                    ComboBox::from_id_salt("nondetects")
                        .width(half(ui))
                        .selected_text(text(self.use_nondetects))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.use_nondetects, true, text(true));
                            ui.selectable_value(&mut self.use_nondetects, false, text(false));
                        });
                });
            }
        });
        if let Some(text) = self.ignored_note().filter(|_| !ros) {
            caution(ui, &text);
        }
        if let Some(text) = self.mixed_note() {
            caution(ui, text);
        }

        if self.analysis.is_trend() {
            self.times_step(ui);
        }
    }

    fn options_step(&mut self, ui: &mut Ui) {
        // The options of a graph are beside it.
        if self.ros.is_none() && !self.analysis.is_graph() {
            step(ui, "3 · Options");
        }
        let specs = self.analysis.fields();
        if let Some((test, two)) = self.hypothesis() {
            question::show(ui, test, two, &specs, &mut self.fields, &mut self.problems.fields);
        } else if !specs.is_empty() {
            ui.columns(3, |columns| {
                let fields = self.fields.iter_mut().zip(self.problems.fields.iter_mut());
                for ((column, spec), (text, problem)) in columns.iter_mut().zip(&specs).zip(fields) {
                    field(column, spec, text, problem);
                }
            });
        }
        if let Some(note) = self.analysis.note() {
            ui.weak(note);
        }
    }

    /// What will be computed, in words.
    fn plan_box(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        let chosen = self.selected().into_iter().map(String::from).collect();
        let group = self.group.map(|g| self.groups[g].name.clone());
        let plan = match &mut self.ros {
            Some(ros) => {
                ros.update((chosen, group));
                ros.plan()
            }
            None => self.plan(),
        };
        Frame::new().fill(crate::pale_blue(ui)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((test, two)) = self.hypothesis() {
                ui.label(RichText::new(question::explain(test, two, &self.fields)).color(crate::blue(ui)));
            }
            ui.label(RichText::new(plan).color(crate::blue(ui)));
        });
        let notes = self.ros.as_ref().map(Ros::notes).unwrap_or_default();
        if !notes.is_empty() {
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("notes").max_height(110.0).auto_shrink([false, true]).show(
                ui,
                |ui| {
                    for note in notes {
                        ui.add(Label::new(RichText::new(note).color(crate::amber(ui))).wrap());
                    }
                },
            );
        }
    }

    fn buttons(&mut self, ui: &mut Ui) -> Option<Answer> {
        let mut answer = None;
        let ros = self.ros.is_some();
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let columns = self.ros.as_ref().map(Ros::ready);
            let text = match &columns {
                Some(columns) if columns.len() > 1 => "Add columns",
                Some(_) => "Add column",
                None if self.analysis.is_graph() => "Draw",
                None => "Compute",
            };
            let go = Button::new(RichText::new(text).strong()).fill(crate::blue(ui).gamma_multiply(0.25));
            let clicked = ui.add(go).clicked();
            match columns {
                Some(columns) if clicked && !columns.is_empty() => {
                    answer = Some(Answer::AddColumns(columns));
                }
                _ => {
                    let choices = if clicked { self.check() } else { None };
                    answer = choices.filter(|_| !ros).map(|c| Answer::Compute(Box::new(c)));
                }
            }
            if ui.button("Cancel").clicked() {
                answer = Some(Answer::Cancel);
            }
        });
        answer
    }
}

/// A list to choose one of `options` from, under its label.
fn choose(ui: &mut Ui, label: &str, options: &[String], value: &mut Option<usize>) {
    ui.vertical(|ui| {
        ui.weak(label);
        let text = value.and_then(|v| options.get(v)).map_or("Choose…", String::as_str);
        ComboBox::from_id_salt(label).width(half(ui)).selected_text(text).show_ui(ui, |ui| {
            for (i, option) in options.iter().enumerate() {
                ui.selectable_value(value, Some(i), option);
            }
        });
    });
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn step(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).strong());
}

pub fn problem(ui: &mut Ui, text: Option<&str>) {
    if let Some(text) = text {
        ui.colored_label(crate::red(ui), text);
    }
}

pub fn field(ui: &mut Ui, spec: &Field, text: &mut String, problem_text: &mut Option<&'static str>) {
    ui.weak(spec.label);
    if spec.choices.is_empty() {
        if ui.add(TextEdit::singleline(text).desired_width(f32::INFINITY)).changed() {
            *problem_text = None;
        }
    } else {
        // Wrapped, so that long forms and six levels stay inside their column.
        ui.horizontal_wrapped(|ui| {
            for (value, label) in spec.choices {
                if ui.radio(text == value, *label).clicked() {
                    *text = value.to_string();
                    *problem_text = None;
                }
            }
        });
    }
    ui.small(spec.hint);
    problem(ui, *problem_text);
}

/// What to compute, one item per result in the order of the index (variable by variable, then
/// group): a series, the groups of a variable (ANOVA) or a pair of samples (two-sample tests). The
/// number is that of the nondetects counted as detected, as the user asked.
pub fn series(table: &Table, choices: &Choices) -> Result<Vec<(String, Work, usize)>, String> {
    let ignore = |(name, mut work): (String, Work)| {
        let ignored = if choices.use_nondetects { 0 } else { work.count_as_detected() };
        (name, work, ignored)
    };
    Ok(marked_series(table, choices)?.into_iter().map(ignore).collect())
}

fn marked_series(table: &Table, choices: &Choices) -> Result<Vec<(String, Work)>, String> {
    let rows: Vec<Series> = match choices.packed {
        true => table.packed_rows().into_iter().filter_map(|(_, s)| s.ok()).collect(),
        false => Vec::new(),
    };
    let read_packed = |variable: &str, by_point: bool| {
        let own = rows.iter().filter(|s| s.parameter == variable).cloned();
        if by_point { own.collect() } else { pooled(own, "").into_iter().collect::<Vec<_>>() }
    };
    let read = |variable: &str, group: Option<String>| {
        let status = table.status_column(variable);
        let selection = |group| Selection {
            value_columns: vec![variable.to_string()],
            group_column: group,
            nd_flag_columns: status.into_iter().map(String::from).collect(),
            time_column: choices.time.clone(),
            ..Selection::default()
        };
        let mut series = match choices.packed {
            true => read_packed(variable, group.is_some()),
            false => table.series(&selection(group)).map_err(|e| e.0)?,
        };
        let (start, step) = choices.events;
        for s in series.iter_mut().filter(|s| s.clock == Clock::Events) {
            s.times.iter_mut().for_each(|t| *t = start + (*t - 1.0) * step);
            if step != 1.0 {
                // Such as months: the slopes are per unit of these numbers.
                s.clock = Clock::Numbers;
            }
        }
        Ok::<_, String>(series)
    };
    let sample = |s: Series, name: String| Sample { name, observations: s.observations };
    match &choices.samples {
        Some(Samples::Variables(a, b)) => {
            let mut first = read(a, None)?;
            let mut second = read(b, None)?;
            let (Some(x), Some(y)) = (first.pop(), second.pop()) else {
                return Err("a sample has no values".into());
            };
            let work = Work::Pair(sample(x, a.clone()), sample(y, b.clone()));
            return Ok(vec![(format!("{a} vs {b}"), work)]);
        }
        Some(Samples::Groups { variable, column, first, second }) => {
            let groups = read(variable, Some(column.clone()))?;
            let pick = |g: &str| {
                let found = groups.iter().filter(|s| s.point == g).cloned();
                pooled(found, g)
                    .map(|s| sample(s, format!("{variable} · {g}")))
                    .ok_or(format!("group {g} has no values"))
            };
            let work = Work::Pair(pick(first)?, pick(second)?);
            return Ok(vec![(format!("{variable}: {first} vs {second}"), work)]);
        }
        None => {}
    }
    let mut out = Vec::new();
    for variable in &choices.variables {
        let all = read(variable, choices.group.clone())?;
        if choices.analysis.is_anova() || choices.analysis.is_graph() {
            out.push((variable.clone(), Work::Groups(all)));
            continue;
        }
        for s in all {
            let name = if s.point.is_empty() {
                s.parameter.clone()
            } else {
                format!("{} · {}", s.parameter, s.point)
            };
            out.push((name, Work::One(s)));
        }
    }
    Ok(out)
}

/// All the observations as one series; None without any series.
fn pooled(series: impl Iterator<Item = Series>, point: &str) -> Option<Series> {
    let mut all = series.reduce(|mut all, s| {
        // The events of the second go on after the first.
        let before = if s.clock == Clock::Events { all.observations.len() + all.missing } else { 0 };
        all.times.extend(s.times.iter().map(|t| t + before as f64));
        all.observations.extend(s.observations);
        all.rows.extend(s.rows);
        (all.missing, all.left_out) = (all.missing + s.missing, all.left_out + s.left_out);
        all
    })?;
    all.point = point.to_string();
    Some(all)
}

/// A computation in progress.
pub struct Job {
    pub name: String,
    pub done: Arc<AtomicUsize>,
    pub total: usize,
    pub cancel: Arc<AtomicBool>,
    pub finished: Receiver<Option<Results>>,
}

/// Starts computing; the window gets the results, or None when cancelled.
pub fn start(
    name: String,
    series: Vec<(String, Work, usize)>,
    source: Source,
    choices: &Choices,
    digits: usize,
    plots: Option<Box<Plots>>,
    ctx: Context,
) -> Job {
    let (sender, finished) = channel();
    let done = Arc::new(AtomicUsize::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (analysis, focus) = (choices.analysis, choices.focus);
    let nondetects = match (choices.use_nondetects, choices.packed) {
        (true, true) => "as marked in the data: values written with <",
        (true, false) => "as marked in the data: D_ columns and values written with <",
        (false, _) => "ignored: every value counted as detected",
    };
    let mut info = vec![("input", source.to_string())];
    info.extend(analysis.info());
    info.push(("nondetects", nondetects.to_string()));
    if analysis.is_trend() {
        let clock = series.iter().find_map(|(_, work, _)| match work {
            Work::One(s) => Some(s.clock),
            _ => None,
        });
        let time = match (&choices.time, clock) {
            (Some(name), Some(Clock::Dates)) => format!("{name} (dates, slopes per year)"),
            (Some(name), _) => name.clone(),
            (None, _) => {
                let (start, step) = choices.events;
                format!("events from {start} in steps of {step}, in file order")
            }
        };
        info.push(("time", time));
    }
    info.extend(choices.unread.clone().map(|rows| ("rows left out", rows)));
    if digits != 6 {
        info.push(("numbers", format!("full precision, {digits} significant digits")));
    }
    info.push(("generated", openucl_report::utc_now()));
    let total = series.len();
    let (progress, stop) = (done.clone(), cancel.clone());
    std::thread::spawn(move || {
        openucl_report::set_digits(digits);
        let compute = |(name, s, ignored): &(String, Work, usize)| {
            // A fault in one series is reported there; the others still get their result.
            let mut outcome = catch_unwind(AssertUnwindSafe(|| analysis.report(s, &source, focus)))
                .unwrap_or_else(|_| Err("internal error while computing: please report it".into()));
            if let Ok(report) = &mut outcome {
                warn_ignored(report, *ignored, s.values());
            }
            let identification = match s {
                Work::One(s) => openucl_report::identification(s),
                Work::Groups(_) | Work::Pair(..) => vec![name.clone()],
            };
            Item { name: name.clone(), identification, outcome }
        };
        let items: Option<Vec<Item>> = std::thread::scope(|scope| {
            let count = |item| {
                progress.fetch_add(1, Ordering::Relaxed);
                ctx.request_repaint();
                (!stop.load(Ordering::Relaxed)).then_some(item)
            };
            in_parallel(scope, &series, compute).map(count).collect()
        });
        let Some(items) = items else {
            let _ = sender.send(None);
            ctx.request_repaint();
            return;
        };
        let gof = matches!(analysis, Analysis::Gof { .. });
        let module = if gof { "Goodness of fit".into() } else { analysis.title(focus) };
        // Several results open on their summary, unless one distribution was asked to be seen, or
        // the graph of the trends can hold the groups.
        let graph = match plots.as_deref() {
            Some(Plots::Fit(_)) => focus != Focus::All,
            Some(Plots::Trend(trends)) => trends.graphs.variables[0].1.len() <= MOST_PANELS,
            None => false,
        };
        let shown = (items.len() == 1 || graph).then_some(0);
        let (mut header, view) = (analysis.header(), View::default());
        if matches!(plots.as_deref(), Some(Plots::Fit(fit)) if !fit.nondetects) {
            header = &gof::HEADER[..gof::WITHOUT_NONDETECTS];
        }
        let results = Results { module, info, header, items, shown, view, plots };
        let _ = sender.send(Some(results));
        ctx.request_repaint();
    });
    Job { name, done, total, cancel, finished }
}

#[cfg(test)]
mod tests {
    use openucl_core::Alternative;

    use super::*;
    use openucl_data::Cell;

    fn table() -> Table {
        let row = |zn: f64, d: f64, zone: &str| {
            vec![Cell::Number(zn), Cell::Number(d), Cell::Text(zone.into()), Cell::Number(zn * 2.0)]
        };
        let mut rows: Vec<Vec<Cell>> = (0..12)
            .map(|i| {
                row(f64::from(i) + 1.0, if i % 4 == 0 { 0.0 } else { 1.0 }, if i < 6 { "A" } else { "B" })
            })
            .collect();
        rows[11][0] = Cell::Empty;
        Table {
            columns: vec!["Zn".into(), "D_Zn".into(), "Zone".into(), "Cu".into()],
            rows,
            short_rows: vec![],
        }
    }

    #[test]
    fn flag_columns_are_not_variables_and_their_nondetects_are_counted() {
        let found = variables(&table());
        let names: Vec<&str> = found.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Zn", "Cu"]);
        assert_eq!(found[0].values, 11);
        assert_eq!(found[0].nondetects().as_deref(), Some("3, from column D_Zn"));
        assert_eq!(found[1].nondetects(), None);
        assert!(DataCheck::new(&table(), false).notes.is_empty());
    }

    #[test]
    fn the_ros_dialog_shows_the_columns_before_adding_them() {
        let table = table();
        let analysis = Analysis::Ros(Model::Lognormal);
        let mut dialog = ModuleDialog::new(0, "a.csv", &table, false, true, analysis, Focus::All);
        let names: Vec<&str> = dialog.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Zn"], "only the variables with nondetects");
        let ctx = Context::default();
        let mut time = 0.0;
        let mut frame = |dialog: &mut ModuleDialog, events: Vec<Event>| {
            time += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 800.0)));
            let input = RawInput { screen_rect, time: Some(time), events, ..Default::default() };
            let mut answer = None;
            let output = ctx.run_ui(input, |ui| answer = dialog.show(ui));
            let texts = output.shapes.into_iter().filter_map(|s| match s.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            });
            (answer, texts.collect::<Vec<_>>())
        };
        let press = |pos, pressed| {
            let modifiers = Modifiers::NONE;
            let button = PointerButton::Primary;
            vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers }]
        };
        frame(&mut dialog, vec![]);
        let (_, texts) = frame(&mut dialog, vec![]);
        let add = texts.iter().find(|(t, _)| t == "Add column").expect("the button").1 + vec2(4.0, 4.0);
        // Nothing ticked: the dialog stays and says why.
        frame(&mut dialog, press(add, true));
        assert!(frame(&mut dialog, press(add, false)).0.is_none());
        assert_eq!(dialog.problems.variables, Some("Tick at least one variable."));

        dialog.chosen[0] = true;
        dialog.group = dialog.groups.iter().position(|g| g.name == "Zone");
        frame(&mut dialog, vec![]);
        let (_, texts) = frame(&mut dialog, vec![]);
        let plan = "Adds 1 column to the data: LnROS_Zn (3 imputed).";
        assert!(texts.iter().any(|(t, _)| t.starts_with(plan)), "{texts:?}");
        let add = texts.iter().find(|(t, _)| t == "Add column").expect("the button").1 + vec2(4.0, 4.0);
        frame(&mut dialog, press(add, true));
        let Some(Answer::AddColumns(columns)) = frame(&mut dialog, press(add, false)).0 else {
            panic!("the columns are the answer");
        };
        let expected = table.impute("Zn", Some("Zone"), Model::Lognormal).unwrap();
        assert_eq!(columns, [("LnROS_Zn".to_string(), expected)]);
    }

    #[test]
    fn many_series_come_in_their_order_and_cancel_stops_them() {
        let choices = Choices {
            packed: true,
            unread: None,
            variables: vec!["Zn".into()],
            group: None,
            use_nondetects: true,
            analysis: Analysis::Ucl(UclOptions::default()),
            focus: Focus::All,
            time: None,
            events: (1.0, 1.0),
            samples: None,
        };
        let begin = |count: usize| {
            let data = table();
            let one = data.series(&Selection { value_columns: vec!["Zn".into()], ..Default::default() });
            let one = one.unwrap().remove(0);
            let series = (0..count).map(|i| (format!("MW-{i}"), Work::One(one.clone()), 0)).collect();
            let source = Source::of_bytes("a.csv".into(), b"");
            start("UCL".into(), series, source, &choices, 6, None, Context::default())
        };
        let results = begin(200).finished.recv().unwrap().expect("not cancelled");
        let names: Vec<String> = results.items.iter().map(|i| i.name.clone()).collect();
        assert_eq!(names, (0..200).map(|i| format!("MW-{i}")).collect::<Vec<_>>());
        assert!(results.items.iter().all(|i| i.outcome.is_ok()));

        let job = begin(50_000);
        job.cancel.store(true, Ordering::Relaxed);
        assert!(job.finished.recv().unwrap().is_none());
        assert!(job.done.load(Ordering::Relaxed) < 25_000);
    }

    #[test]
    fn the_index_goes_variable_by_variable_then_group() {
        let choices = Choices {
            packed: false,
            unread: None,
            variables: vec!["Zn".into(), "Cu".into()],
            group: Some("Zone".into()),
            use_nondetects: true,
            analysis: Analysis::Ucl(UclOptions::default()),
            focus: Focus::All,
            time: None,
            events: (1.0, 1.0),
            samples: None,
        };
        let series = series(&table(), &choices).unwrap();
        let names: Vec<&str> = series.iter().map(|(n, ..)| n.as_str()).collect();
        assert_eq!(names, ["Zn · A", "Zn · B", "Cu · A", "Cu · B"]);
        let nondetects = |w: &Work| match w {
            Work::One(s) => s.observations.iter().filter(|o| o.nondetect).count(),
            _ => panic!("one series per result"),
        };
        assert_eq!(nondetects(&series[0].1), 2);
        assert_eq!(nondetects(&series[2].1), 0);
    }

    #[test]
    fn the_grid_marks_nondetects_and_cells_left_out_as_they_are_computed() {
        let mut table = table();
        for (row, text) in [(1, "<0.5"), (2, "3.2 J"), (3, "1E31")] {
            table.rows[row][0] = Cell::Text(text.into());
        }
        table.rows[5][1] = Cell::Empty;
        let check = DataCheck::new(&table, false);
        assert_eq!((check.left_out, check.notes.len()), (2, 4), "{:?}", check.notes);
        let marks: Vec<Option<Mark>> = (0..7).map(|r| check.mark(&table, r, 0).map(|m| m.0)).collect();
        let (nd, out) = (Some(Mark::Nondetect), Some(Mark::LeftOut));
        assert_eq!(marks, [nd, nd, out, out, nd, nd, None]);
        assert_eq!(check.mark(&table, 0, 1), None, "the flags are not variables");
        assert_eq!(variables(&table)[0].nondetects().as_deref(), Some("5 (1 with <, 4 from D_Zn)"));

        let mut choices = Choices {
            packed: false,
            unread: None,
            variables: vec!["Zn".into()],
            group: None,
            use_nondetects: true,
            analysis: Analysis::Stats { log: false },
            focus: Focus::All,
            time: None,
            events: (1.0, 1.0),
            samples: None,
        };
        let count = |choices: &Choices| match &series(&table, choices).unwrap()[0].1 {
            Work::One(s) => (s.observations.len(), s.observations.iter().filter(|o| o.nondetect).count()),
            _ => panic!("one series"),
        };
        assert_eq!(count(&choices), (9, 5));
        choices.use_nondetects = false;
        assert_eq!(count(&choices), (9, 0));
        let (_, work, ignored) = &series(&table, &choices).unwrap()[0];
        assert_eq!(*ignored, 5);
        let source = Source::of_bytes("a.csv".into(), b"");
        let mut report = choices.analysis.report(work, &source, Focus::All).unwrap();
        warn_ignored(&mut report, *ignored, 9);
        let text = report.sheet.render_text();
        assert!(text.contains("Values: 9 (5 marked ND, used as detected"), "{text}");
        assert!(text.contains("warning: 5 of the 9 values are marked as nondetects in the data"), "{text}");
    }

    #[test]
    fn the_dialog_warns_of_ignored_nondetects_and_of_wells_together() {
        let table = table();
        let mut dialog = ModuleDialog::new(
            0,
            "a.csv",
            &table,
            false,
            false,
            Analysis::Ucl(UclOptions::default()),
            Focus::All,
        );
        assert_eq!(dialog.ignored_note(), None, "nothing chosen yet");
        dialog.chosen[0] = true;
        assert!(
            dialog.ignored_note().unwrap().starts_with("3 of the 11 values of Zn are marked as nondetects.")
        );
        dialog.use_nondetects = true;
        assert_eq!(dialog.ignored_note(), None);

        let wells = |names: [&str; 4]| {
            let dates = ["2024-01-15", "2024-04-15"].iter().cycle();
            let row = |(well, date): (&str, &&str)| {
                vec![Cell::Text(well.into()), Cell::Text(date.to_string()), Cell::Number(1.0)]
            };
            Table {
                columns: vec!["Well".into(), "Date".into(), "TCE".into()],
                rows: names.into_iter().zip(dates).map(row).collect(),
                short_rows: vec![],
            }
        };
        let repeated = |names| {
            let table = wells(names);
            told_apart(&table, "Date", &group_columns(&table))
        };
        assert!(repeated(["A", "A", "B", "B"]));
        assert!(!repeated(["A", "A", "A", "A"]), "duplicates of one well");
        assert!(!repeated(["1a", "2a", "3a", "4a"]), "sample numbers");
    }

    #[test]
    fn full_precision_gives_ten_digits_and_says_so() {
        let choices = Choices {
            packed: false,
            unread: None,
            variables: vec!["Cu".into()],
            group: None,
            use_nondetects: false,
            analysis: Analysis::Stats { log: false },
            focus: Focus::All,
            time: None,
            events: (1.0, 1.0),
            samples: None,
        };
        let series = series(&table(), &choices).unwrap();
        let source = Source::of_bytes("test".into(), b"test");
        let job = start("Stats".into(), series, source, &choices, 10, None, Context::default());
        let results = job.finished.recv().unwrap().expect("not cancelled");
        assert!(results.info.contains(&("numbers", "full precision, 10 significant digits".to_string())));
        let Ok(report) = &results.items[0].outcome else { panic!("a result") };
        let mean = report.sheet.key.iter().find(|f| f.label == "Mean").expect("the mean").value.clone();
        // Cu = 2, 4 ... 24: mean 13, sd 2 x sqrt(13) = 7.211102551 to 10 digits.
        assert_eq!(mean, "13");
        assert!(
            report
                .sheet
                .sections
                .iter()
                .flat_map(|s| &s.rows)
                .flat_map(|r| &r.cells)
                .any(|c| c == "7.211102551")
        );
        assert_eq!(openucl_report::num(2f64.sqrt()), "1.41421", "this thread keeps 6 digits");
    }

    #[test]
    fn anova_takes_all_the_groups_of_a_variable_and_requires_the_group_column() {
        let anova = Analysis::Anova { test: Pick::KruskalWallis };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, anova, Focus::All);
        dialog.chosen[0] = true;
        assert!(dialog.check().is_none());
        assert!(dialog.problems.group.is_some(), "the group column is required");
        dialog.group = Some(0);
        let choices = dialog.check().expect("complete");
        let series = series(&table(), &choices).unwrap();
        assert_eq!(series.len(), 1);
        let Work::Groups(groups) = &series[0].1 else { panic!("the groups of Zn") };
        assert_eq!(groups.len(), 2);
        let source = Source::of_bytes("test".into(), b"test");
        let report = anova.report(&series[0].1, &source, Focus::All).unwrap();
        assert!(report.sheet.key.iter().any(|f| f.label == "Kruskal-Wallis"));
    }

    #[test]
    fn one_sample_tests_check_their_own_fields() {
        let ask = |test: Pick, texts: [&str; 5]| {
            let analysis = Analysis::OneSample { test, options: crate::FIRST_TEST, cs: None };
            let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, analysis, Focus::All);
            dialog.chosen[0] = true;
            dialog.fields = texts.map(String::from).to_vec();
            let read = dialog.check().map(|choices| choices.analysis);
            (read, dialog.problems.fields)
        };
        let (read, _) = ask(Pick::Sign, ["excess", "0.95", "0,5", "3", ""]);
        let Some(Analysis::OneSample { options, cs, .. }) = read else { panic!("P0 is not of this test") };
        assert_eq!((options.difference, options.alternative, cs), (0.5, Alternative::Less, Some(3.0)));
        let (read, problems) = ask(Pick::Sign, ["excess", "0.95", "0", "", ""]);
        assert!(read.is_none() && problems[question::DIFFERENCE].is_some());
        assert!(problems[question::ACTION_LEVEL].is_some() && problems[question::P0].is_none());
        let (read, problems) = ask(Pick::Proportion, ["two", "0.95", "", "3", "1"]);
        assert!(read.is_none() && problems[question::P0].is_some(), "P0 is below 1");
        let (read, _) = ask(Pick::Proportion, ["two", "0.95", "", "3", "0.1"]);
        let source = Source::of_bytes("test".into(), b"test");
        let work = &series(&table(), &{
            let mut dialog =
                ModuleDialog::new(0, "t.xls", &table(), false, true, read.expect("complete"), Focus::All);
            dialog.chosen[0] = true;
            dialog.check().expect("the options are offered again")
        })
        .unwrap()[0]
            .1;
        let report = read.unwrap().report(work, &source, Focus::All).unwrap();
        assert!(report.sheet.key.iter().any(|f| f.label.starts_with("Proportion")), "{:?}", report.sheet.key);
    }

    #[test]
    fn two_samples_say_what_is_missing_and_compare_two_groups() {
        let options = crate::FIRST_TEST;
        let test = Analysis::TwoSample { test: Pick::Wmw, options };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, test, Focus::All);
        assert!(dialog.check().is_none());
        assert_eq!(dialog.problems.samples, Some("Choose sample 1."));
        dialog.two.first = Some(0);
        dialog.two.second = Some(0);
        assert!(dialog.check().is_none());
        assert_eq!(dialog.problems.samples, Some("Choose two different variables."));
        dialog.two = TwoSamples {
            by_group: true,
            variable: Some(0),
            column: Some(0),
            first_group: Some(1),
            second_group: Some(0),
            ..TwoSamples::default()
        };
        let choices = dialog.check().expect("complete");
        assert_eq!(dialog.document_name(), "Test2 · WMW · Zn: B vs A · t.xls");
        let series = series(&table(), &choices).unwrap();
        let Work::Pair(first, second) = &series[0].1 else { panic!("a pair") };
        assert_eq!((first.name.as_str(), first.observations.len()), ("Zn · B", 5));
        assert_eq!((second.name.as_str(), second.observations.len()), ("Zn · A", 6));
        let source = Source::of_bytes("test".into(), b"test");
        let report = test.report(&series[0].1, &source, Focus::All).unwrap();
        assert!(report.sheet.key.iter().any(|f| f.label == "Wilcoxon-Mann-Whitney, Form 1"));
    }

    #[test]
    fn the_trend_reads_the_time_column() {
        let trend = Analysis::Trend { first: First::TheilSen, alpha: 0.05 };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, trend, Focus::All);
        dialog.chosen[0] = true;
        dialog.time = Some(1);
        let choices = dialog.check().expect("complete");
        assert_eq!(choices.time.as_deref(), Some("Cu"));
        let series = series(&table(), &choices).unwrap();
        let Work::One(s) = &series[0].1 else { panic!("one series") };
        assert_eq!((s.times.len(), s.clock), (11, Clock::Numbers));

        // Without it, events: the first and the step are the user's.
        dialog.time = None;
        for (step, clock) in [("1", Clock::Events), ("0,5", Clock::Numbers)] {
            dialog.events = ["2000".into(), step.into()];
            let choices = dialog.check().expect("complete");
            let Work::One(s) = &super::series(&self::table(), &choices).unwrap()[0].1 else {
                panic!("one series")
            };
            assert_eq!((s.times[0], s.clock), (2000.0, clock));
            assert_eq!(s.times[1] - s.times[0], number(step).unwrap());
        }
        for wrong in ["0", "-1", "x", ""] {
            dialog.events[1] = wrong.into();
            assert!(dialog.check().is_none(), "{wrong}");
        }
    }

    #[test]
    fn the_background_job_returns_one_item_per_series_and_counts_them() {
        let choices = Choices {
            packed: false,
            unread: None,
            variables: vec!["Zn".into(), "Cu".into()],
            group: Some("Zone".into()),
            use_nondetects: true,
            analysis: Analysis::Btv(BtvOptions::default()),
            focus: Focus::Gamma,
            time: None,
            events: (1.0, 1.0),
            samples: None,
        };
        let series = series(&table(), &choices).unwrap();
        let source = Source::of_bytes("test".into(), b"test");
        let job = start("BTV · test".into(), series, source, &choices, 6, None, Context::default());
        let results = job.finished.recv().unwrap().expect("not cancelled");
        assert_eq!(results.items.len(), 4);
        assert_eq!(results.module, "Background values (BTVs) · gamma");
        assert!(results.info.contains(&("future observations", "1".to_string())));
        assert_eq!(job.done.load(Ordering::Relaxed), job.total);
        assert_eq!(results.info[0], ("input", "test (sha256 9f86d081...)".to_string()));
    }

    #[test]
    fn options_accept_a_decimal_comma_and_refuse_nonsense() {
        let ucl = Analysis::Ucl(UclOptions::default());
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, ucl, Focus::All);
        assert!(dialog.check().is_none(), "no variable ticked");
        dialog.chosen[0] = true;
        dialog.fields[0] = "0,9".into();
        assert!(matches!(dialog.check().map(|c| c.analysis), Some(Analysis::Ucl(o)) if o.cc == 0.9));
        for wrong in ["1", "0.3", "abc", ""] {
            dialog.fields[0] = wrong.into();
            assert!(dialog.check().is_none(), "{wrong}");
            assert!(dialog.problems.fields[0].is_some());
        }
        dialog.fields[0] = "0.95".into();
        dialog.fields[1] = "50".into();
        assert!(dialog.check().is_none());
        assert!(dialog.problems.fields[1].is_some() && dialog.problems.fields[0].is_none());
    }

    #[test]
    fn the_btv_options_are_coverage_and_future_observations() {
        let btv = Analysis::Btv(BtvOptions::default());
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, btv, Focus::Gamma);
        dialog.chosen[0] = true;
        assert_eq!(dialog.fields, ["0.95", "0.95", "1"]);
        assert_eq!(dialog.document_name(), "BTV · Gamma · Zn · t.xls");
        dialog.fields[1] = "0,9".into();
        let read = dialog.check().map(|c| c.analysis);
        assert!(matches!(read, Some(Analysis::Btv(o)) if o.coverage == 0.9 && o.future_k == 1));
        for wrong in ["0", "1.5", "two"] {
            dialog.fields[2] = wrong.into();
            assert!(dialog.check().is_none(), "{wrong}");
        }
    }

    #[test]
    fn statistics_goodness_of_fit_and_outliers_offer_their_own_options() {
        let stats = Analysis::Stats { log: true };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, false, stats, Focus::All);
        dialog.chosen[0] = true;
        assert!(dialog.fields.is_empty());
        assert_eq!(dialog.document_name(), "Stats · Log · Zn · t.xls");
        assert!(matches!(dialog.check().map(|c| c.analysis), Some(Analysis::Stats { log: true })));

        let gof = Analysis::Gof { alpha: 0.05, nondetects: Nondetects::Hidden, censored: false };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, gof, Focus::Gamma);
        dialog.chosen[0] = true;
        assert_eq!(dialog.fields, ["0.95"]);
        dialog.fields[0] = "0.90".into();
        assert!(
            matches!(dialog.check().map(|c| c.analysis), Some(Analysis::Gof { alpha, .. }) if alpha == 0.1)
        );

        let outliers = Analysis::Outliers { max: 1, half_dl: true };
        let mut dialog = ModuleDialog::new(0, "t.xls", &table(), false, true, outliers, Focus::All);
        dialog.chosen[0] = true;
        assert_eq!(dialog.document_name(), "Outliers · DL/2 · Zn · t.xls");
        for wrong in ["0", "11", "two"] {
            dialog.fields[0] = wrong.into();
            assert!(dialog.check().is_none(), "{wrong}");
            assert!(dialog.problems.fields[0].is_some());
        }
        dialog.fields[0] = "4".into();
        let read = dialog.check().map(|c| c.analysis);
        assert!(matches!(read, Some(Analysis::Outliers { max: 4, half_dl: true })));
    }
}
