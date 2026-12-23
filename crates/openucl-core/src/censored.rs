//! Estimates for left-censored data (TG chapter 4): Kaplan-Meier and robust ROS.

use crate::gamma::{self, GammaMle};
use crate::sample::sorted;
use crate::{Observation, Result, err, normal};

/// Kaplan-Meier estimates (TG §4.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KaplanMeier {
    /// TG eq. 4-1.
    pub mean: f64,
    /// Standard error of the mean (TG eq. 4-2); NaN with fewer than 2 detects or
    /// with a single distinct value.
    pub se: f64,
    /// TG eq. 4-3.
    pub sd: f64,
}

/// Ascending by value, nondetects before detects at ties.
pub(crate) fn sort_observations(observations: &[Observation]) -> Vec<Observation> {
    let mut x = observations.to_vec();
    x.sort_by(|a, b| a.value.total_cmp(&b.value).then(b.nondetect.cmp(&a.nondetect)));
    x
}

impl KaplanMeier {
    pub fn compute(observations: &[Observation]) -> Result<Self> {
        let x = sort_observations(observations);
        let detects = x.iter().filter(|o| !o.nondetect).count();
        if detects == 0 {
            return err("Kaplan-Meier requires at least one detected observation.");
        }

        struct Step {
            value: f64,
            detects: f64,
            /// Observations (nondetects included) up to this value.
            at_risk: f64,
            cdf: f64,
        }
        let mut steps: Vec<Step> = Vec::new();
        // Nondetects below every detect: the mass left there sits at the smallest
        // observation, its DL (Efron's convention: ProUCL 5.2 and R survfit).
        if x[0].nondetect
            && x.iter().any(|o| !o.nondetect && o.value > x[0].value)
            && !x.iter().any(|o| !o.nondetect && o.value == x[0].value)
        {
            steps.push(Step { value: x[0].value, detects: 0.0, at_risk: 0.0, cdf: 1.0 });
        }
        for o in x.iter().filter(|o| !o.nondetect) {
            match steps.last_mut() {
                Some(last) if last.value == o.value => last.detects += 1.0,
                _ => steps.push(Step { value: o.value, detects: 1.0, at_risk: 0.0, cdf: 1.0 }),
            }
        }
        for step in &mut steps {
            step.at_risk = x.partition_point(|o| o.value <= step.value) as f64;
        }
        // F(x) = product over the larger detected values of (n_j - m_j)/n_j.
        for j in (1..steps.len()).rev() {
            let upper = &steps[j];
            steps[j - 1].cdf = upper.cdf * (upper.at_risk - upper.detects) / upper.at_risk;
        }

        let (mut mean, mut mean_square, mut previous) = (0.0, 0.0, 0.0);
        for s in &steps {
            mean += s.value * (s.cdf - previous);
            mean_square += s.value * s.value * (s.cdf - previous);
            previous = s.cdf;
        }

        let mut se = f64::NAN;
        if detects > 1 && steps.len() > 1 {
            // Area under F up to each step.
            let (mut area, mut sum) = (0.0, 0.0);
            for pair in steps.windows(2) {
                let (s, next) = (&pair[0], &pair[1]);
                area += (next.value - s.value) * s.cdf;
                sum += area * area * next.detects / (next.at_risk * (next.at_risk - next.detects));
            }
            let d = detects as f64;
            se = (d / (d - 1.0) * sum).sqrt();
        }
        Ok(Self { mean, se, sd: (mean_square - mean * mean).max(0.0).sqrt() })
    }
}

/// Detects plus nondetects imputed by robust regression on order statistics (TG §4.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Ros {
    /// The detects in ascending order, then the imputed nondetects.
    pub data: Vec<f64>,
    pub intercept: f64,
    pub slope: f64,
    /// Nondetects that GROS raised to the floor.
    pub raised: usize,
}

