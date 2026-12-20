//! Student's t distribution.

use crate::special::beta_i;

/// P(T <= t) with `df` > 0 degrees of freedom.
pub fn cdf(t: f64, df: f64) -> f64 {
    let tail = 0.5 * beta_i(df / (df + t * t), 0.5 * df, 0.5);
    if t > 0.0 { 1.0 - tail } else { tail }
}

/// Quantile by bisection; NaN unless 0 < p < 1.
pub fn quantile(p: f64, df: f64) -> f64 {
    if !(p > 0.0 && p < 1.0) {
        return f64::NAN;
    }
    if p == 0.5 {
        return 0.0;
    }
    if p < 0.5 {
        return -quantile(1.0 - p, df);
    }
    let mut hi = 40.0;
    while cdf(hi, df) < p {
        hi *= 2.0;
    }
    bisect(0.0, hi, |t| cdf(t, df) < p)
}

/// Halves [lo, hi] down to adjacent floating-point numbers; `below(x)` says the root is above x.
pub(crate) fn bisect(mut lo: f64, mut hi: f64, below: impl Fn(f64) -> bool) -> f64 {
    loop {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            return mid;
        }
        if below(mid) { lo = mid } else { hi = mid }
    }
}
