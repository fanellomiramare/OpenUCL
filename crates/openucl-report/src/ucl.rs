//! UCL sheet: every UCL of a series and the one suggested by the ProUCL 5.2 flowcharts.

use openucl_core::decision::{Candidates, Distribution, LOGNORMAL_ALPHA, Method, NORMAL_ALPHA, recommend};
use openucl_core::format::significant;
use openucl_core::gamma::GammaGof;
use openucl_core::gof::{
    Conclusion, Lilliefors, ProUclShapiroWilk, SHAPIRO_WILK_MAX_N, ShapiroWilk, normality, tabulated_alpha,
};
use openucl_core::land;
use openucl_core::lognormal::{Mvue, hall_bootstrap};
use openucl_core::sample::{mean, standard_deviation};
use openucl_core::ucl::{Bootstrap, GammaLimits, GammaUcls, Ucls, chebyshev};
use openucl_core::ucl_nd::NdUcls;
use openucl_data::Series;

use crate::sheet::{Fact, Section, Sheet, Tone};
use crate::{
    Focus, Report, Source, cell, detect_cells, identification, nondetect_percent, nondetects, num, p_value,
    percent, series_header, yes_no,
};

#[rustfmt::skip]
pub const HEADER: [&str; 18] = [
    "point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd", "km_mean", "km_sd",
    "gof", "recommended_method", "recommended_ucl", "ucl_student_t", "ucl_gamma_adjusted", "ucl_km_t",
];

/// The levels ProUCL prints of the Chebyshev limits, whatever the confidence asked for.
const CHEBYSHEV_LEVELS: [f64; 4] = [0.90, 0.95, 0.975, 0.99];

#[derive(Debug, Clone, Copy)]
pub struct UclOptions {
    pub cc: f64,
    pub bootstrap: Bootstrap,
}

impl Default for UclOptions {
    fn default() -> Self {
        Self { cc: 0.95, bootstrap: Bootstrap::default() }
    }
}

/// One line of the UCL tables: its distribution (None: every sheet), the flowchart method it
/// belongs to, name, value, reference.
type AddUcl<'a> = &'a mut dyn FnMut(Option<Focus>, Option<Method>, &str, f64, &str);

const NORMAL: Option<Focus> = Some(Focus::Normal);
const GAMMA: Option<Focus> = Some(Focus::Gamma);
const LOGNORMAL: Option<Focus> = Some(Focus::Lognormal);
const NONPARAMETRIC: Option<Focus> = Some(Focus::Nonparametric);

