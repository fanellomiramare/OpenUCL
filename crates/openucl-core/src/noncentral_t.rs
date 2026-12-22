//! Noncentral Student's t quantile and the exact one-sided normal tolerance factor K.

use crate::special::{beta_i, ln_gamma};
use crate::student_t::bisect;
use crate::{Result, err, normal};

/// P(T <= t) of the noncentral t with `df` degrees of freedom and noncentrality `delta`.
pub fn cdf(t: f64, df: f64, delta: f64) -> f64 {
    let p = if t < 0.0 { 1.0 - from_zero(df, -delta)(-t) } else { from_zero(df, delta)(t) };
    p.clamp(0.0, 1.0)
}

/// The CDF for t >= 0.
///
/// For t >= 0 and λ = δ²/2 the CDF is Φ(-δ) plus half the sum over j of
/// e^-λ λ^j/j! I_x(j+1/2, ν/2) + δ/√2 e^-λ λ^j/Γ(j+3/2) I_x(j+1, ν/2), x = t²/(t²+ν)
/// (Lenth 1989, AS 243). The terms are summed around j = λ, where the weights peak.
fn from_zero(df: f64, delta: f64) -> impl Fn(f64) -> f64 {
    let at_zero = normal::cdf(-delta);
    let lambda = 0.5 * delta * delta;
    let reach = 12.0 * lambda.sqrt();
    let first = (lambda - reach).max(0.0) as usize;
    let last = if lambda == 0.0 { 0 } else { (lambda + reach) as usize + 60 };
    let b = 0.5 * df;
    // For a = j + shift, downwards: the weight of I_x(a, b), and the part without x of
    // the recurrence I_x(a, b) = I_x(a+1, b) + x^a (1-x)^b Γ(a+b) / (Γ(a+1) Γ(b)).
    let terms = |shift: f64, factor: f64| -> Vec<[f64; 3]> {
        let term = |j: usize| {
            let a = j as f64 + shift;
            let power = if j == 0 { -lambda } else { j as f64 * lambda.ln() - lambda };
            let weight = factor * (power - ln_gamma(a + 0.5)).exp();
            [a, weight, ln_gamma(a + b) - ln_gamma(a + 1.0) - ln_gamma(b)]
        };
        (first..=last).rev().map(term).collect()
    };
    let series = [terms(0.5, 1.0), terms(1.0, delta / 2f64.sqrt())];
    move |t: f64| {
        if t == 0.0 {
            return at_zero;
        }
        let x = t * t / (t * t + df);
        let (ln_x, ln_rest) = (x.ln(), b * (1.0 - x).ln());
        let sum = |terms: &Vec<[f64; 3]>| {
            let mut integral = beta_i(x, terms[0][0] + 1.0, b);
            let add = |[a, weight, constant]: &[f64; 3]| {
                integral += (a * ln_x + ln_rest + constant).exp();
                weight * integral
            };
            terms.iter().map(add).sum::<f64>()
        };
        at_zero + 0.5 * series.iter().map(sum).sum::<f64>()
    }
}

/// Quantile of the noncentral t; NaN unless 0 < p < 1.
pub fn quantile(p: f64, df: f64, delta: f64) -> f64 {
    if !(p > 0.0 && p < 1.0) {
        return f64::NAN;
    }
    if p < normal::cdf(-delta) {
        return -quantile(1.0 - p, df, -delta);
    }
    let cdf = from_zero(df, delta);
    let mut hi = 2.0 * delta.abs() + 10.0;
    while cdf(hi) < p {
        hi *= 2.0;
    }
    bisect(0.0, hi, |t| t > 0.0 && cdf(t) < p)
}

/// K such that mean + K sd covers the proportion `coverage` of a normal population
/// with confidence `cc`. ProUCL reads tables up to n = 30 and approximates above.
pub fn tolerance_factor(n: usize, cc: f64, coverage: f64) -> Result<f64> {
    if n < 2 || !(cc > 0.0 && cc < 1.0 && coverage > 0.0 && coverage < 1.0) {
        return err("The tolerance factor needs n >= 2 and levels between 0 and 1.");
    }
    let root_n = (n as f64).sqrt();
    Ok(quantile(cc, n as f64 - 1.0, normal::quantile(coverage) * root_n) / root_n)
}
