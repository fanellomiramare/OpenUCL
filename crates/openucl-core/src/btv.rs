//! Background threshold values: upper percentiles, prediction (UPL), tolerance (UTL) and
//! simultaneous (USL) limits, for full data (TG chapter 3) and, from the Kaplan-Meier
//! estimates, for data with nondetects (TG §5.3).

use crate::censored::KaplanMeier;
use crate::gamma::{self, GammaMle, bias_corrected_shape};
use crate::noncentral_t::tolerance_factor;
use crate::sample::{mean, sorted, standard_deviation};
use crate::special::beta_i;
use crate::ucl::chebyshev_factor;
use crate::{Observation, Result, err, normal, student_t};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BtvOptions {
    pub cc: f64,
    pub coverage: f64,
    /// Number of future comparisons of the simultaneous UPL.
    pub future_k: usize,
}

impl Default for BtvOptions {
    fn default() -> Self {
        // K = 1 as ProUCL (decision #111).
        Self { cc: 0.95, coverage: 0.95, future_k: 1 }
    }
}

/// Multipliers of the standard deviation; they depend only on n and the options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Factors {
    pub percentile: f64,
    pub upl: f64,
    /// Bonferroni UPL for k future observations (TG eq. 3-18).
    pub upl_k: f64,
    /// UPL for the mean of k future observations.
    pub upl_k_mean: f64,
    pub upl_chebyshev: f64,
    /// Exact tolerance factor K.
    pub utl: f64,
    /// d2max of Singh (1993).
    pub usl: f64,
}

