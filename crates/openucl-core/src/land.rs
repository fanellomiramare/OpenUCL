//! Land's exact H-UCL for the lognormal mean (Land 1971, 1975; TG §2.4.3).
//!
//! H comes from the distribution of Land's conditional t, integrated in polar form:
//! f(θ) ∝ exp((ν-1) ln cos θ + (1+ν) ζ sin θ) on (-π/2, π/2), t = sqrt(ν) tan θ.

use std::f64::consts::FRAC_PI_2;

use crate::student_t::bisect;
use crate::{Result, err};

const INTERVALS: usize = 1024;

/// CDF of Land's conditional t with `nu` degrees of freedom and parameter `zeta`.
pub fn conditional_t_cdf(t: f64, nu: f64, zeta: f64) -> f64 {
    let theta = (t / nu.sqrt()).atan();
    if theta <= -FRAC_PI_2 {
        return 0.0;
    }
    let ln_density = |x: f64| (nu - 1.0) * x.cos().ln() + (1.0 + nu) * zeta * x.sin();
    // Shift by the mode, the root of the decreasing derivative, so that exp never overflows.
    let mode =
        bisect(-FRAC_PI_2 + 1e-12, FRAC_PI_2 - 1e-12, |x| (1.0 + nu) * zeta * x.cos() > (nu - 1.0) * x.tan());
    let peak = ln_density(mode);
    let density = |x: f64| (ln_density(x) - peak).exp();
    let part = simpson(-FRAC_PI_2, theta, density) / simpson(-FRAC_PI_2, FRAC_PI_2, density);
    part.clamp(0.0, 1.0)
}

fn simpson(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let h = (b - a) / INTERVALS as f64;
    let inner: f64 = (1..INTERVALS).map(|k| if k % 2 == 1 { 4.0 } else { 2.0 } * f(a + k as f64 * h)).sum();
    (f(a) + inner + f(b)) * h / 3.0
}

/// Land's H factor (the value of Land 1975 / Gilbert Tables A10-A12) for a one-sided
/// UCL with confidence `cc`, `n` observations and sd `sd_log` of the logged data.
///
/// With T(m) = sqrt(n) (-s²/2 - m)/s and ζ(m) = -s sqrt(ν + T²)/(2 sqrt(n)), the root of
/// P(t <= T(m); ζ(m)) = 1 - cc gives H = m sqrt(ν)/s.
pub fn critical_h(n: usize, sd_log: f64, cc: f64) -> Result<f64> {
    if n < 4 {
        return err("Land's method requires at least 4 observations.");
    }
    if !(0.5..1.0).contains(&cc) || sd_log.is_nan() || sd_log <= 0.0 {
        return err("Land's method requires a positive sd and a confidence level in [0.5, 1).");
    }
    let (root_n, nu, s) = ((n as f64).sqrt(), n as f64 - 1.0, sd_log);
    // The root is above m while the probability exceeds 1 - cc.
    let root_above = |m: f64| {
        let t = root_n * (-s * s / 2.0 - m) / s;
        let zeta = -s * (nu + t * t).sqrt() / (2.0 * root_n);
        conditional_t_cdf(t, nu, zeta) > 1.0 - cc
    };
    let mut hi = 4.0 * s;
    while root_above(hi) && hi < 1e6 * s {
        hi *= 2.0;
    }
    if !root_above(0.0) || root_above(hi) {
        return err("Land H: failed to bracket the critical value.");
    }
    Ok(bisect(0.0, hi, root_above) * nu.sqrt() / s)
}

/// exp(mean + s²/2 + H s / sqrt(n-1)) of the logged data (TG eq. 2-36).
pub fn h_ucl(mean_log: f64, sd_log: f64, n: usize, h: f64) -> f64 {
    (mean_log + sd_log * sd_log / 2.0 + h * sd_log / (n as f64 - 1.0).sqrt()).exp()
}
