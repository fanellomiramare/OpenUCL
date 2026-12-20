//! Background threshold value sheet: percentiles, prediction, tolerance and simultaneous limits.

use openucl_core::btv::{Btv, BtvOptions, Limits, NdBtv};
use openucl_core::censored::KaplanMeier;
use openucl_data::Series;

use crate::sheet::Sheet;
use crate::{Report, Source, cell, detect_cells, identification, nondetects, num, percent, series_header};

#[rustfmt::skip]
pub const HEADER: [&str; 16] = [
    "point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd", "km_mean", "km_sd",
    "upl1_normal", "utl_normal", "usl_normal", "utl_nonparam_cc",
];

/// The error is the reason why the series has no sheet.
pub fn report(s: &Series, source: &Source, options: BtvOptions) -> Result<Report, String> {
    let detects = s.detects();
    if detects.len() < 3 {
        return Err("fewer than 3 detects".into());
    }
    let b = Btv::compute(&detects, options).map_err(|e| e.to_string())?;
    let mut warnings = Vec::new();
    let (cc, coverage, k) = (percent(options.cc), percent(options.coverage), options.future_k);

    let title = format!("BACKGROUND THRESHOLD VALUES ({cc}% confidence, {coverage}% coverage)");
    let used = format!("future k = {k} (Bonferroni UPLk)");
    let mut sheet =
        Sheet::new(&title, vec![("input", source.to_string()), series_header(s), ("options", used)]);
    let p = &b.parametric;
    // The limits of the scales that need positive values, when they are defined.
    let scales = |pick: fn(&Limits) -> f64, references: [&'static str; 3]| {
        let limits =
            [("lognormal", p.lognormal), ("gamma WH", p.wilson_hilferty), ("gamma HW", p.hawkins_wixley)];
        let rows = limits.into_iter().zip(references);
        rows.filter_map(move |((name, limits), reference)| Some((name, num(pick(&limits?)), reference)))
    };

    let section = sheet.section("upper percentiles", &["percentile", "value", "reference"]);
    let reference = "order 1 + p(n-1), as Excel and ProUCL (TG section 3.3.1)";
    section.row([&format!("{coverage}% nonparametric"), &num(b.nonparametric.percentile), reference]);
    section.row(["normal", &num(p.normal.percentile), "TG eq. 3-2"]);
    if let Some(l) = p.lognormal {
        section.row(["lognormal", &num(l.percentile), "TG eq. 3-3"]);
    }
    if let Some(g) = p.gamma_percentile {
        section.row(["gamma", &num(g), "TG eq. 3-5 with the bias-corrected k-star"]);
    }

    let section = sheet.section("upper prediction limits", &["limit", "value", "reference"]);
    section.row(["UPL1 normal", &num(p.normal.upl), "TG eq. 3-13"]);
    section.row([&format!("UPL{k} normal (Bonferroni)"), &num(p.upl_k), "TG eq. 3-18"]);
    section.row([&format!("UPL{k} mean of k, normal"), &num(p.upl_k_mean), "t(1-a) * s * sqrt(1/k + 1/n)"]);
    let references = ["TG eq. 3-14", "TG eq. 3-15 (cube-root scale)", "TG eq. 3-16 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.upl, references) {
        section.row([&format!("UPL1 {name}"), &value, reference]);
    }
    section.row(["UPL1 nonparametric", &num(b.nonparametric.upl), "TG eq. 3-17"]);
    section.row(["UPL1 Chebyshev", &num(p.upl_chebyshev), "TG section 3.5.4.1; conservative"]);

    let section = sheet.section("upper tolerance limits", &["limit", "value", "reference"]);
    let utl = format!("UTL{cc}-{coverage}");
    section.row(["tolerance factor K", &num(b.factors.utl), "exact noncentral-t (computed, not tabled)"]);
    section.row([&format!("{utl} normal"), &num(p.normal.utl), "TG eq. 3-6"]);
    let references =
        ["TG eq. 3-7", "TG section 3.4.3 (cube-root scale)", "TG section 3.4.3 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.utl, references) {
        section.row([&format!("{utl} {name}"), &value, reference]);
    }
    let np = &b.nonparametric;
    let achieved = format!("achieved CC = {} (TG eq. 3-11, binomial coverage)", num(np.utl_achieved_cc));
    section.row([&format!("UTL nonparametric (order r = {})", np.utl_order), &num(np.utl), &achieved]);

    const D2MAX: &str = "Singh (1993) max-MD critical, closed form (Grubbs 1950)";
    let section = sheet.section("upper simultaneous limits", &["limit", "value", "reference"]);
    section.row(["d2max (for USL)", &num(b.factors.usl), D2MAX]);
    section.row(["USL normal", &num(p.normal.usl), "TG eq. 3-20"]);
    let references =
        ["TG eq. 3-21", "TG section 3.6 (cube-root scale)", "TG section 3.6 (fourth-root scale)"];
    for (name, value, reference) in scales(|l| l.usl, references) {
        section.row([&format!("USL {name}"), &value, reference]);
    }
    let reference = "TG section 3.6; use only on outlier-free single populations";
    section.row(["USL nonparametric (max)", &num(np.usl), reference]);

    let has_nd = nondetects(s) > 0;
    let nd = has_nd.then(|| NdBtv::compute(&s.observations, options)).transpose().unwrap_or_else(|e| {
        warnings.push(format!("BTV-ND: {e}"));
        None
    });
    if let Some(b) = &nd {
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
        if let Some(g) = p.gamma_percentile {
            let reference = "TG 5.3.2.3, chi-square quantile (what ProUCL prints)";
            section.row(["percentile gamma-KM (chi-square)", &num(g), reference]);
        }
        let scales = [
            ("lognormal-KM", p.lognormal, "logged data"),
            ("gamma WH-KM", p.wilson_hilferty, "cube-root scale"),
            ("gamma HW-KM", p.hawkins_wixley, "fourth-root scale"),
        ];
        for (name, limits, scale) in scales {
            let Some(l) = limits else { continue };
            section.row([&format!("percentile {name}"), &num(l.percentile), &format!("TG 5.3.2 ({scale})")]);
            section.row([&format!("UPL1 {name}"), &num(l.upl), &format!("TG 5.3.1 ({scale})")]);
            section.row([&format!("{utl} {name}"), &num(l.utl), &format!("TG 5.3.3 ({scale})")]);
            section.row([&format!("USL {name}"), &num(l.usl), &format!("TG 5.3.4 ({scale})")]);
        }
        let reference = "TG 5.3.4.4; use only on outlier-free single populations";
        section.row(["USL nonparametric (max)", &num(b.usl_nonparametric), reference]);
        section.note(
            "KM on transformed scale: detects and NDs (at their DL) are all transformed before the KM (TG 5.3).",
        );
    }

    let km = has_nd.then(|| KaplanMeier::compute(&s.observations).ok()).flatten();
    let mut cells = identification(s);
    cells.extend(detect_cells(&detects));
    cells.extend([cell(km.map(|k| k.mean)), cell(km.map(|k| k.sd))]);
    cells.extend([p.normal.upl, p.normal.utl, p.normal.usl, np.utl_achieved_cc].map(cell));
    Ok(Report { sheet, cells, warnings })
}
