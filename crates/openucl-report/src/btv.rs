//! Background threshold value sheet: percentiles, prediction, tolerance and simultaneous limits.

use openucl_core::btv::{Btv, BtvOptions, Limits, NdBtv};
use openucl_core::censored::KaplanMeier;
use openucl_data::Series;

use crate::listing::limits_above_detects;
use crate::sheet::{Fact, Sheet, Tone};
use crate::ucl::{fit_fact, goodness_of_fit, values_fact};
use crate::{
    Focus, Report, Source, cell, detect_cells, identification, nondetects, num, percent, series_header,
};

#[rustfmt::skip]
pub const HEADER: [&str; 16] = [
    "point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd", "km_mean", "km_sd",
    "upl1_normal", "utl_normal", "usl_normal", "utl_nonparam_cc",
];

const D2MAX: &str = "Singh (1993) max-MD critical, closed form (Grubbs 1950)";

const NORMAL: Option<Focus> = Some(Focus::Normal);
const GAMMA: Option<Focus> = Some(Focus::Gamma);
const LOGNORMAL: Option<Focus> = Some(Focus::Lognormal);
const NONPARAMETRIC: Option<Focus> = Some(Focus::Nonparametric);

/// The error is the reason why the series has no sheet. With a `focus` other than All the
/// sheet keeps the limits of that distribution, as the ProUCL menu of the same name.
pub fn report(s: &Series, source: &Source, options: BtvOptions, focus: Focus) -> Result<Report, String> {
    let detects = s.detects();
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let (cc, coverage, k) = (percent(options.cc), percent(options.coverage), options.future_k);
    let title = match focus {
        Focus::All => format!("BACKGROUND THRESHOLD VALUES ({cc}% confidence, {coverage}% coverage)"),
        _ => format!(
            "BACKGROUND THRESHOLD VALUES, {} ({cc}% confidence, {coverage}% coverage)",
            focus.label().to_uppercase()
        ),
    };
    let used = format!("future k = {k} (Bonferroni UPLk)");
    let mut sheet =
        Sheet::new(&title, vec![("input", source.to_string()), series_header(s), ("options", used)]);
    let alpha = 1.0 - options.cc;
    let columns = ["test", "statistic", "critical / p", "conclusion"];
    let section = sheet.section("goodness of fit (detected observations)", &columns);
    let fits = goodness_of_fit(section, &detects, alpha, focus);
    let utl = format!("UTL{cc}-{coverage}");
    let mut cells = identification(s);
    cells.extend(detect_cells(&detects));
    let mut key = vec![values_fact(s)];
    if focus == Focus::All {
        let fitting: Vec<&str> =
            [("normal", fits.normal), ("gamma", fits.gamma), ("lognormal", fits.lognormal)]
                .into_iter()
                .filter(|(_, c)| c.is_some_and(|c| c != openucl_core::gof::Conclusion::Fail))
                .map(|(name, _)| name)
                .collect();
        let value = if fitting.is_empty() { "none".to_string() } else { fitting.join(", ") };
        let detail = format!("detects, alpha {}", openucl_core::format::significant(alpha, 2));
        key.push(Fact::new("Distributions that fit", value, detail, Tone::Plain));
    } else if focus != Focus::Nonparametric {
        let (fit, failed) = fit_fact(focus, Some(&fits), alpha);
        key.push(fit);
        if failed {
            let name = focus.label().to_lowercase();
            sheet.warning = Some(format!(
                "The detects do not look {name}: these {name} limits may not be reliable. The goodness of fit \
                 and All... show the other distributions."
            ));
        }
    }
    // With nondetects, limits from the detects alone would ignore part of the sample.
    if nondetects(s) > 0 {
        let b = NdBtv::compute(&s.observations, options).map_err(|e| format!("BTV-ND: {e}"))?;
        nd_sections(&mut sheet, &b, k, &utl, &coverage, focus, limits_above_detects(s));
        let p = &b.parametric;
        let np = &b.nonparametric;
        let limits = match focus {
            Focus::Normal => Some(p.normal),
            Focus::Gamma => p.wilson_hilferty,
            Focus::Lognormal => p.lognormal,
            Focus::All | Focus::Nonparametric => None,
        };
        let reliable =
            |v: f64| if v <= b.max_dl { "at or below the largest DL: not reliable" } else { "all values" };
        key.extend(focus_limits(focus, &utl, limits, (np.utl, np.upl), reliable(np.utl), "Kaplan-Meier"));
        sheet.key = key;
        sheet.sections.retain(|section| !section.rows.is_empty() || !section.notes.is_empty());
        let km = KaplanMeier::compute(&s.observations).ok();
        cells.extend([cell(km.map(|k| k.mean)), cell(km.map(|k| k.sd))]);
        cells.extend([p.normal.upl, p.normal.utl, p.normal.usl, b.nonparametric.utl_achieved_cc].map(cell));
        return Ok(Report { sheet, cells, warnings: Vec::new() });
    }
    let b = Btv::compute(&detects, options).map_err(|e| e.to_string())?;
    let p = &b.parametric;
    let np = &b.nonparametric;
    let limits = match focus {
        Focus::Normal => Some(p.normal),
        Focus::Gamma => p.wilson_hilferty,
        Focus::Lognormal => p.lognormal,
        Focus::All | Focus::Nonparametric => None,
    };
    let order = format!("order r = {}, achieved CC = {}", np.utl_order, num(np.utl_achieved_cc));
    let method = if focus == Focus::Gamma { "Wilson-Hilferty" } else { "detects" };
    key.extend(focus_limits(focus, &utl, limits, (np.utl, np.upl), &order, method));
    sheet.key = key;
    // The limits of the scales that need positive values, when they are defined.
    let scales = |pick: fn(&Limits) -> f64, references: [&'static str; 3]| {
        let limits = [
            ("lognormal", LOGNORMAL, p.lognormal),
            ("gamma WH", GAMMA, p.wilson_hilferty),
            ("gamma HW", GAMMA, p.hawkins_wixley),
        ];
        let rows = limits.into_iter().zip(references).filter(move |((_, family, _), _)| focus.shows(*family));
        rows.filter_map(move |((name, _, limits), reference)| Some((name, num(pick(&limits?)), reference)))
    };
    let keep = |family| focus.shows(family);

    let section = sheet.section("upper percentiles", &["percentile", "value", "reference"]);
    let reference = "order 1 + p(n-1), as Excel (TG section 3.3.1)";
    if keep(NONPARAMETRIC) {
        section.row([&format!("{coverage}% nonparametric"), &num(np.percentile), reference]);
    }
    if keep(NORMAL) {
        section.row(["normal", &num(p.normal.percentile), "TG eq. 3-2"]);
    }
    if let Some(l) = p.lognormal.filter(|_| keep(LOGNORMAL)) {
        section.row(["lognormal", &num(l.percentile), "TG eq. 3-3"]);
    }
    if let Some(g) = p.gamma_percentile.filter(|_| keep(GAMMA)) {
        section.row(["gamma", &num(g), "TG eq. 3-5 with the bias-corrected k-star"]);
    }

    let section = sheet.section("upper prediction limits", &["limit", "value", "reference"]);
    if keep(NORMAL) {
        section.row(["UPL1 normal", &num(p.normal.upl), "TG eq. 3-13"]);
        section.row([&format!("UPL{k} normal (Bonferroni)"), &num(p.upl_k), "TG eq. 3-18"]);
        let reference = "t(1-a) * s * sqrt(1/k + 1/n)";
        section.row([&format!("UPL{k} mean of k, normal"), &num(p.upl_k_mean), reference]);
    }
    let references = ["TG eq. 3-14", "TG eq. 3-15 (cube-root scale)", "TG eq. 3-16 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.upl, references) {
        section.row([&format!("UPL1 {name}"), &value, reference]);
    }
    if keep(NONPARAMETRIC) {
        section.row(["UPL1 nonparametric", &num(np.upl), "TG eq. 3-17"]);
        section.row(["UPL1 Chebyshev", &num(p.upl_chebyshev), "TG section 3.5.4.1; conservative"]);
    }

    let section = sheet.section("upper tolerance limits", &["limit", "value", "reference"]);
    if keep(NORMAL) || keep(LOGNORMAL) {
        let reference = "exact noncentral-t (computed, not tabled)";
        section.row(["tolerance factor K", &num(b.factors.utl), reference]);
    }
    if keep(NORMAL) {
        section.row([&format!("{utl} normal"), &num(p.normal.utl), "TG eq. 3-6"]);
    }
    let references =
        ["TG eq. 3-7", "TG section 3.4.3 (cube-root scale)", "TG section 3.4.3 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.utl, references) {
        section.row([&format!("{utl} {name}"), &value, reference]);
    }
    if keep(NONPARAMETRIC) {
        let achieved = format!("achieved CC = {} (TG eq. 3-11, binomial coverage)", num(np.utl_achieved_cc));
        section.row([&format!("UTL nonparametric (order r = {})", np.utl_order), &num(np.utl), &achieved]);
    }

    let section = sheet.section("upper simultaneous limits", &["limit", "value", "reference"]);
    if focus != Focus::Nonparametric {
        section.row(["d2max (for USL)", &num(b.factors.usl), D2MAX]);
    }
    if keep(NORMAL) {
        section.row(["USL normal", &num(p.normal.usl), "TG eq. 3-20"]);
    }
    let references =
        ["TG eq. 3-21", "TG section 3.6 (cube-root scale)", "TG section 3.6 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.usl, references) {
        section.row([&format!("USL {name}"), &value, reference]);
    }
    if keep(NONPARAMETRIC) {
        let reference = "TG section 3.6; use only on outlier-free single populations";
        section.row(["USL nonparametric (max)", &num(np.usl), reference]);
    }
    sheet.sections.retain(|section| !section.rows.is_empty() || !section.notes.is_empty());

    cells.extend([String::new(), String::new()]);
    cells.extend([p.normal.upl, p.normal.utl, p.normal.usl, np.utl_achieved_cc].map(cell));
    Ok(Report { sheet, cells, warnings: Vec::new() })
}

