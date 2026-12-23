//! Two-parameter gamma distribution G(k, θ): MLE with ProUCL's bias correction
//! (TG §2.3.3, eq. 2-18..2-30), quantiles and goodness of fit (TG §2.2.2.2).

use crate::gamma_gof_tables::{AD001, AD005, AD010, K_COLUMNS, KS001, KS005, KS010, N_ROWS, Table};
use crate::gof::{Conclusion, ks_distance};
use crate::sample::{mean, sorted};
use crate::special::{digamma, gamma_p, gamma_q, ln_gamma, trigamma};
use crate::student_t::bisect;
use crate::{Result, err};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GammaMle {
    /// MLE of the shape (k hat) and of the scale (θ hat = mean / k hat).
    pub k_hat: f64,
    pub theta_hat: f64,
    /// Bias-corrected shape (k star) and scale (θ star = mean / k star).
    pub k_star: f64,
    pub theta_star: f64,
}

impl GammaMle {
    /// Thom (1968) start (TG eq. 2-27), then Newton-Raphson (TG eq. 2-22).
    pub fn fit(data: &[f64]) -> Result<Self> {
        let n = data.len();
        if n < 3 {
            return err("Gamma fit requires at least 3 observations.");
        }
        if data.iter().any(|v| v.is_nan() || *v <= 0.0) {
            return err("Gamma fit requires strictly positive observations.");
        }
        let mean = mean(data);
        let m = mean.ln() - data.iter().map(|v| v.ln()).sum::<f64>() / n as f64;
        if m <= 0.0 {
            return err("Gamma fit requires ln(mean) > mean(ln x): the shape cannot be estimated.");
        }
        let mut k = (1.0 + (1.0 + 4.0 * m / 3.0).sqrt()) / (4.0 * m);
        for _ in 0..200 {
            let next = k - (k.ln() - digamma(k) - m) / (1.0 / k - trigamma(k));
            if next.is_nan() || next <= 0.0 {
                break;
            }
            let converged = (next - k).abs() < 1e-12 * k.max(1.0);
            k = next;
            if converged {
                break;
            }
        }
        let k_star = bias_corrected_shape(k, n);
        Ok(Self { k_hat: k, theta_hat: mean / k, k_star, theta_star: mean / k_star })
    }
}

/// k* = (n-3)k/n + 2/(3n) (TG eq. 2-29).
pub(crate) fn bias_corrected_shape(k: f64, n: usize) -> f64 {
    let n = n as f64;
    (n - 3.0) * k / n + 2.0 / (3.0 * n)
}

pub fn cdf(x: f64, k: f64, theta: f64) -> f64 {
    if x <= 0.0 { 0.0 } else { gamma_p(k, x / theta) }
}

/// Density; 0 for x <= 0.
pub fn density(x: f64, k: f64, theta: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    ((k - 1.0) * (x / theta).ln() - x / theta - ln_gamma(k)).exp() / theta
}

/// Quantile by bisection; NaN unless 0 < p < 1, k > 0 and θ > 0.
pub fn quantile(p: f64, k: f64, theta: f64) -> f64 {
    if !(p > 0.0 && p < 1.0 && k > 0.0 && theta > 0.0) {
        return f64::NAN;
    }
    let mut hi = theta * (k + 10.0 * k.sqrt() + 10.0);
    while cdf(hi, k, theta) < p {
        hi *= 2.0;
    }
    bisect(0.0, hi, |x| cdf(x, k, theta) < p)
}

pub(crate) fn chi_square_quantile(p: f64, df: f64) -> f64 {
    quantile(p, df / 2.0, 2.0)
}

/// Anderson-Darling A² and Kolmogorov-Smirnov D on the MLE fit (TG eq. 2-5/2-6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GammaGof {
    pub n: usize,
    pub k_hat: f64,
    pub a2: f64,
    pub d: f64,
}

impl GammaGof {
    pub fn compute(data: &[f64]) -> Result<Self> {
        let fit = GammaMle::fit(data)?;
        let n = data.len();
        let x: Vec<f64> = sorted(data).iter().map(|x| x / fit.theta_hat).collect();
        let z: Vec<f64> = x.iter().map(|x| gamma_p(fit.k_hat, *x)).collect();
        // The upper tail by itself: 1 - z has no digits left for a far outlier.
        let upper = |i: usize| gamma_q(fit.k_hat, x[n - 1 - i]);
        let sum: f64 = (0..n).map(|i| (2 * i + 1) as f64 * (z[i].ln() + upper(i).ln())).sum();
        let nf = n as f64;
        Ok(Self { n, k_hat: fit.k_hat, a2: (-nf - sum / nf).max(0.0), d: ks_distance(z.into_iter(), n) })
    }

    /// Critical value of A²; `alpha` must be 0.10, 0.05 or 0.01.
    pub fn a2_critical(&self, alpha: f64) -> Result<f64> {
        let table = by_level(alpha, [&AD001, &AD005, &AD010])?;
        Ok(interpolate(table, self.n, self.k_hat, |n| n))
    }

    /// Critical value of D; `alpha` must be 0.10, 0.05 or 0.01. D scales as 1/sqrt(n):
    /// linear in n would be 1% too high at n = 11-12 (checked by simulation). The same rule goes
    /// on from the last row of the table, n = 1000.
    pub fn d_critical(&self, alpha: f64) -> Result<f64> {
        let table = by_level(alpha, [&KS001, &KS005, &KS010])?;
        let beyond = (N_ROWS[N_ROWS.len() - 1] / self.n as f64).sqrt().min(1.0);
        Ok(interpolate(table, self.n, self.k_hat, |n| 1.0 / n.sqrt()) * beyond)
    }

    pub fn conclusion(&self, alpha: f64) -> Result<Conclusion> {
        Ok(Conclusion::from_tests(self.a2 <= self.a2_critical(alpha)?, self.d <= self.d_critical(alpha)?))
    }
}

fn by_level(alpha: f64, tables: [&'static Table; 3]) -> Result<&'static Table> {
    match [0.01, 0.05, 0.10].iter().position(|level| (alpha - level).abs() < 1e-9) {
        Some(i) => Ok(tables[i]),
        None => err("gamma goodness of fit: supported significance levels are 0.10, 0.05, 0.01."),
    }
}

/// Bilinear in ln(k) and in `scale(n)`, clamped to the table (n 3..1000, k 0.025..50).
fn interpolate(table: &Table, n: usize, k: f64, scale: fn(f64) -> f64) -> f64 {
    let (i, u) = bracket(&N_ROWS, n as f64, scale);
    let (j, v) = bracket(&K_COLUMNS, k, f64::ln);
    let row = |r: usize| (1.0 - v) * table[r][j] + v * table[r][j + 1];
    (1.0 - u) * row(i) + u * row(i + 1)
}

/// Grid interval holding `x` and the position of `x` inside it, on the given scale.
fn bracket(grid: &[f64], x: f64, scale: fn(f64) -> f64) -> (usize, f64) {
    let x = x.clamp(grid[0], grid[grid.len() - 1]);
    let i = grid.partition_point(|g| *g <= x).clamp(1, grid.len() - 1) - 1;
    (i, (scale(x) - scale(grid[i])) / (scale(grid[i + 1]) - scale(grid[i])))
}
