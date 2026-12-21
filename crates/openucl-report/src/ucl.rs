//! UCL sheet: every UCL of a series and the one suggested by the ProUCL 5.2 flowcharts.

use openucl_core::decision::{Candidates, Distribution, Method, recommend};
use openucl_core::format::significant;
use openucl_core::gamma::GammaGof;
use openucl_core::gof::{
    Conclusion, Lilliefors, SHAPIRO_WILK_MAX_N, ShapiroWilk, normality, tabulated_alpha,
};
use openucl_core::land;
use openucl_core::lognormal::{Mvue, hall_bootstrap};
use openucl_core::sample::{mean, standard_deviation};
use openucl_core::ucl::{Bootstrap, Ucls};
use openucl_core::ucl_nd::NdUcls;
use openucl_data::Series;

use crate::sheet::{Fact, Section, Sheet};
use crate::{
    Report, Source, cell, detect_cells, identification, nondetect_percent, nondetects, num, p_value, percent,
    series_header, yes_no,
};

#[rustfmt::skip]
pub const HEADER: [&str; 18] = [
    "point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd", "km_mean", "km_sd",
    "gof", "recommended_method", "recommended_ucl", "ucl_student_t", "ucl_gamma_adjusted", "ucl_km_t",
];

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

/// One line of the UCL tables: the flowchart method it belongs to, name, value, reference.
type AddUcl<'a> = &'a mut dyn FnMut(Option<Method>, &str, f64, &str);