/// The error is the reason why the series has no sheet. With a `focus` other than All the
/// sheet keeps the methods of that distribution, as the ProUCL menu of the same name.
pub fn report(s: &Series, source: &Source, options: UclOptions, focus: Focus) -> Result<Report, String> {
    let UclOptions { cc, bootstrap } = options;
    let alpha = 1.0 - cc;
    let detects = s.detects();
    let n = s.observations.len();
    let has_nd = nondetects(s) > 0;
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let mut warnings = Vec::new();

    // With nondetects a constant detected part only drops its own UCLs: KM still works.
    let full = match Ucls::compute(&detects, cc, bootstrap) {
        Ok(u) => Some(u),
        Err(e) if has_nd => {
            warnings.push(format!("detected-data UCLs: {e}"));
            None
        }
        Err(e) => return Err(e.to_string()),
    };
    let nd = has_nd.then(|| NdUcls::compute(&s.observations, cc, bootstrap)).transpose();
    let nd = nd.unwrap_or_else(|e| {
        warnings.push(format!("ND UCLs: {e}"));
        None
    });
    let positive = full.is_some() && detects.iter().all(|v| *v > 0.0);
    let logs: Option<Vec<f64>> = positive.then(|| detects.iter().map(|v| v.ln()).collect());
    let log_fit = logs.as_ref().map(|x| (mean(x), standard_deviation(x))).filter(|(_, sd)| *sd > 0.0);
    let land = log_fit.filter(|_| detects.len() >= 4).and_then(|(mean_log, sd_log)| {
        match land::critical_h(detects.len(), sd_log, cc) {
            Ok(h) => Some((h, land::h_ucl(mean_log, sd_log, detects.len(), h))),
            Err(e) => {
                warnings.push(format!("Land H-UCL: {e}"));
                None
            }
        }
    });

    let distribution = Distribution::evaluate(&detects);
    let candidates = Candidates { full: full.as_ref(), h_ucl: land.map(|l| l.1), nd: nd.as_ref() };
    let choice = recommend(cc, n, has_nd, &distribution, &candidates);
    // Plan 1.2: what ProUCL 5.2 would suggest, when its Shapiro-Wilk changes the choice.
    let proucl = Distribution::evaluate_as_proucl(&detects);
    let other = (proucl.normal != distribution.normal || proucl.lognormal != distribution.lognormal)
        .then(|| recommend(cc, n, has_nd, &proucl, &candidates))
        .filter(|other| other.suggestions != choice.suggestions);
    let add =
        |section: &mut Section, family, method: Option<Method>, name: &str, value: f64, reference: &str| {
            if focus.shows(family) {
                let suggested = choice.suggestions.iter().any(|(m, _)| Some(*m) == method);
                section.row_if_suggested(suggested, [name, &num(value), reference]);
            }
        };

    let title = match focus {
        Focus::All => format!("UCL / EPC ESTIMATION ({}% confidence)", percent(cc)),
        _ => format!("UCL / EPC ESTIMATION, {} ({}% confidence)", focus.label().to_uppercase(), percent(cc)),
    };
    let used = format!("bootstrap runs = {}, seed = {}", bootstrap.runs, bootstrap.seed);
    let mut sheet =
        Sheet::new(&title, vec![("input", source.to_string()), series_header(s), ("options", used)]);

    let section = sheet.section("summary statistics", &["statistic", "value"]);
    section.row(["mean (detected)", &num(mean(&detects))]);
    match &full {
        Some(u) => {
            section.row(["sd (detected)", &num(u.sd)]);
            section.row(["skewness k3-hat", &num(u.skewness)]);
        }
        None => section.note(
            "all detected values are identical: the UCLs of the detected data are not defined; the \
             nondetect-aware UCLs below are computed on the full data set.",
        ),
    }
    if let Some((_, sd_log)) = log_fit {
        section.row(["sd of ln(detected)", &num(sd_log)]);
    }

    let columns = ["test", "statistic", "critical / p", "conclusion"];
    let section = sheet.section("goodness of fit (detected observations)", &columns);
    let fits = full.as_ref().map(|_| goodness_of_fit(section, &detects, alpha, focus));
    let gamma_tested = fits.is_some_and(|f| f.gamma.is_some());
    if full.is_none() {
        section.note("all detected values are identical: goodness-of-fit tests are not defined.");
    }

    let gamma = full.as_ref().and_then(|u| u.gamma).filter(|_| gamma_tested);
    if let Some(g) = gamma.filter(|_| focus.shows(GAMMA)) {
        let section = sheet.section("gamma parameters (MLE on detected data)", &["parameter", "value"]);
        let level = significant(alpha, 2);
        section.row(["k-hat (MLE)", &num(g.fit.k_hat)]);
        section.row(["k-star (bias corrected)", &num(g.fit.k_star)]);
        section.row(["theta-hat (MLE)", &num(g.fit.theta_hat)]);
        section.row(["theta-star (bias corrected)", &num(g.fit.theta_star)]);
        section.row([&format!("chi-square ({level})"), &num(g.limits.chi2_approximate)]);
        match g.limits.adjusted {
            Some(a) => {
                section.row([&format!("adjusted significance beta ({level})"), &num(a.beta)]);
                section.row(["adjusted chi-square (beta)", &num(a.chi2)]);
            }
            None => section.note(format!(
                "adjusted gamma UCL not available at {}% confidence with n = {}: the level beta is tabulated \
                 for 90%, 95% and 99%, and is zero at 99% up to n = 5 (TG section 2.4, table 2-2).",
                percent(cc),
                detects.len()
            )),
        }
    }

    if let Some(u) = &full {
        let columns = ["method", "UCL", "reference"];
        let section = sheet.section(format!("ucls / epcs ({}% confidence)", percent(cc)), &columns);
        let mut row = |family, method, name: &str, value, reference: &str| {
            add(section, family, method, name, value, reference)
        };
        row(NORMAL, Some(Method::StudentT), "Student's t", u.student_t, "TG eq. 2-32");
        row(NORMAL, None, "modified-t (Johnson)", u.modified_t, "TG eq. 2-37");
        row(NONPARAMETRIC, None, "jackknife", u.student_t, "equals the t-UCL for a mean");
        row(NONPARAMETRIC, None, "CLT", u.clt, "TG eq. 2-40");
        row(NORMAL, None, "adjusted CLT (Chen)", u.adjusted_clt, "TG eq. 2-42");
        let reference = "TG eq. 2-46; not recommended by ProUCL 5.2";
        row(NONPARAMETRIC, None, "Chebyshev (mean, sd)", u.chebyshev, reference);
        for level in CHEBYSHEV_LEVELS.into_iter().filter(|level| percent(*level) != percent(cc)) {
            let name = format!("{}% Chebyshev (mean, sd)", percent(level));
            let se = u.sd / (detects.len() as f64).sqrt();
            row(NONPARAMETRIC, None, &name, chebyshev(u.mean, se, level), reference);
        }
        if let Some(limits) = gamma.map(|g| g.limits) {
            let reference = "TG eq. 2-34 (use when n>=50)";
            row(GAMMA, Some(Method::ApproximateGamma), "gamma approximate", limits.approximate, reference);
            if let Some(a) = limits.adjusted {
                let reference = "TG eq. 2-35 (use when n<50)";
                row(GAMMA, Some(Method::AdjustedGamma), "gamma adjusted", a.ucl, reference);
            }
        }
        row(NONPARAMETRIC, None, "standard bootstrap", u.standard_bootstrap, "TG eq. 2-56");
        row(NONPARAMETRIC, None, "percentile bootstrap", u.percentile_bootstrap, "TG eq. 2-57");
        row(NONPARAMETRIC, None, "BCA bootstrap", u.bca_bootstrap, "TG eq. 2-58..2-61");
        row(NONPARAMETRIC, None, "bootstrap-t", u.bootstrap_t, "TG eq. 2-62");
        let hall = hall_bootstrap(&detects, cc, bootstrap).unwrap_or(f64::NAN);
        row(NONPARAMETRIC, None, "Hall's bootstrap", hall, "TG eq. 2-63..2-64");
        match log_fit.and_then(|(m, sd)| Mvue::new(m, sd, detects.len()).ok()) {
            None if focus.shows(LOGNORMAL) => section.note(
                "lognormal methods (MVUE, Chebyshev-MVUE, H-UCL) not applicable: non-positive detected values.",
            ),
            None => {}
            Some(_) if !focus.shows(LOGNORMAL) => {}
            Some(mvue) => {
                row(LOGNORMAL, None, "MVUE mean (lognormal)", mvue.mean, "TG eq. 2-14 (Finney/Bradu-Mundlak)");
                row(LOGNORMAL, None, "MVUE sd (lognormal)", mvue.sd, "TG eq. 2-15");
                row(LOGNORMAL, None, "MVUE SE (lognormal)", mvue.se, "TG eq. 2-16 (SE of the MVUE mean)");
                let columns = ["confidence", "UCL", "reference"];
                let section = sheet.section("chebyshev on mvue (lognormal, historical)", &columns);
                for level in CHEBYSHEV_LEVELS {
                    let name = format!("{}% Chebyshev (MVUE)", percent(level));
                    let reference = "TG eq. 2-47 (MVUE mean + SE); not recommended by ProUCL 5.2";
                    section.row([&name, &num(mvue.chebyshev_ucl(level)), reference]);
                }
                let section = sheet.section("land h-ucl (lognormal)", &["quantity", "value", "reference"]);
                let (h, h_ucl) = land.unwrap_or((f64::NAN, f64::NAN));
                let reference = "exact (Land 1975; polar integration of the conditional t)";
                section.row([&format!("Land H factor ({}%)", percent(cc)), &num(h), reference]);
                let name = format!("{}% Land H-UCL", percent(cc));
                add(section, LOGNORMAL, Some(Method::HUcl), &name, h_ucl, "TG eq. 2-36");
            }
        }
    }

    let fact = |label: &str, value: String, detail: String, tone| Fact::new(label, value, detail, tone);
    let suggested = |label: &str| match choice.suggestions.first() {
        Some((method, value)) => fact(label, num(*value), method.label().into(), Tone::Suggested),
        None => fact(label, "none".into(), String::new(), Tone::Suggested),
    };
    let mut key = vec![values_fact(s)];
    match focus {
        Focus::All | Focus::Nonparametric => {
            let holds = |b: bool| if b { "fits" } else { "no" };
            let fits = format!(
                "normal {}, gamma {}, lognormal {}",
                holds(distribution.normal),
                holds(distribution.gamma),
                holds(distribution.lognormal)
            );
            key.push(fact("Distribution of the detects", choice.branch.label().into(), fits, Tone::Plain));
        }
        _ => {
            let (fit, failed) = fit_fact(focus, fits.as_ref(), alpha);
            key.push(fit);
            let (method, value) = focus_ucl(focus, n, full.as_ref(), gamma, land, nd.as_ref());
            let label = format!("{} {}% UCL", focus.label(), percent(cc));
            let detail = if value.is_some() { method } else { "not available for these data" };
            key.push(fact(&label, num(value), detail.into(), Tone::Plain));
            if failed {
                let name = focus.label().to_lowercase();
                let method = choice.suggestions.first().map_or("none", |(m, _)| m.label());
                sheet.warning = Some(format!(
                    "The detects do not look {name}: these {name} UCLs may not be reliable. All... compares \
                     every method and suggests {method}."
                ));
            }
        }
    }
    if focus == Focus::All {
        key.push(suggested(&format!("Suggested {}% UCL", percent(cc))));
        sheet.why = Some(choice.rationale.clone());
    } else {
        key.push(suggested("Suggested by All..."));
    }
    if let Some(other) = &other {
        let (value, detail) = match other.suggestions.first() {
            Some((method, value)) => {
                let label = method.label();
                let ucl = if label.contains("UCL") { label.to_string() } else { format!("{label} UCL") };
                (num(*value), ucl)
            }
            None => ("No UCL".to_string(), "the flowcharts give none".to_string()),
        };
        key.push(Fact::new("ProUCL 5.2 suggests", value, detail, Tone::Notice));
        sheet.notice = Some(proucl_notice(&distribution, &proucl));
    }
    sheet.key = key;

    if focus == Focus::All {
        let section = sheet.section("recommendation", &["recommended UCL", "rationale"]);
        if choice.suggestions.is_empty() {
            section.row(["none", &choice.rationale]);
        }
        for (i, (method, value)) in choice.suggestions.iter().enumerate() {
            let ucl = format!("{} UCL = {}", method.label(), num(*value));
            if i == 0 {
                section.row([&ucl, &choice.rationale]);
            } else {
                section.row([&format!("or {ucl}"), "alternative suggested by the same flowchart branch"]);
            }
        }
        let mut note = format!(
            "decision GOF on the detected data at the flowchart levels (TG Appendix C): normal at 0.01 {}, gamma \
             at 0.05 {}, lognormal at 0.10 {}; n = {n}",
            yes_no(distribution.normal),
            yes_no(distribution.gamma),
            yes_no(distribution.lognormal)
        );
        if let Some(fit) = distribution.fit {
            note += &format!(", k-hat = {}, k* = {}", num(fit.k_hat), num(fit.k_star));
        }
        if let Some(sd_log) = distribution.sd_log {
            note += &format!(", sd(log) = {}", num(sd_log));
        }
        section.note(note + ".");
    }

    if let Some(u) = &nd {
        let section = sheet.section("ucls accounting for nondetects", &["method", "UCL", "reference"]);
        nondetect_rows(u, n, cc, &mut |family, method, name, value, reference| {
            add(section, family, method, name, value, reference)
        });
        if focus == Focus::All {
            section.note(
                "ProUCL 5.2 decision logic with NDs (TG Appendix C): normal detects -> KM (t); gamma -> KM/GROS \
                 gamma UCLs by k* and n (Figure C-4); lognormal -> KM H-UCL or KM (t)/KM BCA (Figure C-5); \
                 otherwise KM (t). DL/2-based UCLs are not recommended (TG section 4.2.3).",
            );
        }
    }
    // A sheet of one distribution drops the sections left without its methods.
    sheet.sections.retain(|section| !section.rows.is_empty() || !section.notes.is_empty());

    let mut cells = identification(s);
    cells.extend(detect_cells(&detects));
    cells.extend([cell(nd.as_ref().map(|u| u.km.mean)), cell(nd.as_ref().map(|u| u.km.sd))]);
    let first = choice.suggestions.first();
    cells.extend([choice.branch.label(), first.map_or("", |(m, _)| m.label())].map(String::from));
    let adjusted = full.as_ref().and_then(|u| u.gamma).and_then(|g| g.limits.adjusted);
    cells.extend([
        cell(first.map(|(_, v)| *v)),
        cell(full.as_ref().map(|u| u.student_t)),
        cell(adjusted.map(|a| a.ucl)),
        cell(nd.as_ref().map(|u| u.km_t)),
    ]);
    Ok(Report { sheet, cells, warnings })
}

