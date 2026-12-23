//! Tables with one row per series: descriptive statistics, goodness of fit, estimates with
//! nondetects. The row is both what is shown and the row of the summary.

use openucl_core::censored::{KaplanMeier, Ros};
use openucl_core::gamma::{GammaGof, GammaMle};
use openucl_core::gof::{Conclusion, Lilliefors, SHAPIRO_WILK_MAX_N, ShapiroWilk, normality};
use openucl_core::sample::{mean, standard_deviation};
use openucl_data::Series;

use crate::{cell, detect_cells, identification, nondetects};

/// Cells of the row, then its warnings.
pub type Line = (Vec<String>, Vec<String>);

#[rustfmt::skip]
pub const SUMMARY_HEADER: [&str; 10] =
    ["point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd"];
#[rustfmt::skip]
pub const GOF_HEADER: [&str; 11] = [
    "point", "parameter", "n", "nd", "nd_pct", "sw_w", "sw_p", "sw_w_crit", "lilliefors_d", "d_crit",
    "conclusion",
];
#[rustfmt::skip]
pub const GAMMA_GOF_HEADER: [&str; 12] = [
    "point", "parameter", "n", "nd", "nd_pct", "k_hat", "theta", "ad_a2", "ad_crit", "ks_d", "ks_crit",
    "conclusion",
];
#[rustfmt::skip]
pub const NONDETECT_HEADER: [&str; 15] = [
    "point", "parameter", "n", "nd", "nd_pct", "det_mean", "det_sd", "dl2_mean", "km_mean", "km_se", "km_sd",
    "lros_mean", "lros_sd", "gros_mean", "gros_sd",
];

/// Descriptive statistics of the detects.
pub fn summary(s: &Series) -> Line {
    let detects = s.detects();
    let mut cells = identification(s);
    if !detects.is_empty() {
        cells.extend(detect_cells(&detects));
    }
    (cells, vec![])
}

/// Shapiro-Wilk and Lilliefors on the detects, or on their logarithms.
pub fn gof(s: &Series, alpha: f64, lognormal: bool) -> Line {
    let mut values = s.detects();
    let mut warnings = Vec::new();
    let mut cells = identification(s);
    if lognormal {
        let before = values.len();
        values = values.into_iter().filter(|v| *v > 0.0).map(f64::ln).collect();
        if values.len() < before {
            let left_out = before - values.len();
            warnings.push(format!("{left_out} non-positive values excluded from lognormal GOF"));
        }
    }
    let conclusion = match normality(&values, alpha) {
        Ok(conclusion) => conclusion,
        Err(e) => {
            warnings.push(format!("GOF not computed: {e}"));
            return (cells, warnings);
        }
    };
    if values.len() > SHAPIRO_WILK_MAX_N {
        warnings.push(format!("Shapiro-Wilk not performed for n > {SHAPIRO_WILK_MAX_N}"));
    }
    let sw = ShapiroWilk::compute(&values).ok().filter(|_| values.len() <= SHAPIRO_WILK_MAX_N);
    let lf = Lilliefors::compute(&values).ok();
    cells.extend([
        cell(sw.map(|t| t.w)),
        cell(sw.map(|t| t.p_value)),
        cell(sw.map(|t| t.critical_value(alpha))),
        cell(lf.map(|t| t.d)),
        cell(lf.map(|t| t.critical_value(alpha))),
        conclusion_text(conclusion, if lognormal { "lognormal" } else { "normal" }),
    ]);
    (cells, warnings)
}

/// Anderson-Darling and Kolmogorov-Smirnov for the gamma; `alpha` is 0.10, 0.05 or 0.01.
pub fn gamma_gof(s: &Series, alpha: f64) -> Line {
    let detects = s.detects();
    let mut cells = identification(s);
    let tests = || -> openucl_core::Result<[String; 7]> {
        let (fit, g) = (GammaMle::fit(&detects)?, GammaGof::compute(&detects)?);
        let (a2, d) = (g.a2_critical(alpha)?, g.d_critical(alpha)?);
        let [k, theta, a2_stat, a2, d_stat, d] = [fit.k_hat, fit.theta_hat, g.a2, a2, g.d, d].map(cell);
        Ok([k, theta, a2_stat, a2, d_stat, d, conclusion_text(g.conclusion(alpha)?, "gamma")])
    };
    match tests() {
        Ok(results) => {
            cells.extend(results);
            (cells, vec![])
        }
        Err(e) => (cells, vec![format!("gamma GOF not computed: {e}")]),
    }
}

/// The limits of GROS depend on its arbitrary floor when some nondetects are on it.
pub(crate) fn raised_by_gros(raised: usize, nondetects: usize) -> Option<String> {
    (raised > 0).then(|| {
        format!(
            "GROS: {raised} of the {nondetects} nondetects raised to the minimum, 1% of their detection \
             limit: prefer KM or LROS"
        )
    })
}

/// Such a nondetect says nothing on where its value lies among the detects.
pub(crate) fn limits_above_detects(s: &Series) -> Option<String> {
    let largest = s.detects().into_iter().reduce(f64::max)?;
    let above = s.observations.iter().filter(|o| o.nondetect && o.value > largest).count();
    let have = if above == 1 { "has" } else { "have" };
    (above > 0).then(|| {
        format!(
            "{above} of the {} nondetects {have} a detection limit above every detected value: no effect on \
             the Kaplan-Meier mean and sd, but counted in n = {}",
            nondetects(s),
            s.observations.len()
        )
    })
}

/// Mean and sd by DL/2 substitution, Kaplan-Meier, LROS and GROS.
pub fn nondetect_estimates(s: &Series) -> Line {
    let detects = s.detects();
    let mut warnings = Vec::new();
    let mut cells = identification(s);
    if s.observations.is_empty() {
        return (cells, vec!["no observations".into()]);
    }
    let half: Vec<f64> =
        s.observations.iter().map(|o| if o.nondetect { o.value / 2.0 } else { o.value }).collect();
    let km = KaplanMeier::compute(&s.observations).map_err(|e| warnings.push(format!("KM: {e}"))).ok();
    cells.extend([mean(&detects), standard_deviation(&detects), mean(&half)].map(cell));
    cells.extend([cell(km.map(|k| k.mean)), cell(km.map(|k| k.se)), cell(km.map(|k| k.sd))]);
    if nondetects(s) > 0 {
        for (name, ros) in [("LROS", Ros::lognormal(&s.observations)), ("GROS", Ros::gamma(&s.observations))]
        {
            match ros {
                Ok(r) => {
                    cells.extend([mean(&r.data), standard_deviation(&r.data)].map(cell));
                    warnings.extend(raised_by_gros(r.raised, nondetects(s)));
                }
                Err(e) => {
                    cells.extend([String::new(), String::new()]);
                    warnings.push(format!("{name}: {e}"));
                }
            }
        }
    }
    (cells, warnings)
}

fn conclusion_text(c: Conclusion, distribution: &str) -> String {
    match c {
        Conclusion::Pass => distribution.into(),
        Conclusion::Approximate => format!("approx. {distribution}"),
        Conclusion::Fail => format!("not {distribution}"),
    }
}
