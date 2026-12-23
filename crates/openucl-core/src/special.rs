//! Special functions behind the distributions. Log-gamma; regularized
//! incomplete gamma by series and modified Lentz continued fraction (TG §2.2.2.2
//! cites AS 239, Shea 1988); digamma and trigamma of Choi and Wette (1969), used
//! for the gamma MLE (TG eq. 2-23..2-26). Arguments outside the domain give NaN.

const TINY: f64 = 1e-300;

fn away_from_zero(v: f64) -> f64 {
    if v.abs() < TINY { TINY } else { v }
}

/// From here the asymptotic series below reach the last digits of f64.
const FAR: f64 = 15.0;

/// ln Γ(x), x > 0: Stirling's series, reached by recurrence.
pub fn ln_gamma(x: f64) -> f64 {
    let (mut product, mut y) = (1.0, x);
    while y < FAR {
        product *= y;
        y += 1.0;
    }
    let y2 = y * y;
    let series = (1.0 / 12.0
        - (1.0 / 360.0 - (1.0 / 1260.0 - (1.0 / 1680.0 - 1.0 / (1188.0 * y2)) / y2) / y2) / y2)
        / y;
    (y - 0.5) * y.ln() - y + 0.5 * std::f64::consts::TAU.ln() + series - product.ln()
}

/// Regularized lower incomplete gamma P(a, x), a > 0, x >= 0.
pub fn gamma_p(a: f64, x: f64) -> f64 {
    if x.is_nan() || x < 0.0 || a <= 0.0 {
        f64::NAN
    } else if x == 0.0 {
        0.0
    } else if a > LARGE {
        gamma_large(a, x, -1.0)
    } else if x < a + 1.0 {
        gamma_p_series(a, x)
    } else {
        1.0 - gamma_q_fraction(a, x)
    }
}

/// Regularized upper incomplete gamma Q(a, x) = 1 - P(a, x).
pub fn gamma_q(a: f64, x: f64) -> f64 {
    // Directly in the upper tail, so that small p-values keep their digits.
    if a > LARGE && x > 0.0 {
        gamma_large(a, x, 1.0)
    } else if a > 0.0 && x >= a + 1.0 {
        gamma_q_fraction(a, x)
    } else {
        1.0 - gamma_p(a, x)
    }
}

/// From this shape on the sums below need too many terms and lose digits.
const LARGE: f64 = 1e5;

/// Terms the sums below need near x = a, where they are most: they grow as the root of the shape.
fn terms(a: f64) -> usize {
    1000 + (20.0 * a.sqrt()) as usize
}

/// Q(a, x), or P(a, x) with `side` -1, for a large shape: Temme's uniform expansion (1979) to its
/// first term, with an error under 1e-10 from a = 1e5 on.
fn gamma_large(a: f64, x: f64, side: f64) -> f64 {
    let mu = (x - a) / a;
    // mu - ln(1 + mu); by its series near 0, where the difference loses digits.
    let half_square = if mu.abs() < 0.01 {
        (2..12).rev().fold(0.0, |sum, k| 1.0 / k as f64 - mu * sum) * mu * mu
    } else {
        mu - mu.ln_1p()
    };
    let eta = (2.0 * half_square).sqrt().copysign(mu);
    let first = -1.0 / 3.0 + eta * (1.0 / 12.0 + eta * (-2.0 / 135.0 + eta / 864.0));
    let correction = (-a * half_square).exp() / (std::f64::consts::TAU * a).sqrt() * first;
    0.5 * erfc(side * eta * (0.5 * a).sqrt()) + side * correction
}

fn gamma_p_series(a: f64, x: f64) -> f64 {
    let mut ap = a;
    let mut term = 1.0 / a;
    let mut sum = term;
    for _ in 1..terms(a) {
        ap += 1.0;
        term *= x / ap;
        sum += term;
        if term.abs() < sum.abs() * 1e-16 {
            break;
        }
    }
    sum * (-x + a * x.ln() - ln_gamma(a)).exp()
}

