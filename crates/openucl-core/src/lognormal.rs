//! Historical lognormal methods (MVUE, Chebyshev on the MVUE) and Hall's bootstrap.

use crate::rng::SeededRng;
use crate::sample::{mean, ordered, sorted, standard_deviation, third_central_moment};
use crate::ucl::{Bootstrap, chebyshev_factor, check_confidence};
use crate::{Result, err};

/// Finney's g function g_m(z), summed until its terms vanish (TG eq. 2-14).
fn finney_g(m: f64, z: f64) -> f64 {
    let mut sum = 1.0 + m * z / (m + 1.0);
    let (mut ln_products, mut ln_factorial) = (0.0, 0.0);
    for p in 2..1000 {
        let pf = p as f64;
        ln_products += (m + 2.0 * pf).ln();
        ln_factorial += pf.ln();
        let ln_term = 2.0 * pf * m.ln() + (m + 2.0 * pf).ln() + pf * z.abs().ln()
            - (m.ln() + (m + 2.0).ln() + ln_products + pf * (m + 1.0).ln() + ln_factorial);
        let term = ln_term.exp();
        if term == 0.0 {
            break;
        }
        sum += if z > 0.0 || p % 2 == 1 { term } else { -term };
    }
    sum
}

/// Minimum variance unbiased estimates for lognormal data (Finney; Bradu and Mundlak 1970).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mvue {
    /// TG eq. 2-14.
    pub mean: f64,
    /// TG eq. 2-15; NaN when the variance estimate is not positive.
    pub sd: f64,
    /// Standard error of the mean estimate (TG eq. 2-16); NaN as above.
    pub se: f64,
}

impl Mvue {
    pub fn new(mean_log: f64, sd_log: f64, n: usize) -> Result<Self> {
        if n < 2 {
            return err("The lognormal MVUE requires at least 2 observations.");
        }
        let (m, s2) = (n as f64 - 1.0, sd_log * sd_log);
        let g_mean = finney_g(m, s2 / 2.0);
        let g_shrunk = finney_g(m, s2 * (m - 1.0) / m);
        let root = |v: f64| if v > 0.0 { v.sqrt() } else { f64::NAN };
        let scale = (2.0 * mean_log).exp();
        Ok(Self {
            mean: mean_log.exp() * g_mean,
            sd: root(scale * (finney_g(m, 2.0 * s2) - g_shrunk)),
            se: root(scale * (g_mean * g_mean - g_shrunk)),
        })
    }

    /// Chebyshev UCL on the MVUE of the mean (TG eq. 2-47).
    pub fn chebyshev_ucl(&self, cc: f64) -> f64 {
        self.mean + chebyshev_factor(1.0 - cc) * self.se
    }
}

/// Hall's bootstrap UCL (TG eq. 2-63..2-64).
pub fn hall_bootstrap(data: &[f64], cc: f64, bootstrap: Bootstrap) -> Result<f64> {
    if data.len() < 3 {
        return err("Hall's bootstrap requires at least 3 observations.");
    }
    check_confidence(cc)?;
    let n = data.len() as f64;
    let (m, sd) = (mean(data), standard_deviation(data));
    if sd.is_nan() || sd <= 0.0 {
        return err("Hall's bootstrap requires a nonzero standard deviation.");
    }
    let mut rng = SeededRng::new(bootstrap.seed);
    let mut resample = vec![0.0; data.len()];
    let q: Vec<f64> = (0..bootstrap.runs)
        .map(|_| {
            resample.fill_with(|| data[rng.next_index(data.len())]);
            let (bm, bsd) = (mean(&resample), standard_deviation(&resample));
            if bsd == 0.0 {
                return 0.0; // the same value drawn n times
            }
            let k3 = third_central_moment(&resample) / bsd.powi(3);
            let w = (bm - m) / bsd;
            w + k3 * w * w / 3.0 + k3 * k3 * w * w * w / 27.0 + k3 / (6.0 * n)
        })
        .collect();
    let q = ordered(&sorted(&q), 1.0 - cc);
    let k3 = third_central_moment(data) / sd.powi(3);
    // 3 (root - 1) / k3, written so that it holds for symmetric data (k3 = 0) too.
    let shifted = q - k3 / (6.0 * n);
    let root = (1.0 + k3 * shifted).cbrt();
    let w = 3.0 * shifted / (root * root + root + 1.0);
    Ok(m - w * sd)
}