/// The error is the reason why the series has no sheet.
pub fn report(s: &Series, source: &Source, options: UclOptions) -> Result<Report, String> {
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
    let add = |section: &mut Section, method: Option<Method>, name: &str, value: f64, reference: &str| {
        let suggested = choice.suggestions.iter().any(|(m, _)| Some(*m) == method);
        section.row_if_suggested(suggested, [name, &num(value), reference]);
    };

    let title = format!("UCL / EPC ESTIMATION ({}% confidence)", percent(cc));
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
    let gamma_tested = full.is_some() && goodness_of_fit(section, &detects, logs.as_deref(), alpha);
    if full.is_none() {
        section.note("all detected values are identical: goodness-of-fit tests are not defined.");
    }

    let gamma = full.as_ref().and_then(|u| u.gamma).filter(|_| gamma_tested);
    if let Some(g) = gamma {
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
        let mut row =
            |method, name: &str, value, reference: &str| add(section, method, name, value, reference);
        row(Some(Method::StudentT), "Student's t", u.student_t, "TG eq. 2-32");
        row(None, "modified-t (Johnson)", u.modified_t, "TG eq. 2-37");
        row(None, "jackknife", u.student_t, "equals the t-UCL for a mean");
        row(None, "CLT", u.clt, "TG eq. 2-40");
        row(None, "adjusted CLT (Chen)", u.adjusted_clt, "TG eq. 2-42");
        row(None, "Chebyshev (mean, sd)", u.chebyshev, "TG eq. 2-46; not recommended by ProUCL 5.2");
        if let Some(limits) = gamma.map(|g| g.limits) {
            let reference = "TG eq. 2-34 (use when n>=50)";
            row(Some(Method::ApproximateGamma), "gamma approximate", limits.approximate, reference);
            if let Some(a) = limits.adjusted {
                row(Some(Method::AdjustedGamma), "gamma adjusted", a.ucl, "TG eq. 2-35 (use when n<50)");
            }
        }
        row(None, "standard bootstrap", u.standard_bootstrap, "TG eq. 2-56");
        row(None, "percentile bootstrap", u.percentile_bootstrap, "TG eq. 2-57");
        row(None, "BCA bootstrap", u.bca_bootstrap, "TG eq. 2-58..2-61");
        row(None, "bootstrap-t", u.bootstrap_t, "TG eq. 2-62");
        let hall = hall_bootstrap(&detects, cc, bootstrap).unwrap_or(f64::NAN);
        row(None, "Hall's bootstrap", hall, "TG eq. 2-63..2-64");
        match log_fit.and_then(|(m, sd)| Mvue::new(m, sd, detects.len()).ok()) {
            None => section.note(
                "lognormal methods (MVUE, Chebyshev-MVUE, H-UCL) not applicable: non-positive detected values.",
            ),
            Some(mvue) => {
                row(None, "MVUE mean (lognormal)", mvue.mean, "TG eq. 2-14 (Finney/Bradu-Mundlak)");
                row(None, "MVUE sd (lognormal)", mvue.sd, "TG eq. 2-15");
                row(None, "MVUE SE (lognormal)", mvue.se, "TG eq. 2-16 (SE of the MVUE mean)");
                let columns = ["confidence", "UCL", "reference"];
                let section = sheet.section("chebyshev on mvue (lognormal, historical)", &columns);
                for level in [0.90, 0.95, 0.975, 0.99] {
                    let name = format!("{}% Chebyshev (MVUE)", percent(level));
                    let reference = "TG eq. 2-47 (MVUE mean + SE); not recommended by ProUCL 5.2";
                    section.row([&name, &num(mvue.chebyshev_ucl(level)), reference]);
                }
                let section = sheet.section("land h-ucl (lognormal)", &["quantity", "value", "reference"]);
                let (h, h_ucl) = land.unwrap_or((f64::NAN, f64::NAN));
                let reference = "exact (Land 1975; polar integration of the conditional t)";
                section.row([&format!("Land H factor ({}%)", percent(cc)), &num(h), reference]);
                let name = format!("{}% Land H-UCL", percent(cc));
                add(section, Some(Method::HUcl), &name, h_ucl, "TG eq. 2-36");
            }
        }
    }

    let (nd_count, detected) = (n - detects.len(), detects.len());
    let values = if nd_count == 0 {
        "all detected".to_string()
    } else {
        format!("{detected} detected, {nd_count} ND ({}%)", nondetect_percent(s))
    };
    let holds = |b: bool| if b { "fits" } else { "no" };
    let fits = format!(
        "normal {}, gamma {}, lognormal {}",
        holds(distribution.normal),
        holds(distribution.gamma),
        holds(distribution.lognormal)
    );
    let fact = |label: &str, value: String, detail: String, suggested| Fact {
        label: label.into(),
        value,
        detail,
        suggested,
    };
    sheet.key = vec![
        fact("Values", n.to_string(), values, false),
        fact("Distribution of the detects", choice.branch.label().to_string(), fits, false),
        match choice.suggestions.first() {
            Some((method, value)) => {
                fact(&format!("Suggested {}% UCL", percent(cc)), num(*value), method.label().into(), true)
            }
            None => fact(&format!("Suggested {}% UCL", percent(cc)), "none".into(), String::new(), true),
        },
    ];
    sheet.why = Some(choice.rationale.clone());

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

    if let Some(u) = &nd {
        let section = sheet.section("ucls accounting for nondetects", &["method", "UCL", "reference"]);
        nondetect_rows(u, n, &mut |method, name, value, reference| {
            add(section, method, name, value, reference)
        });
        section.note(
            "ProUCL 5.2 decision logic with NDs (TG Appendix C): normal detects -> KM (t); gamma -> KM/GROS \
             gamma UCLs by k* and n (Figure C-4); lognormal -> KM H-UCL or KM (t)/KM BCA (Figure C-5); \
             otherwise KM (t). DL/2-based UCLs are not recommended (TG section 4.2.3).",
        );
    }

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

/// The tests at the level asked by the user; true when the gamma ones could be run.
fn goodness_of_fit(section: &mut Section, detects: &[f64], logs: Option<&[f64]>, alpha: f64) -> bool {
    let normal = normal_rows(section, detects, alpha, "");
    let lognormal = logs.map(|x| normal_rows(section, x, alpha, "lognormal "));
    let level = gamma_level(alpha);
    let gamma = GammaGof::compute(detects).ok().and_then(|g| {
        let (a2, d) = (g.a2_critical(level).ok()?, g.d_critical(level).ok()?);
        section.row(["Gamma A-D (SSI 2002)", &format!("A2 = {}", num(g.a2)), &num(a2), pass(g.a2 <= a2)]);
        section.row(["Gamma K-S (SSI 2002)", &format!("D = {}", num(g.d)), &num(d), pass(g.d <= d)]);
        g.conclusion(level).ok()
    });
    section.note(format!(
        "at alpha {}: normal {normal}; lognormal {}; gamma {} (one passing test of two = approximate, ProUCL 5.2).",
        significant(alpha, 2),
        lognormal.unwrap_or("not applicable (non-positive values)"),
        gamma.map_or("not applicable", conclusion_text)
    ));
    let tabulated = tabulated_alpha(alpha);
    if (tabulated - alpha).abs() > 1e-9 {
        section.note(format!(
            "Lilliefors critical values at the tabulated level {} (factors exist for 0.01/0.05/0.10/0.20).",
            significant(tabulated, 2)
        ));
    }
    if gamma.is_some() && (level - alpha).abs() > 1e-9 {
        section.note(format!(
            "gamma critical values at the tabulated level {} (TG Appendix A: 0.10/0.05/0.01).",
            significant(level, 2)
        ));
    }
    gamma.is_some()
}

fn normal_rows(section: &mut Section, x: &[f64], alpha: f64, prefix: &str) -> &'static str {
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
    normality(x, alpha).map_or("not defined", conclusion_text)
}

