//! Outlier tests for normal data: Dixon (TG §7.3.1, n <= 25) and Rosner (TG §7.3.2, n >= 25).

use std::f64::consts::PI;
use std::sync::OnceLock;

use crate::sample::{mean, sorted, standard_deviation};
use crate::special::{beta_i, ln_gamma};
use crate::student_t::bisect;
use crate::{Result, err, normal, student_t};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dixon {
    /// Subrange ratio used for this n: r10, r11, r21 or r22.
    pub variant: &'static str,
    /// Suspected low outlier (the minimum) and its statistic.
    pub low: f64,
    pub low_statistic: f64,
    /// Suspected high outlier (the maximum) and its statistic.
    pub high: f64,
    pub high_statistic: f64,
    /// One-sided critical values at 10%, 5% and 1%.
    pub critical: [f64; 3],
}

impl Dixon {
    pub fn compute(data: &[f64]) -> Result<Self> {
        let n = data.len();
        if !(3..=25).contains(&n) {
            return err("Dixon's test requires 3 to 25 observations.");
        }
        let x = sorted(data);
        let (gap, skip, variant) = ratio(n);
        if x[0] == x[n - 1] {
            return err("Dixon's test is not defined for identical values.");
        }
        // Tied extremes are no outlier, also when the range without the others is zero.
        let statistic =
            |x: &[f64]| if x[gap] == x[0] { 0.0 } else { (x[gap] - x[0]) / (x[n - 1 - skip] - x[0]) };
        let mirrored: Vec<f64> = x.iter().rev().map(|v| -v).collect();
        let (low_statistic, high_statistic) = (statistic(&x), statistic(&mirrored));
        let critical = *dixon_critical_values(n);
        Ok(Self { variant, low: x[0], low_statistic, high: x[n - 1], high_statistic, critical })
    }
}

/// (X(1+gap) - X(1)) / (X(n-skip) - X(1)) for a low outlier.
fn ratio(n: usize) -> (usize, usize, &'static str) {
    match n {
        ..=7 => (1, 0, "r10"),
        8..=10 => (1, 1, "r11"),
        11..=13 => (2, 1, "r21"),
        _ => (2, 2, "r22"),
    }
}

/// Exact critical values at 10%, 5% and 1% (ProUCL rounds historical tables).
fn dixon_critical_values(n: usize) -> &'static [f64; 3] {
    static CACHE: [OnceLock<[f64; 3]>; 26] = [const { OnceLock::new() }; 26];
    CACHE[n].get_or_init(|| {
        let tail = DixonTail::new(n);
        [0.10, 0.05, 0.01].map(|alpha| bisect(0.0, 1.0, |c| tail.probability(c) > alpha))
    })
}

/// P(R > c) for the high outlier ratio R = (Z(n) - Z(b)) / (Z(n) - Z(a)) of normal order
/// statistics. With u, w the probabilities of Z(a), Z(n), the integral over Z(b) is an
/// incomplete beta; the other two are done by Gauss-Legendre.
struct DixonTail {
    /// Parameters b-a and n-b of that beta.
    beta: (f64, f64),
    /// u, w, Z(a), Z(n) and weight (density included).
    points: Vec<[f64; 5]>,
}

impl DixonTail {
    fn new(n: usize) -> Self {
        let (gap, skip, _) = ratio(n);
        let (a, b) = (skip + 1, n - gap);
        // n! / ((a-1)! (n-a-1)!)
        let constant = (ln_gamma(n as f64 + 1.0) - ln_gamma(a as f64) - ln_gamma((n - a) as f64)).exp();
        let nodes = gauss_legendre(64);
        let mut points = Vec::with_capacity(nodes.len() * nodes.len());
        for (w, weight_w) in &nodes {
            for (fraction, weight_u) in &nodes {
                let u = w * fraction;
                let density = u.powi(a as i32 - 1) * (w - u).powi((n - a) as i32 - 1);
                let weight = constant * weight_w * weight_u * w * density;
                points.push([u, *w, normal::quantile(u), normal::quantile(*w), weight]);
            }
        }
        Self { beta: ((b - a) as f64, (n - b) as f64), points }
    }