/// The least value GROS gives to a nondetect. The line can go below zero, and any floor is arbitrary:
/// a share of the detection limit at least follows the unit of the data, unlike ProUCL's 0.01.
pub fn gros_floor(detection_limit: f64) -> f64 {
    0.01 * detection_limit
}

impl Ros {
    /// Regression of the detects on normal quantiles (NROS). Its values may be zero or
    /// negative: ProUCL offers it to impute data and leaves it out of the limits (TG §4.5).
    pub fn normal(observations: &[Observation]) -> Result<Self> {
        let line = Line::fit(observations, false, normal::quantile, |v| v)?;
        let imputed = line.imputed.iter().map(|(v, _)| *v);
        Ok(Self::assemble(&line, imputed, 0))
    }

    /// Regression of ln(detects) on normal quantiles (LROS).
    pub fn lognormal(observations: &[Observation]) -> Result<Self> {
        if observations.iter().any(|o| !o.nondetect && o.value <= 0.0) {
            return err("Lognormal ROS requires strictly positive detected observations.");
        }
        let detects = || observations.iter().filter(|o| !o.nondetect).map(|o| o.value);
        // The line would be flat: every nondetect equal to the detects, whatever its limit.
        if detects().count() > 1 && detects().is_sorted_by(|a, b| a == b) {
            return err("Lognormal ROS requires detected values that differ.");
        }
        let line = Line::fit(observations, false, normal::quantile, f64::ln)?;
        let imputed = line.imputed.iter().map(|(v, _)| v.exp());
        Ok(Self::assemble(&line, imputed, 0))
    }

    /// Regression of the detects on gamma quantiles (GROS).
    pub fn gamma(observations: &[Observation]) -> Result<Self> {
        let detects: Vec<f64> = observations.iter().filter(|o| !o.nondetect).map(|o| o.value).collect();
        let fit = GammaMle::fit(&sorted(&detects))?;
        let line = Line::fit(observations, true, |p| gamma::quantile(p, fit.k_hat, fit.theta_hat), |v| v)?;
        let imputed = line.imputed.iter().map(|(v, dl)| v.max(gros_floor(*dl)));
        let raised = line.imputed.iter().filter(|(v, dl)| *v < gros_floor(*dl)).count();
        Ok(Self::assemble(&line, imputed, raised))
    }

    /// The values in the order of `observations`, the ones it was computed from: the detects
    /// as they are, the nondetects imputed.
    pub fn in_order(&self, observations: &[Observation]) -> Vec<f64> {
        let mut nondetects: Vec<usize> =
            (0..observations.len()).filter(|i| observations[*i].nondetect).collect();
        // Stable, as in `sort_observations`.
        nondetects.sort_by(|a, b| observations[*a].value.total_cmp(&observations[*b].value));
        let mut values: Vec<f64> = observations.iter().map(|o| o.value).collect();
        for (i, imputed) in nondetects.iter().zip(&self.data[observations.len() - nondetects.len()..]) {
            values[*i] = *imputed;
        }
        values
    }

    fn assemble(line: &Line, imputed: impl Iterator<Item = f64>, raised: usize) -> Self {
        Self {
            data: line.detects.iter().copied().chain(imputed).collect(),
            intercept: line.intercept,
            slope: line.slope,
            raised,
        }
    }
}

struct Line {
    detects: Vec<f64>,
    /// Predicted value and detection limit of each nondetect, on the modelled scale.
    imputed: Vec<(f64, f64)>,
    intercept: f64,
    slope: f64,
}