fn gamma_q_fraction(a: f64, x: f64) -> f64 {
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..terms(a) {
        let i = i as f64;
        let an = -i * (i - a);
        b += 2.0;
        d = 1.0 / away_from_zero(an * d + b);
        c = away_from_zero(b + an / c);
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 1e-16 {
            break;
        }
    }
    (-x + a * x.ln() - ln_gamma(a)).exp() * h
}

/// Digamma Ψ(k), k > 0 (TG eq. 2-23/2-25, with one term more).
pub fn digamma(k: f64) -> f64 {
    if k.is_nan() || k <= 0.0 {
        return f64::NAN;
    }
    if k < FAR {
        // Recurrence from the asymptotic region: Ψ(k) = Ψ(k+m) - Σ 1/(k+j).
        let m = (FAR - k).ceil();
        return (0..m as u32).rev().fold(digamma(k + m), |psi, j| psi - 1.0 / (k + j as f64));
    }
    let k2 = k * k;
    k.ln() - (1.0 + (1.0 - (1.0 / 10.0 - (1.0 / 21.0 - 1.0 / (20.0 * k2)) / k2) / k2) / (6.0 * k)) / (2.0 * k)
}

/// Trigamma Ψ′(k), k > 0 (TG eq. 2-24/2-26).
pub fn trigamma(k: f64) -> f64 {
    if k.is_nan() || k <= 0.0 {
        return f64::NAN;
    }
    if k < FAR {
        let m = (FAR - k).ceil();
        return (0..m as u32).rev().fold(trigamma(k + m), |tri, j| {
            let kj = k + j as f64;
            tri + 1.0 / (kj * kj)
        });
    }
    let k2 = k * k;
    (1.0 + (1.0 + (1.0 - (1.0 / 5.0 - (1.0 / 7.0 - 1.0 / (5.0 * k2)) / k2) / k2) / (3.0 * k)) / (2.0 * k)) / k
}

/// Complementary error function: erfc(x) = Q(1/2, x²).
pub(crate) fn erfc(x: f64) -> f64 {
    if x < 0.0 { 2.0 - erfc(-x) } else { gamma_q(0.5, x * x) }
}

/// Regularized incomplete beta I_x(a, b), a, b > 0.
pub fn beta_i(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        front * beta_fraction(x, a, b) / a
    } else {
        1.0 - front * beta_fraction(1.0 - x, b, a) / b
    }
}

fn beta_fraction(x: f64, a: f64, b: f64) -> f64 {
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 / away_from_zero(1.0 - qab * x / qap);
    let mut h = d;
    for i in 1..=300 {
        let i = i as f64;
        let m2 = 2.0 * i;
        let even = i * (b - i) * x / ((qam + m2) * (a + m2));
        d = 1.0 / away_from_zero(1.0 + even * d);
        c = away_from_zero(1.0 + even / c);
        h *= d * c;
        let odd = -(a + i) * (qab + i) * x / ((a + m2) * (qap + m2));
        d = 1.0 / away_from_zero(1.0 + odd * d);
        c = away_from_zero(1.0 + odd / c);
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 3e-16 {
            break;
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed forms, and R at the shapes where the series takes over.
    #[test]
    fn gamma_functions_to_the_last_digits() {
        let pi = std::f64::consts::PI;
        for (found, exact) in [
            (digamma(0.5), -1.9635100260214235),
            (digamma(8.3), 2.0548066370078493),
            (trigamma(1.0), pi * pi / 6.0),
            (ln_gamma(0.5), pi.sqrt().ln()),
            (ln_gamma(11.0), 3628800f64.ln()),
            (ln_gamma(150.5), 602.5139548705853),
        ] {
            assert!((found / exact - 1.0).abs() < 1e-13, "{found} != {exact}");
        }
        assert!(ln_gamma(1.0).abs() < 1e-14 && ln_gamma(2.0).abs() < 1e-14);
    }
}