    fn probability(&self, c: f64) -> f64 {
        let integrand = |[u, w, zu, zw, weight]: &[f64; 5]| {
            let limit = normal::cdf((1.0 - c) * zw + c * zu);
            weight * beta_i((limit - u) / (w - u), self.beta.0, self.beta.1)
        };
        self.points.iter().map(integrand).sum()
    }
}

/// Nodes and weights on [0, 1].
fn gauss_legendre(points: usize) -> Vec<(f64, f64)> {
    let m = points as f64;
    let root = |i: usize| {
        let mut z = (PI * (i as f64 + 0.75) / (m + 0.5)).cos();
        loop {
            let (mut p, mut previous) = (1.0, 0.0);
            for j in 0..points {
                let j = j as f64;
                (p, previous) = (((2.0 * j + 1.0) * z * p - j * previous) / (j + 1.0), p);
            }
            let derivative = m * (z * p - previous) / (z * z - 1.0);
            let step = p / derivative;
            z -= step;
            if step.abs() < 1e-14 {
                return (0.5 * (z + 1.0), 1.0 / ((1.0 - z * z) * derivative * derivative));
            }
        }
    };
    (0..points).map(root).collect()
}

/// One stage of Rosner's test: the value farthest from the mean of what remains.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RosnerStep {
    pub remaining: usize,
    pub mean: f64,
    pub sd: f64,
    pub value: f64,
    pub statistic: f64,
    pub critical_5: f64,
    pub critical_1: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rosner {
    pub steps: Vec<RosnerStep>,
}

impl Rosner {
    /// Tests up to `max_outliers` (1 to 10) values.
    ///
    /// Every stage uses the sample sd, for which the critical values are made (Rosner
    /// 1983). ProUCL 5.2 divides by n instead of n-1 at the first stage only, which
    /// raises that statistic and finds an outlier in 6.3% of clean samples of 25, not 5%.
    pub fn compute(data: &[f64], max_outliers: usize) -> Result<Self> {
        if data.len() < 25 {
            return err("Rosner's test requires at least 25 observations.");
        }
        if !(1..=10).contains(&max_outliers) {
            return err("Rosner's test looks for 1 to 10 outliers.");
        }
        let mut x = data.to_vec();
        let mut steps = Vec::with_capacity(max_outliers);
        for _ in 0..max_outliers {
            let (mean, sd) = (mean(&x), standard_deviation(&x));
            let distance = |i: usize| (x[i] - mean).abs();
            let farthest =
                (1..x.len()).fold(0, |best, i| if distance(i) > distance(best) { i } else { best });
            let statistic = if sd > 0.0 { distance(farthest) / sd } else { 0.0 };
            let remaining = x.len();
            steps.push(RosnerStep {
                remaining,
                mean,
                sd,
                value: x.remove(farthest),
                statistic,
                critical_5: rosner_critical(remaining, 0.05),
                critical_1: rosner_critical(remaining, 0.01),
            });
        }
        Ok(Self { steps })
    }

    /// Number of outliers at 5%: the last stage above its critical value (TG step 3).
    pub fn outliers_5(&self) -> usize {
        self.steps.iter().rposition(|s| s.statistic >= s.critical_5).map_or(0, |i| i + 1)
    }

    /// Number of outliers at 1%.
    pub fn outliers_1(&self) -> usize {
        self.steps.iter().rposition(|s| s.statistic >= s.critical_1).map_or(0, |i| i + 1)
    }
}

/// Rosner (1983): (m-1) t / sqrt((m-2+t²) m), t at 1 - α/(2m) with m-2 degrees of freedom.
fn rosner_critical(remaining: usize, alpha: f64) -> f64 {
    let m = remaining as f64;
    let t = student_t::quantile(1.0 - alpha / (2.0 * m), m - 2.0);
    (m - 1.0) * t / ((m - 2.0 + t * t) * m).sqrt()
}