/// The conclusions of the goodness-of-fit tests; None where a test is not defined.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Fits {
    pub normal: Option<Conclusion>,
    pub lognormal: Option<Conclusion>,
    pub gamma: Option<Conclusion>,
}

impl Fits {
    pub(crate) fn of(&self, focus: Focus) -> Option<Conclusion> {
        match focus {
            Focus::Normal => self.normal,
            Focus::Gamma => self.gamma,
            Focus::Lognormal => self.lognormal,
            Focus::All | Focus::Nonparametric => None,
        }
    }
}

/// The tests at the level asked by the user, all computed; the rows shown are those of `focus`.
pub(crate) fn goodness_of_fit(section: &mut Section, detects: &[f64], alpha: f64, focus: Focus) -> Fits {
    let logs: Option<Vec<f64>> =
        detects.iter().all(|v| *v > 0.0).then(|| detects.iter().map(|v| v.ln()).collect());
    let mut hidden = Section::default();
    let normal =
        normal_rows(if focus.shows(NORMAL) { &mut *section } else { &mut hidden }, detects, alpha, "");
    let lognormal = logs.as_ref().map(|x| {
        normal_rows(if focus.shows(LOGNORMAL) { &mut *section } else { &mut hidden }, x, alpha, "lognormal ")
    });
    let level = gamma_level(alpha);
    let gamma = GammaGof::compute(detects).ok().and_then(|g| {
        let (a2, d) = (g.a2_critical(level).ok()?, g.d_critical(level).ok()?);
        if focus.shows(GAMMA) {
            section.row(["Gamma A-D (SSI 2002)", &format!("A2 = {}", num(g.a2)), &num(a2), pass(g.a2 <= a2)]);
            section.row(["Gamma K-S (SSI 2002)", &format!("D = {}", num(g.d)), &num(d), pass(g.d <= d)]);
        }
        g.conclusion(level).ok()
    });
    let mut parts = Vec::new();
    if focus.shows(NORMAL) {
        parts.push(format!("normal {}", normal.map_or("not defined", conclusion_text)));
    }
    if focus.shows(LOGNORMAL) {
        let text = match lognormal {
            None => "not applicable (non-positive values)",
            Some(conclusion) => conclusion.map_or("not defined", conclusion_text),
        };
        parts.push(format!("lognormal {text}"));
    }
    if focus.shows(GAMMA) {
        parts.push(format!("gamma {}", gamma.map_or("not applicable", conclusion_text)));
    }
    if !parts.is_empty() {
        let approximate =
            if focus.shows(GAMMA) { " (one passing test of two = approximate, ProUCL 5.2)" } else { "" };
        section.note(format!("at alpha {}: {}{approximate}.", significant(alpha, 2), parts.join("; ")));
    }
    if focus.shows(NORMAL) || focus.shows(LOGNORMAL) {
        section.note(
            "rows \"as ProUCL 5.2\" repeat ProUCL's own Shapiro-Wilk (1965 table up to n = 50, AS 181 above), \
             for comparison only: OpenUCL concludes with AS R94.",
        );
    }
    let tabulated = tabulated_alpha(alpha);
    if (focus.shows(NORMAL) || focus.shows(LOGNORMAL)) && (tabulated - alpha).abs() > 1e-9 {
        section.note(format!(
            "Lilliefors critical values at the tabulated level {} (factors exist for 0.01/0.05/0.10/0.20).",
            significant(tabulated, 2)
        ));
    }
    if focus.shows(GAMMA) && gamma.is_some() && (level - alpha).abs() > 1e-9 {
        section.note(format!(
            "gamma critical values at the tabulated level {} (TG Appendix A: 0.10/0.05/0.01).",
            significant(level, 2)
        ));
    }
    Fits { normal, lognormal: lognormal.flatten(), gamma }
}

