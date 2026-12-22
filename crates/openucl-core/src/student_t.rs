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

/// Root of a smooth function that is positive at `lo` and not at `hi`, None otherwise: the
/// Illinois variant of false position. Some 15 evaluations, where [`bisect`] takes over 50, for
/// functions that are costly to evaluate.
pub(crate) fn root(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> Option<f64> {
    let (mut at_lo, mut at_hi) = (f(lo), f(hi));
    // Written so that a NaN fails too.
    if !(at_lo > 0.0 && at_hi <= 0.0) {
        return None;
    }
    let mut last = lo;
    for _ in 0..100 {
        let x = (lo * at_hi - hi * at_lo) / (at_hi - at_lo);
        let y = f(x);
        if y == 0.0 || (x - last).abs() <= 1e-13 * x.abs() {
            return Some(x);
        }
        // The end that stays twice in a row counts half, or it would never move.
        let same_side = (y > 0.0) == (last == lo);
        if y > 0.0 {
            (lo, at_lo) = (x, y);
            at_hi *= if same_side { 0.5 } else { 1.0 };
        } else {
            (hi, at_hi) = (x, y);
            at_lo *= if same_side { 0.5 } else { 1.0 };
        }
        last = x;
    }
    Some(bisect(lo, hi, |x| f(x) > 0.0))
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