fn nondetect_rows(u: &NdUcls, n: usize, row: AddUcl) {
    row(Some(Method::KmT), "KM (t)", u.km_t, "KM mean + t * SE (TG eq. 4-1..4-2)");
    row(None, "KM (z)", u.km_z, "KM mean + z * SE");
    let reference = "TG eq. 2-46 on KM estimates; not recommended by ProUCL 5.2";
    row(None, "KM (Chebyshev)", u.km_chebyshev, reference);
    row(None, "KM percentile bootstrap", u.km_percentile_bootstrap, "bootstrap of observation pairs");
    row(Some(Method::KmBca), "KM BCA bootstrap", u.km_bca_bootstrap, "TG eq. 2-58..2-61 on KM means");
    let reference = "TG 4.7 bootstrap-t on KM mean/SE";
    row(Some(Method::KmBootstrapT), "KM bootstrap-t", u.km_bootstrap_t, reference);
    if let Some(g) = u.km_gamma {
        let (k_star, nu_star) = (num(g.k_star), num(2.0 * n as f64 * g.k_star));
        let reference = format!(
            "KM mean^2 / KM variance (TG 4.6.2); bias-corrected k-star = {k_star}, nu-star = {nu_star}"
        );
        row(None, "k-hat (KM)", g.k_hat, &reference);
        let reference = "TG eq. 2-34 on KM estimates (use when n>=50)";
        row(Some(Method::KmApproximateGamma), "KM gamma approximate", g.limits.approximate, reference);
        if let Some(a) = g.limits.adjusted {
            let reference = "TG eq. 2-35 on KM estimates (use when n<50)";
            row(Some(Method::KmAdjustedGamma), "KM gamma adjusted", a.ucl, reference);
        }
    }
    if let Some(l) = u.km_lognormal {
        let (mean, sd, h) = (num(l.mean_log), num(l.sd_log), num(l.h));
        let reference = format!("TG eq. 2-36 on KM of ln(x): mean {mean}, sd {sd}, H exact {h}");
        row(Some(Method::KmHUcl), "KM H-UCL", l.h_ucl, &reference);
    }
    if let Some(l) = &u.lros {
        row(None, "LROS (t)", l.student_t, "t-UCL on LROS-imputed data set");
        let reference = "percentile bootstrap on LROS data";
        row(None, "LROS percentile bootstrap", l.percentile_bootstrap, reference);
    }
    if let Some(g) = &u.gros {
        row(None, "GROS (t)", g.student_t, "t-UCL on GROS-imputed data set");
        if let Some(limits) = g.gamma.map(|g| g.limits) {
            let reference = "TG eq. 2-34 on GROS data (use when n>=50)";
            row(Some(Method::GrosApproximateGamma), "GROS gamma approximate", limits.approximate, reference);
            if let Some(a) = limits.adjusted {
                let reference = "TG eq. 2-35 on GROS data (use when n<50)";
                row(Some(Method::GrosAdjustedGamma), "GROS gamma adjusted", a.ucl, reference);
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
