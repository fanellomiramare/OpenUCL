//! UCLs of the mean for data without nondetects (TG §2.4).

use crate::format::significant;
use crate::gamma::{GammaMle, chi_square_quantile};
use crate::rng::SeededRng;
use crate::sample::{mean, ordered, sorted, standard_deviation, third_central_moment};
use crate::{Result, err, normal, student_t};

/// Number of bootstrap runs and seed of the generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bootstrap {
    pub runs: usize,
    pub seed: u64,
}

impl Default for Bootstrap {
    fn default() -> Self {
        Self { runs: 2000, seed: 381 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ucls {
    pub mean: f64,
    pub sd: f64,
    /// k3 hat = third central moment / s³ (TG eq. 2-38/2-43).
    pub skewness: f64,
    /// TG eq. 2-32; also the jackknife UCL, which equals it for a mean.
    pub student_t: f64,
    /// Johnson's modified t (TG eq. 2-37).
    pub modified_t: f64,
    /// TG eq. 2-40.
    pub clt: f64,
    /// Chen's adjusted CLT (TG eq. 2-42).
    pub adjusted_clt: f64,
    /// TG eq. 2-46.
    pub chebyshev: f64,
    /// Absent when the data allow no gamma fit.
    pub gamma: Option<GammaUcls>,
    /// TG eq. 2-54..2-56.
    pub standard_bootstrap: f64,
    /// TG eq. 2-57.
    pub percentile_bootstrap: f64,
    /// TG eq. 2-58..2-61.
    pub bca_bootstrap: f64,
    /// TG eq. 2-62.
    pub bootstrap_t: f64,
}

/// Gamma UCLs: fitted shape, then approximate and adjusted limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GammaUcls {
    pub fit: GammaMle,
    pub limits: GammaLimits,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GammaLimits {
    pub chi2_approximate: f64,
    /// TG eq. 2-34; ProUCL: "use when n>=50".
    pub approximate: f64,
    /// TG eq. 2-35; ProUCL: "use when n<50". Absent without a tabulated level.
    pub adjusted: Option<AdjustedGamma>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdjustedGamma {
    /// Adjusted level of significance β (TG Table 2-2).
    pub beta: f64,
    pub chi2: f64,
    pub ucl: f64,
}

impl GammaLimits {
    /// Limits for a mean estimated with shape `k_star` on `n` observations (ν = 2 n k*).
    pub(crate) fn new(mean: f64, k_star: f64, n: usize, alpha: f64) -> Self {
        let nu = 2.0 * n as f64 * k_star;
        let chi2_approximate = chi_square_quantile(alpha, nu);
        // Table 2-2 prints β = 0.0000 for alpha = 0.01, n = 5: no adjusted UCL there.
        let adjusted = adjusted_significance(alpha, n).filter(|beta| *beta > 0.0).map(|beta| {
            let chi2 = chi_square_quantile(beta, nu);
            AdjustedGamma { beta, chi2, ucl: nu * mean / chi2 }
        });
        Self { chi2_approximate, approximate: nu * mean / chi2_approximate, adjusted }
    }
}

pub(crate) fn check_confidence(cc: f64) -> Result<()> {
    if (0.5..1.0).contains(&cc) { Ok(()) } else { err("the confidence coefficient must be in [0.5, 1).") }
}

impl Ucls {
    pub fn compute(data: &[f64], cc: f64, bootstrap: Bootstrap) -> Result<Self> {
        let n = data.len();
        if n < 3 {
            return err("UCL computation requires at least 3 observations.");
        }
        check_confidence(cc)?;
        let alpha = 1.0 - cc;
        let nf = n as f64;
        let (mean, sd) = (mean(data), standard_deviation(data));
        if sd.is_nan() || sd <= 0.0 {
            return err(format!(
                "all {n} values are identical ({}): UCLs are not defined without variability.",
                significant(mean, 6)
            ));
        }
        let se = sd / nf.sqrt();
        let mu3 = third_central_moment(data);
        let skewness = mu3 / sd.powi(3);
        let z = normal::quantile(cc);
        let t = student_t::quantile(cc, nf - 1.0);

        // Near-constant data can leave ln(mean) <= mean(ln x): then no gamma fit.
        let gamma = GammaMle::fit(data)
            .ok()
            .map(|fit| GammaUcls { fit, limits: GammaLimits::new(mean, fit.k_star, n, alpha) });
        let boot = bootstrap_ucls(data, mean, sd, alpha, bootstrap);

        Ok(Self {
            mean,
            sd,
            skewness,
            student_t: mean + t * se,
            modified_t: mean + mu3 / (6.0 * sd * sd * nf) + t * se,
            clt: mean + z * se,
            adjusted_clt: mean + (z + skewness * (1.0 + 2.0 * z * z) / (6.0 * nf.sqrt())) * se,
            chebyshev: chebyshev(mean, se, cc),
            gamma,
            standard_bootstrap: boot.standard,
            percentile_bootstrap: boot.percentile,
            bca_bootstrap: boot.bca,
            bootstrap_t: boot.t,
        })
    }
}

pub(crate) fn chebyshev_factor(alpha: f64) -> f64 {
    (1.0 / alpha - 1.0).sqrt()
}

/// Chebyshev UCL of a mean with standard error `se` (TG eq. 2-46).
pub fn chebyshev(mean: f64, se: f64, cc: f64) -> f64 {
    mean + chebyshev_factor(1.0 - cc) * se
}

/// A resample of one value repeated has no spread: what rounding leaves of it, over this part of
/// the spread of the data, would make its t statistic millions.
pub(crate) const NO_SPREAD: f64 = 1e-9;

struct BootstrapUcls {
    standard: f64,
    percentile: f64,
    bca: f64,
    t: f64,
}

fn bootstrap_ucls(data: &[f64], mean_all: f64, sd: f64, alpha: f64, options: Bootstrap) -> BootstrapUcls {
    let nf = data.len() as f64;
    let mut rng = SeededRng::new(options.seed);
    let mut resample = vec![0.0; data.len()];
    let (means, pivots): (Vec<f64>, Vec<f64>) = (0..options.runs)
        .map(|_| {
            resample.fill_with(|| data[rng.next_index(data.len())]);
            let (m, spread) = (mean(&resample), standard_deviation(&resample));
            let pivot = if spread > NO_SPREAD * sd { nf.sqrt() * (m - mean_all) / spread } else { 0.0 };
            (m, pivot)
        })
        .unzip();
    let (means, pivots) = (sorted(&means), sorted(&pivots));

    let total: f64 = data.iter().sum();
    let leave_one_out = data.iter().map(|v| (total - v) / (nf - 1.0));
    BootstrapUcls {
        standard: mean_all + normal::quantile(1.0 - alpha) * standard_deviation(&means),
        percentile: ordered(&means, 1.0 - alpha),
        // The mean of the leave-one-out means is the sample mean.
        bca: bca(&means, mean_all, mean_all, leave_one_out, alpha),
        t: mean_all - ordered(&pivots, alpha) * sd / nf.sqrt(),
    }
}

/// Bias-corrected accelerated limit (TG eq. 2-58..2-61) from the ordered bootstrap
/// estimates, the point estimate, and the jackknife estimates with their mean.
pub(crate) fn bca(
    ordered_estimates: &[f64],
    point: f64,
    jackknife_mean: f64,
    jackknife: impl Iterator<Item = f64>,
    alpha: f64,
) -> f64 {
    let runs = ordered_estimates.len() as f64;
    // Estimates equal to the point but for the rounding are not below it, or the limit would change
    // with the unit of the data.
    let [first, last] = [ordered_estimates[0], ordered_estimates[ordered_estimates.len() - 1]];
    let rounding = 1e-12 * first.abs().max(last.abs());
    let below = ordered_estimates.partition_point(|m| *m < point - rounding) as f64;
    // The normal quantile is infinite at 0 and 1.
    let z0 = if below == 0.0 {
        -6.0
    } else if below == runs {
        6.0
    } else {
        normal::quantile(below / runs)
    };
    let (cubes, squares) = jackknife.fold((0.0, 0.0), |(c, s), m| {
        let d = jackknife_mean - m;
        (c + d * d * d, s + d * d)
    });
    let acceleration = if squares > 0.0 { cubes / (6.0 * squares.powf(1.5)) } else { 0.0 };
    let shifted = z0 + normal::quantile(1.0 - alpha);
    let level = normal::cdf(z0 + shifted / (1.0 - acceleration * shifted));
    ordered(ordered_estimates, level.clamp(1.0 / runs, 1.0 - 1.0 / runs))
}

/// Adjusted level of significance β of TG Table 2-2: linear in n up to n = 40, then in
/// 1/n towards β = alpha. None when `alpha` is not 0.10, 0.05 or 0.01.
pub fn adjusted_significance(alpha: f64, n: usize) -> Option<f64> {
    const N: [f64; 4] = [5.0, 10.0, 20.0, 40.0];
    const TABLE: [(f64, [f64; 4]); 3] = [
        (0.01, [0.0000, 0.0015, 0.0046, 0.0070]),
        (0.05, [0.0086, 0.0267, 0.0380, 0.0440]),
        (0.10, [0.0432, 0.0724, 0.0866, 0.0934]),
    ];
    let (level, beta) = TABLE.into_iter().find(|(level, _)| (alpha - level).abs() < 1e-9)?;
    let n = (n as f64).max(N[0]);
    Some(match N.iter().position(|row| n <= *row) {
        Some(0) => beta[0],
        Some(i) => beta[i - 1] + (n - N[i - 1]) / (N[i] - N[i - 1]) * (beta[i] - beta[i - 1]),
        None => level - (level - beta[3]) * N[3] / n,
    })
}