/// Limits from the mean and sd of one scale, taken back to the data scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub percentile: f64,
    pub upl: f64,
    pub utl: f64,
    pub usl: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parametric {
    pub mean: f64,
    pub sd: f64,
    pub normal: Limits,
    pub upl_k: f64,
    pub upl_k_mean: f64,
    pub upl_chebyshev: f64,
    /// The rest needs positive values.
    pub lognormal: Option<Limits>,
    /// Gamma limits on cube roots (WH).
    pub wilson_hilferty: Option<Limits>,
    /// Gamma limits on fourth roots (HW).
    pub hawkins_wixley: Option<Limits>,
    /// Gamma percentile with the bias-corrected k*, as ProUCL 5.2 computes it (TG eq. 3-5
    /// names the MLE k).
    pub gamma_percentile: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nonparametric {
    pub percentile: f64,
    pub upl: f64,
    pub utl: f64,
    /// 1-based order statistic used for the UTL, and the confidence it reaches.
    pub utl_order: usize,
    pub utl_achieved_cc: f64,
    /// The largest observation.
    pub usl: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Btv {
    pub n: usize,
    pub factors: Factors,
    pub parametric: Parametric,
    pub nonparametric: Nonparametric,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NdBtv {
    pub n: usize,
    pub factors: Factors,
    /// From the KM mean and sd of each scale, nondetects at their transformed DL.
    pub parametric: Parametric,
    /// Order statistics of all n values, nondetects at their DL (TG §5.3.5).
    pub nonparametric: Nonparametric,
    /// The largest detection limit: a nonparametric limit at or below it may be a nondetect.
    pub max_dl: f64,
}

impl Factors {
    fn new(n: usize, o: BtvOptions) -> Result<Self> {
        if n < 3 {
            return err("Background threshold values require at least 3 observations.");
        }
        if !(o.cc >= 0.5 && o.cc < 1.0) {
            return err("The confidence coefficient must lie in [0.5, 1).");
        }
        if o.future_k < 1 {
            return err("The number of future comparisons must be at least 1.");
        }
        let (nf, k, df) = (n as f64, o.future_k as f64, n as f64 - 1.0);
        let one_more = (1.0 + 1.0 / nf).sqrt();
        let t = student_t::quantile(o.cc, df);
        Ok(Self {
            percentile: normal::quantile(o.coverage),
            upl: t * one_more,
            upl_k: student_t::quantile(1.0 - (1.0 - o.cc) / k, df) * one_more,
            upl_k_mean: t * (1.0 / k + 1.0 / nf).sqrt(),
            upl_chebyshev: chebyshev_factor(1.0 - o.cc) * one_more,
            utl: tolerance_factor(n, o.cc, o.coverage)?,
            usl: d2max(n, o.cc),
        })
    }

    fn limits(&self, (mean, sd): (f64, f64), back: fn(f64) -> f64) -> Limits {
        let at = |factor: f64| back(mean + factor * sd);
        Limits { percentile: at(self.percentile), upl: at(self.upl), utl: at(self.utl), usl: at(self.usl) }
    }
}

/// Critical value of the largest one-sided studentized deviation (Singh 1993; closed
/// form of Grubbs 1950), the factor of the parametric USLs (TG §3.6).
pub fn d2max(n: usize, cc: f64) -> f64 {
    let n = n as f64;
    let t = student_t::quantile(1.0 - (1.0 - cc) / n, n - 2.0);
    (n - 1.0) / n.sqrt() * (t * t / (n - 2.0 + t * t)).sqrt()
}

impl Parametric {
    /// `estimate` gives the mean and sd of the data on a transformed scale; `shape` is
    /// the gamma k*, None when the gamma or lognormal limits are not defined.
    fn new(
        f: &Factors,
        coverage: f64,
        positive: bool,
        shape: Option<f64>,
        estimate: impl Fn(fn(f64) -> f64) -> Result<(f64, f64)>,
    ) -> Result<Self> {
        let (mean, sd) = estimate(|v| v)?;
        if sd <= 0.0 {
            return err("All values are identical: upper limits are not defined without variability.");
        }
        let on_scale = |apply: bool, to: fn(f64) -> f64, back: fn(f64) -> f64| {
            apply.then(|| estimate(to)).transpose().map(|e| e.map(|e| f.limits(e, back)))
        };
        Ok(Self {
            mean,
            sd,
            normal: f.limits((mean, sd), |v| v),
            upl_k: mean + f.upl_k * sd,
            upl_k_mean: mean + f.upl_k_mean * sd,
            upl_chebyshev: mean + f.upl_chebyshev * sd,
            lognormal: on_scale(positive, f64::ln, f64::exp)?,
            wilson_hilferty: on_scale(shape.is_some(), f64::cbrt, |v| v.max(0.0).powi(3))?,
            hawkins_wixley: on_scale(shape.is_some(), |v| v.powf(0.25), |v| v.max(0.0).powi(4))?,
            gamma_percentile: shape.map(|k| gamma::quantile(coverage, k, mean / k)),
        })
    }
}

impl Btv {
    pub fn compute(data: &[f64], options: BtvOptions) -> Result<Self> {
        let n = data.len();
        let factors = Factors::new(n, options)?;
        let x = sorted(data);
        let positive = x[0] > 0.0;
        let shape = if positive { GammaMle::fit(data).ok().map(|g| g.k_star) } else { None };
        let parametric = Parametric::new(&factors, options.coverage, positive, shape, |to| {
            let y: Vec<f64> = data.iter().map(|v| to(*v)).collect();
            Ok((mean(&y), standard_deviation(&y)))
        })?;
        Ok(Self { n, factors, parametric, nonparametric: Nonparametric::compute(&x, options) })
    }
}

impl Nonparametric {
    /// `x` sorted, at least one value.
    fn compute(x: &[f64], options: BtvOptions) -> Self {
        let n = x.len();
        // TG §3.4.4.1: the order statistic whose confidence is closest to the target.
        let distance = |r: usize| (achieved_confidence(n, r, options.coverage) - options.cc).abs();
        let order = (1..=n).min_by(|a, b| distance(*a).total_cmp(&distance(*b))).unwrap_or(n);
        Self {
            percentile: interpolated(x, 1.0 + options.coverage * (n as f64 - 1.0)),
            upl: interpolated(x, (n as f64 + 1.0) * options.cc),
            utl: x[order - 1],
            utl_order: order,
            utl_achieved_cc: achieved_confidence(n, order, options.coverage),
            usl: x[n - 1],
        }
    }
}

impl NdBtv {
    pub fn compute(observations: &[Observation], options: BtvOptions) -> Result<Self> {
        let n = observations.len();
        let factors = Factors::new(n, options)?;
        let km = KaplanMeier::compute(observations)?;
        let positive = observations.iter().all(|o| o.value > 0.0);
        let shape = (positive && km.sd > 0.0).then(|| bias_corrected_shape((km.mean / km.sd).powi(2), n));
        let parametric = Parametric::new(&factors, options.coverage, positive, shape, |to| {
            let y: Vec<Observation> =
                observations.iter().map(|o| Observation { value: to(o.value), ..*o }).collect();
            KaplanMeier::compute(&y).map(|k| (k.mean, k.sd))
        })?;
        let values: Vec<f64> = observations.iter().map(|o| o.value).collect();
        let nonparametric = Nonparametric::compute(&sorted(&values), options);
        let dls = observations.iter().filter(|o| o.nondetect).map(|o| o.value);
        let max_dl = dls.fold(f64::NEG_INFINITY, f64::max);
        Ok(Self { n, factors, parametric, nonparametric, max_dl })
    }
}

/// Confidence that the r-th smallest of n values exceeds the proportion `coverage` of
/// the population: P(Bin(n, coverage) <= r - 1) (TG eq. 3-11).
fn achieved_confidence(n: usize, r: usize, coverage: f64) -> f64 {
    beta_i(1.0 - coverage, (n - r + 1) as f64, r as f64)
}

/// Value at the 1-based position `h` of the sorted data, linear between neighbours. With
/// h = 1 + p(n-1) it is Excel's PERCENTILE, which ProUCL uses (the example under TG eq.
/// 3-1 takes h = pn instead).
fn interpolated(x: &[f64], h: f64) -> f64 {
    let h = h.clamp(1.0, x.len() as f64);
    let below = x[h as usize - 1];
    let above = x[(h as usize).min(x.len() - 1)];
    below + h.fract() * (above - below)
}