/// How the detects fit the distribution of `focus`, and whether they fail it.
pub(crate) fn fit_fact(focus: Focus, fits: Option<&Fits>, alpha: f64) -> (Fact, bool) {
    let label = format!("{} fit of the detects", focus.label());
    let detail = format!("goodness of fit at alpha {}", significant(alpha, 2));
    let (value, tone) = match fits.and_then(|f| f.of(focus)) {
        Some(Conclusion::Pass) => ("Fits", Tone::Plain),
        Some(Conclusion::Approximate) => ("Approximately", Tone::Plain),
        Some(Conclusion::Fail) => ("Does not fit", Tone::Failed),
        None => ("Not tested", Tone::Plain),
    };
    (Fact::new(label, value, detail, tone), tone == Tone::Failed)
}

/// "97 detected, 20 ND (17%)"
pub(crate) fn values_fact(s: &Series) -> Fact {
    let (n, nd) = (s.observations.len(), nondetects(s));
    let left_out = if s.left_out > 0 { format!("; {} left out", s.left_out) } else { String::new() };
    let values = if nd == 0 {
        format!("all detected{left_out}")
    } else {
        format!("{} detected, {nd} ND ({}%){left_out}", n - nd, nondetect_percent(s))
    };
    Fact::new("Values", n.to_string(), values, Tone::Plain)
}