/// The UTL and UPL1 of one distribution for the key results; the nonparametric ones from
/// `nonparametric` (UTL, UPL), with `detail` under them.
fn focus_limits(
    focus: Focus,
    utl: &str,
    limits: Option<Limits>,
    nonparametric: (f64, f64),
    detail: &str,
    method: &str,
) -> Vec<Fact> {
    let name = focus.label().to_lowercase();
    match (focus, limits) {
        (Focus::All, _) => Vec::new(),
        (Focus::Nonparametric, _) => vec![
            Fact::new(format!("{utl} nonparametric"), num(nonparametric.0), detail, Tone::Plain),
            Fact::new("UPL1 nonparametric", num(nonparametric.1), detail, Tone::Plain),
        ],
        (_, Some(l)) => vec![
            Fact::new(format!("{utl} {name}"), num(l.utl), method, Tone::Plain),
            Fact::new(format!("UPL1 {name}"), num(l.upl), method, Tone::Plain),
        ],
        (_, None) => {
            vec![Fact::new(format!("{utl} {name}"), "-", "not available for these data", Tone::Plain)]
        }
    }
}

/// KM limits (TG §5.3) and order statistics of all values, nondetects at their DL (TG §5.3.5).
fn nd_sections(
    sheet: &mut Sheet,
    b: &NdBtv,
    k: usize,
    utl: &str,
    coverage: &str,
    focus: Focus,
    above: Option<String>,
) {
    let p = &b.parametric;
    let columns = ["limit", "value", "reference"];
    let section = sheet.section("btvs accounting for nondetects (KM estimates)", &columns);
    section.row(["KM mean", &num(p.mean), "TG eq. 4-1"]);
    section.row(["KM sd", &num(p.sd), "TG eq. 4-3"]);
    section.row(["percentile normal-KM", &num(p.normal.percentile), "TG eq. 5-3"]);
    section.row(["UPL1 normal-KM", &num(p.normal.upl), "TG eq. 5-1"]);
    section.row([&format!("UPL{k} normal-KM (Bonferroni)"), &num(p.upl_k), "TG 3.5.5 on KM estimates"]);
    let reference = "t(1-a) * KM sd * sqrt(1/k + 1/n)";
    section.row([&format!("UPL{k} mean of k, normal-KM"), &num(p.upl_k_mean), reference]);
    section.row(["UPL1 Chebyshev-KM", &num(p.upl_chebyshev), "TG eq. 5-2; conservative"]);
    section.row([&format!("{utl} normal-KM"), &num(p.normal.utl), "TG eq. 5-4"]);
    section.row([&format!("d2max (for USL, n = {})", b.n), &num(b.factors.usl), D2MAX]);
    section.row(["USL normal-KM", &num(p.normal.usl), "TG 5.3.4.1"]);
    if let Some(g) = p.gamma_percentile.filter(|_| focus.shows(GAMMA)) {
        let reference = "TG 5.3.2.3, chi-square quantile";
        section.row(["percentile gamma-KM (chi-square)", &num(g), reference]);
    }
    let scales = [
        ("lognormal-KM", LOGNORMAL, p.lognormal, "logged data"),
        ("gamma WH-KM", GAMMA, p.wilson_hilferty, "cube-root scale"),
        ("gamma HW-KM", GAMMA, p.hawkins_wixley, "fourth-root scale"),
    ];
    for (name, family, limits, scale) in scales {
        let Some(l) = limits.filter(|_| focus.shows(family)) else { continue };
        section.row([&format!("percentile {name}"), &num(l.percentile), &format!("TG 5.3.2 ({scale})")]);
        section.row([&format!("UPL1 {name}"), &num(l.upl), &format!("TG 5.3.1 ({scale})")]);
        section.row([&format!("{utl} {name}"), &num(l.utl), &format!("TG 5.3.3 ({scale})")]);
        section.row([&format!("USL {name}"), &num(l.usl), &format!("TG 5.3.4 ({scale})")]);
    }
    if let Some(note) = above {
        section.note(note);
    }
    if focus.shows(LOGNORMAL) || focus.shows(GAMMA) {
        section.note(
            "KM on transformed scale: detects and NDs (at their DL) are all transformed before the KM (TG 5.3).",
        );
    }
    if !focus.shows(NONPARAMETRIC) {
        return;
    }

    let np = &b.nonparametric;
    let title = format!("nonparametric limits (all {} values, nondetects at their DL)", b.n);
    let section = sheet.section(&title, &columns);
    // A limit at or below the largest DL may be a detection limit, not a measured value.
    let check = |value: f64, reference: &str| {
        if value <= b.max_dl {
            format!("{reference}; at or below the largest DL ({}): not reliable", num(b.max_dl))
        } else {
            reference.to_string()
        }
    };
    let reference = "order 1 + p(n-1), as Excel (TG section 3.3.1)";
    section.row([&format!("{coverage}% percentile"), &num(np.percentile), &check(np.percentile, reference)]);
    section.row(["UPL1", &num(np.upl), &check(np.upl, "TG eq. 3-17")]);
    let achieved = format!("achieved CC = {} (TG eq. 3-11, binomial coverage)", num(np.utl_achieved_cc));
    section.row([&format!("UTL (order r = {})", np.utl_order), &num(np.utl), &check(np.utl, &achieved)]);
    let reference = "TG 5.3.4.4; use only on outlier-free single populations";
    section.row(["USL (max)", &num(np.usl), &check(np.usl, reference)]);
}
