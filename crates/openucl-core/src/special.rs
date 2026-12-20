//! Special functions behind the distributions. Lanczos log-gamma; regularized
//! incomplete gamma by series and modified Lentz continued fraction (TG §2.2.2.2
//! cites AS 239, Shea 1988); digamma and trigamma of Choi and Wette (1969), used
//! for the gamma MLE (TG eq. 2-23..2-26). Arguments outside the domain give NaN.

const TINY: f64 = 1e-300;

fn away_from_zero(v: f64) -> f64 {
    if v.abs() < TINY { TINY } else { v }
}

/// ln Γ(x), x > 0 (Lanczos).
pub fn ln_gamma(x: f64) -> f64 {
    const COEFFICIENTS: [f64; 6] = [
        76.18009172947146,
        -86.50532032941677,
        24.01409824083091,
        -1.231739572450155,
        0.1208650973866179e-2,
        -0.5395239384953e-5,
    ];
    let tmp = x + 5.5 - (x + 0.5) * (x + 5.5).ln();
    let mut series = 1.000000000190015;
    let mut y = x;
    for c in COEFFICIENTS {
        y += 1.0;
        series += c / y;
    }
    -tmp + (2.5066282746310005 * series / x).ln()
}

/// Regularized lower incomplete gamma P(a, x), a > 0, x >= 0.
pub fn gamma_p(a: f64, x: f64) -> f64 {
    if x.is_nan() || x < 0.0 || a <= 0.0 {
        f64::NAN
    } else if x == 0.0 {
        0.0
    } else if x < a + 1.0 {
        gamma_p_series(a, x)
    } else {
        1.0 - gamma_q_fraction(a, x)
    }
}

/// Regularized upper incomplete gamma Q(a, x) = 1 - P(a, x).
pub fn gamma_q(a: f64, x: f64) -> f64 {
    // The fraction directly in the upper tail, so that small p-values keep their digits.
    if a > 0.0 && x >= a + 1.0 { gamma_q_fraction(a, x) } else { 1.0 - gamma_p(a, x) }
}

fn gamma_p_series(a: f64, x: f64) -> f64 {
    let mut ap = a;
    let mut term = 1.0 / a;
    let mut sum = term;
    for _ in 1..1000 {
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
    for i in 1..1000 {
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

/// Digamma Ψ(k), k > 0 (TG eq. 2-23/2-25).
pub fn digamma(k: f64) -> f64 {
    if k.is_nan() || k <= 0.0 {
        return f64::NAN;
    }
    if k < 8.0 {
        // Recurrence from the asymptotic region: Ψ(k) = Ψ(k+m) - Σ 1/(k+j).
        let m = (8.0 - k).ceil();
        return (0..m as u32).rev().fold(digamma(k + m), |psi, j| psi - 1.0 / (k + j as f64));
    }
    let k2 = k * k;
    k.ln() - (1.0 + (1.0 - (1.0 / 10.0 - 1.0 / k2) / k2) / (6.0 * k)) / (2.0 * k)
}

/// Trigamma Ψ′(k), k > 0 (TG eq. 2-24/2-26).
pub fn trigamma(k: f64) -> f64 {
    if k.is_nan() || k <= 0.0 {
        return f64::NAN;
    }
    if k < 8.0 {
        let m = (8.0 - k).ceil();
        return (0..m as u32).rev().fold(trigamma(k + m), |tri, j| {
            let kj = k + j as f64;
            tri + 1.0 / (kj * kj)
        });
    }
    let k2 = k * k;
    (1.0 + (1.0 + (1.0 - (1.0 / 5.0 - 1.0 / (7.0 * k2)) / k2) / (3.0 * k)) / (2.0 * k)) / k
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