/// The UCL of one distribution, as the flowcharts pick it within that distribution.
fn focus_ucl(
    focus: Focus,
    n: usize,
    full: Option<&Ucls>,
    gamma: Option<GammaUcls>,
    land: Option<(f64, f64)>,
    nd: Option<&NdUcls>,
) -> (&'static str, Option<f64>) {
    // TG section 2.4: the adjusted gamma UCL below 50 values, the approximate one from 50.
    let by_size = |limits: GammaLimits, adjusted: &'static str, approximate: &'static str| match limits
        .adjusted
        .filter(|_| n < 50)
    {
        Some(a) => (adjusted, Some(a.ucl)),
        None => (approximate, Some(limits.approximate)),
    };
    match (focus, nd) {
        (Focus::Normal, Some(u)) => ("KM (t)", Some(u.km_t)),
        (Focus::Normal, None) => ("Student's t", full.map(|u| u.student_t)),
        (Focus::Gamma, Some(u)) => match u.km_gamma {
            Some(g) => by_size(g.limits, "KM gamma adjusted", "KM gamma approximate"),
            None => ("KM gamma", None),
        },
        (Focus::Gamma, None) => match gamma {
            Some(g) => by_size(g.limits, "gamma adjusted", "gamma approximate"),
            None => ("gamma", None),
        },
        (Focus::Lognormal, Some(u)) => ("KM H-UCL", u.km_lognormal.map(|l| l.h_ucl)),
        (Focus::Lognormal, None) => ("Land H-UCL", land.map(|l| l.1)),
        (Focus::All | Focus::Nonparametric, _) => ("", None),
    }
}