impl Line {
    fn fit(
        observations: &[Observation],
        gamma: bool,
        quantile: impl Fn(f64) -> f64,
        scale: impl Fn(f64) -> f64,
    ) -> Result<Self> {
        let x = sort_observations(observations);
        let positions = plotting_positions(&x, gamma)?;
        let pairs = || x.iter().zip(&positions);
        let detects: Vec<f64> = x.iter().filter(|o| !o.nondetect).map(|o| o.value).collect();
        if detects.len() < 2 {
            return err("ROS requires at least 2 detected observations.");
        }
        // Ordered detects against ordered quantiles (TG §4.5.2).
        let q: Vec<f64> = pairs().filter(|(o, _)| !o.nondetect).map(|(_, p)| quantile(*p)).collect();
        let y: Vec<f64> = detects.iter().map(|v| scale(*v)).collect();
        let (intercept, slope) = ols(&q, &y)?;
        let imputed = pairs()
            .filter(|(o, _)| o.nondetect)
            .map(|(o, p)| (intercept + slope * quantile(*p), o.value))
            .collect();
        Ok(Self { detects, imputed, intercept, slope })
    }
}

/// Plotting positions of the ordered observations (TG §4.5). One DL below every detect:
/// Blom's (normal scores) or (i-1/2)/n (gamma). Otherwise Helsel-Cohn, as in NADA's ros.
pub(crate) fn plotting_positions(x: &[Observation], gamma: bool) -> Result<Vec<f64>> {
    let n = x.len();
    let mut limits: Vec<f64> = x.iter().filter(|o| o.nondetect).map(|o| o.value).collect();
    limits.dedup();
    if limits.is_empty() {
        return err("No nondetects: censored-data plotting positions are not applicable.");
    }
    if limits.len() == 1 && x.iter().all(|o| o.nondetect || o.value > limits[0]) {
        let position = |i: usize| {
            if gamma { (i as f64 + 0.5) / n as f64 } else { (i as f64 + 0.625) / (n as f64 + 0.25) }
        };
        return Ok((0..n).map(position).collect());
    }

    // Stratum of an observation: number of limits at or below it (0 = below them all).
    // Per limit t_j: A_j detects in [t_j, t_(j+1)); B_j observations at or below t_j,
    // detects equal to t_j excluded; C_j nondetects at t_j.
    let m = limits.len();
    let stratum = |o: &Observation| limits.partition_point(|t| *t <= o.value);
    let (mut a, mut b, mut c) = (vec![0.0; m + 1], vec![0.0; m + 1], vec![0.0; m + 1]);
    for o in x {
        let j = stratum(o);
        if o.nondetect {
            c[j] += 1.0;
            b[j..].iter_mut().for_each(|v| *v += 1.0);
        } else {
            a[j] += 1.0;
            b[j + 1..].iter_mut().for_each(|v| *v += 1.0);
        }
    }
    // Exceedance probabilities from the top limit down; every B_j counts a nondetect.
    let mut p = vec![0.0; m + 2];
    for j in (1..=m).rev() {
        p[j] = p[j + 1] + a[j] / (a[j] + b[j]) * (1.0 - p[j + 1]);
    }
    p[0] = 1.0;

    let (mut nd_rank, mut detect_rank) = (vec![0.0; m + 1], vec![0.0; m + 1]);
    Ok(x.iter()
        .map(|o| {
            let j = stratum(o);
            if o.nondetect {
                nd_rank[j] += 1.0;
                (1.0 - p[j]) * nd_rank[j] / (c[j] + 1.0)
            } else {
                detect_rank[j] += 1.0;
                (1.0 - p[j]) + (p[j] - p[j + 1]) * detect_rank[j] / (a[j] + 1.0)
            }
        })
        .collect())
}

/// Least-squares intercept and slope.
fn ols(x: &[f64], y: &[f64]) -> Result<(f64, f64)> {
    let n = x.len() as f64;
    let (sx, sy): (f64, f64) = (x.iter().sum(), y.iter().sum());
    let sxx: f64 = x.iter().map(|v| v * v).sum();
    let sxy: f64 = x.iter().zip(y).map(|(a, b)| a * b).sum();
    let d = n * sxx - sx * sx;
    if d == 0.0 {
        return err("Degenerate regression: all quantiles are equal.");
    }
    let slope = (n * sxy - sx * sy) / d;
    Ok((sy / n - slope * sx / n, slope))
}
