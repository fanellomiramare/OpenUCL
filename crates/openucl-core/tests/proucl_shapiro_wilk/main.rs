//! How ProUCL 5.2 computes Shapiro-Wilk (docs/differences-from-proucl.md). The program does not use
//! it: this is the evidence for what we write about ProUCL.

mod sw1965;

use openucl_core::normal;

// AS 181, Applied Statistics 31 (1982) 176-180, WEXT for n > 20: lambda, mean and sd of
// (1 - W)^lambda as polynomials in ln(n) - 5. As printed; ProUCL evaluates WE with 6 terms.
const AS181_LAMBDA: [f64; 6] = [0.480385, 0.318828, 0.0, -0.0241665, 0.00879701, 0.002989646];
const AS181_MEAN: [f64; 6] = [-1.91487, -1.37888, -0.04183209, 0.1066339, -0.03513666, -0.01504614];
const AS181_SD: [f64; 7] = [-3.73538, -1.015807, -0.331885, 0.1773538, -0.01638782, -0.03215018, 0.003852646];

/// W, with the 1965 weights up to n = 50 and AS 181 above; then its p-value too.
fn shapiro_wilk(data: &[f64]) -> (f64, Option<f64>) {
    let n = data.len();
    let mut x = data.to_vec();
    x.sort_by(f64::total_cmp);
    let mean = x.iter().sum::<f64>() / n as f64;
    let ss: f64 = x.iter().map(|v| (v - mean).powi(2)).sum();
    let a = if n <= 50 { sw1965::WEIGHTS[n - 2].to_vec() } else { as181_weights(n) };
    let cross: f64 = a.iter().enumerate().map(|(i, v)| v * (x[n - 1 - i] - x[i])).sum();
    let w = cross * cross / ss;
    let p = (n > 50).then(|| {
        let u = (n as f64).ln() - 5.0;
        let poly = |c: &[f64]| c.iter().rev().fold(0.0, |sum, c| sum * u + c);
        let (mu, sigma) = (poly(&AS181_MEAN).exp(), poly(&AS181_SD).exp());
        1.0 - normal::cdf(((1.0 - w).powf(poly(&AS181_LAMBDA)) - mu) / sigma)
    });
    (w, p)
}

/// AS 181 weights (WCOEF) with Blom's scores in place of AS 177, as ProUCL: the largest is
/// the square root of Royston's g(n), the others are proportional to the scores.
fn as181_weights(n: usize) -> Vec<f64> {
    let nf = n as f64;
    let scores: Vec<f64> =
        (0..n / 2).map(|i| normal::quantile((nf - i as f64 - 0.375) / (nf + 0.25))).collect();
    let an = if n <= 20 { nf - 1.0 } else { nf };
    let a1_squared = ((6.0 * an + 7.0).ln() - (6.0 * an + 13.0).ln()
        + 0.5 * (1.0 + (an - 2.0) * (an + 1.0).ln() - (an - 1.0) * (an + 2.0).ln()))
    .exp();
    let rest: f64 = scores[1..].iter().map(|m| 2.0 * m * m).sum();
    let scale = ((1.0 - 2.0 * a1_squared) / rest).sqrt();
    let mut a: Vec<f64> = scores.iter().map(|m| m * scale).collect();
    a[0] = a1_squared.sqrt();
    a
}

/// ProUCL 5.2's Shapiro-Wilk (decision #94) against its live output: the 1965 table
/// up to n = 50 (run M on SuperFund, run K on the Oahu detects), AS 181 above (silver, n = 56).
#[test]
fn shapiro_wilk_as_proucl_matches_its_output() {
    let aluminum = [
        6280., 3830., 3900., 5130., 9310., 15300., 9730., 7840., 10400., 16200., 6350., 10700., 15400.,
        12500., 2850., 9040., 2700., 1710., 3430., 6790., 11600., 4110., 7230., 4610.,
    ];
    let iron = [
        4600., 4330., 13000., 4300., 11300., 18700., 10000., 8900., 12400., 18200., 7340., 10900., 14400.,
        11800., 4090., 15300., 6030., 3060., 4470., 9230.,
    ];
    let vanadium =
        [12., 8.4, 11., 9., 22., 32., 19., 17., 21., 32., 15., 21., 28., 25., 8., 24., 11., 7.2, 8.1, 16.];
    let oahu = [0.5, 0.5, 0.5, 0.6, 0.7, 0.7, 0.9, 1.5, 1.7, 2.8, 3.2];
    for (x, expected) in
        [(&aluminum[..], 0.9391002), (&iron, 0.9360343), (&vanadium, 0.9245089), (&oahu, 0.7767117)]
    {
        let (w, p) = shapiro_wilk(x);
        assert!((w - expected).abs() < 5e-7, "W {w} expected {expected}");
        assert_eq!(p, None);
    }
    // The 5% critical value that ProUCL prints for aluminum.
    assert_eq!(sw1965::CRITICAL[aluminum.len() - 3][2], 0.916);

    let silver: Vec<f64> =
        "0.1 0.1 0.1 0.1 0.2 0.2 0.2 0.2 0.2 0.3 0.5 0.5 0.7 0.8 1 1 1 1 1 1 1 1 1 1 1 1 1 1.2 1.4 \
                            1.5 2 2 2 2 2 2.5 2.7 3.2 4.4 5 5 5 5 6 10 10 10 10 10 10 20 20 20 25 90 560"
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
    let logs = |x: &[f64]| x.iter().map(|v| v.ln()).collect::<Vec<_>>();
    let without_560 = &silver[..55];
    for (x, expected_w, expected_p) in [
        (silver.clone(), 0.2058465, None),
        (logs(&silver), 0.9512797, Some(0.0464454)),
        (without_560.to_vec(), 0.4256735, None),
        (logs(without_560), 0.9589167, Some(0.1141161)),
    ] {
        let (w, p) = shapiro_wilk(&x);
        assert!((w - expected_w).abs() < 5e-7, "W {w} expected {expected_w}");
        if let Some(expected) = expected_p {
            // ProUCL's p differs by up to 4e-7 (single precision in AS 181).
            assert!((p.unwrap() - expected).abs() < 5e-7, "p {p:?} expected {expected}");
        }
    }
}