/// Why ProUCL 5.2 would suggest another UCL: the fits its Shapiro-Wilk changes.
fn proucl_notice(ours: &Distribution, proucl: &Distribution) -> String {
    let mut parts = Vec::new();
    for (name, level, a, b) in [
        ("normal", NORMAL_ALPHA, ours.normal, proucl.normal),
        ("lognormal", LOGNORMAL_ALPHA, ours.lognormal, proucl.lognormal),
    ] {
        if a != b {
            let (yes, no) = if b { ("ProUCL", "OpenUCL") } else { ("OpenUCL", "ProUCL") };
            parts.push(format!("{yes} finds the detects {name} at {}, {no} does not", significant(level, 2)));
        }
    }
    format!(
        "{}. ProUCL 5.2 uses the Shapiro-Wilk weights and critical values of 1965 (AS 181 above n = 50); \
         OpenUCL uses Royston's 1995 algorithm (AS R94), as R does. See docs/differences-from-proucl.md.",
        capitalized(&parts.join("; "))
    )
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn normal_rows(section: &mut Section, x: &[f64], alpha: f64, prefix: &str) -> Option<Conclusion> {
    let name = format!("{prefix}Shapiro-Wilk (AS R94)");
    if x.len() > SHAPIRO_WILK_MAX_N {
        section.row([&name, "-", "-", "not performed for n > 2000 (ProUCL, TG 2.2.1.2)"]);
    } else if let Ok(sw) = ShapiroWilk::compute(x) {
        let passes = pass(sw.w >= sw.critical_value(alpha));
        section.row([&name, &format!("W = {}", num(sw.w)), &format!("p = {}", p_value(sw.p_value)), passes]);
    }
    if let Ok(lf) = Lilliefors::compute(x) {
        let critical = lf.critical_value(alpha);
        let name = format!("{prefix}Lilliefors K-S");
        section.row([&name, &format!("D = {}", num(lf.d)), &num(critical), pass(lf.d <= critical)]);
    }
    if let Ok(sw) = ProUclShapiroWilk::compute(x) {
        let table = if sw.n <= 50 { "1965 table" } else { "AS 181" };
        let name = format!("{prefix}Shapiro-Wilk as ProUCL 5.2 ({table})");
        let critical = match (sw.p_value, sw.critical_value(alpha)) {
            (Some(p), _) => format!("p = {}", p_value(p)),
            (None, Some(c)) => num(c),
            (None, None) => "-".into(),
        };
        let outcome = match sw.passes(alpha) {
            Some(true) => "pass (ProUCL)",
            Some(false) => "fail (ProUCL)",
            None => "no table column at this alpha",
        };
        section.row([&name, &format!("W = {}", num(sw.w)), &critical, outcome]);
    }
    normality(x, alpha).ok()
}

fn nondetect_rows(u: &NdUcls, n: usize, cc: f64, row: AddUcl) {
    row(None, Some(Method::KmT), "KM (t)", u.km_t, "KM mean + t * SE (TG eq. 4-1..4-2)");
    row(None, None, "KM (z)", u.km_z, "KM mean + z * SE");
    let reference = "TG eq. 2-46 on KM estimates; not recommended by ProUCL 5.2";
    row(None, None, "KM (Chebyshev)", u.km_chebyshev, reference);
    for level in CHEBYSHEV_LEVELS.into_iter().filter(|level| percent(*level) != percent(cc)) {
        let name = format!("{}% KM (Chebyshev)", percent(level));
        row(None, None, &name, chebyshev(u.km.mean, u.km.se, level), reference);
    }
    row(None, None, "KM percentile bootstrap", u.km_percentile_bootstrap, "bootstrap of observation pairs");
    row(None, Some(Method::KmBca), "KM BCA bootstrap", u.km_bca_bootstrap, "TG eq. 2-58..2-61 on KM means");
    let reference = "TG 4.7 bootstrap-t on KM mean/SE";
    row(None, Some(Method::KmBootstrapT), "KM bootstrap-t", u.km_bootstrap_t, reference);
    if let Some(g) = u.km_gamma {
        let (k_star, nu_star) = (num(g.k_star), num(2.0 * n as f64 * g.k_star));
        let reference = format!(
            "KM mean^2 / KM variance (TG 4.6.2); bias-corrected k-star = {k_star}, nu-star = {nu_star}"
        );
        row(GAMMA, None, "k-hat (KM)", g.k_hat, &reference);
        let reference = "TG eq. 2-34 on KM estimates (use when n>=50)";
        row(GAMMA, Some(Method::KmApproximateGamma), "KM gamma approximate", g.limits.approximate, reference);
        if let Some(a) = g.limits.adjusted {
            let reference = "TG eq. 2-35 on KM estimates (use when n<50)";
            row(GAMMA, Some(Method::KmAdjustedGamma), "KM gamma adjusted", a.ucl, reference);
        }
    }
    if let Some(l) = u.km_lognormal {
        let (mean, sd, h) = (num(l.mean_log), num(l.sd_log), num(l.h));
        let reference = format!("TG eq. 2-36 on KM of ln(x): mean {mean}, sd {sd}, H exact {h}");
        row(LOGNORMAL, Some(Method::KmHUcl), "KM H-UCL", l.h_ucl, &reference);
    }
    if let Some(l) = &u.lros {
        row(LOGNORMAL, None, "LROS (t)", l.student_t, "t-UCL on LROS-imputed data set");
        let reference = "percentile bootstrap on LROS data";
        row(LOGNORMAL, None, "LROS percentile bootstrap", l.percentile_bootstrap, reference);
    }
    if let Some(g) = &u.gros {
        row(GAMMA, None, "GROS (t)", g.student_t, "t-UCL on GROS-imputed data set");
        if let Some(limits) = g.gamma.map(|g| g.limits) {
            let reference = "TG eq. 2-34 on GROS data (use when n>=50)";
            row(
                GAMMA,
                Some(Method::GrosApproximateGamma),
                "GROS gamma approximate",
                limits.approximate,
                reference,
            );
            if let Some(a) = limits.adjusted {
                let reference = "TG eq. 2-35 on GROS data (use when n<50)";
                row(GAMMA, Some(Method::GrosAdjustedGamma), "GROS gamma adjusted", a.ucl, reference);
            }
        }
    }
}

/// The tabulated level of the gamma tests nearest to `alpha`, as in ProUCL.
pub fn gamma_level(alpha: f64) -> f64 {
    if alpha <= 0.02 {
        0.01
    } else if alpha <= 0.075 {
        0.05
    } else {
        0.10
    }
}

fn pass(b: bool) -> &'static str {
    if b { "pass" } else { "fail" }
}

fn conclusion_text(c: Conclusion) -> &'static str {
    match c {
        Conclusion::Pass => "yes",
        Conclusion::Approximate => "approximate (one of two tests)",
        Conclusion::Fail => "no",
    }
}
