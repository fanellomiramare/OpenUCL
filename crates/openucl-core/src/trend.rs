//! Trend of a series in time order (TG chapter 10): Mann-Kendall, Theil-Sen and least
//! squares on the index 0, 1, 2...

use crate::sample::{mean, median, sorted};
use crate::{Result, err, normal, student_t};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trend {
    /// Mann-Kendall S, its continuity-corrected z and two-sided p-value.
    pub s: f64,
    pub z: f64,
    pub p_value: f64,
    /// Theil-Sen slope: the median of all pairwise slopes; None above 5000 observations.
    pub theil_sen: Option<f64>,
    pub regression: Regression,
}

/// Least squares line on the time index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regression {
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    /// Two-sided, of the slope.
    pub p_value: f64,
}

/// The pairwise slopes take 100 MB at this size.
const THEIL_SEN_MAX: usize = 5000;

impl Trend {
    pub fn compute(x: &[f64]) -> Result<Self> {
        if x.len() < 4 {
            return err("Trend analysis requires at least 4 observations.");
        }
        let n = x.len() as f64;
        let pairs = || (0..x.len()).flat_map(|i| (i + 1..x.len()).map(move |j| (i, j)));
        let s: f64 = pairs().map(|(i, j)| f64::from(x[j] > x[i]) - f64::from(x[j] < x[i])).sum();
        let ties: f64 = sorted(x)
            .chunk_by(|a, b| a == b)
            .map(|g| g.len() as f64)
            .map(|t| t * (t - 1.0) * (2.0 * t + 5.0))
            .sum();
        let variance = (n * (n - 1.0) * (2.0 * n + 5.0) - ties) / 18.0;
        let z = if s == 0.0 { 0.0 } else { (s - s.signum()) / variance.sqrt() };
        Ok(Self {
            s,
            z,
            p_value: 2.0 * normal::cdf(-z.abs()),
            theil_sen: (x.len() <= THEIL_SEN_MAX)
                .then(|| median(pairs().map(|(i, j)| (x[j] - x[i]) / (j - i) as f64).collect())),
            regression: Regression::fit(x),
        })
    }
}

impl Regression {
    fn fit(y: &[f64]) -> Self {
        let n = y.len() as f64;
        let (t_mean, y_mean) = ((n - 1.0) / 2.0, mean(y));
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let (dt, dy) = (i as f64 - t_mean, v - y_mean);
            sxx += dt * dt;
            sxy += dt * dy;
            syy += dy * dy;
        }
        let slope = sxy / sxx;
        let error = ((syy - slope * sxy).max(0.0) / (n - 2.0) / sxx).sqrt();
        let p_value = match (error > 0.0, slope == 0.0) {
            (true, _) => 2.0 * student_t::cdf(-(slope / error).abs(), n - 2.0),
            (false, true) => 1.0,
            (false, false) => 0.0, // perfect fit
        };
        let r2 = if syy > 0.0 { sxy * sxy / (sxx * syy) } else { 0.0 };
        Self { slope, intercept: y_mean - slope * t_mean, r2, p_value }
    }
}
