//! UCLs of the mean for data with nondetects (TG §4.6-4.7).

use crate::censored::{KaplanMeier, Ros};
use crate::gamma::bias_corrected_shape;
use crate::rng::SeededRng;
use crate::sample::{mean, ordered, sorted};
use crate::ucl::{Bootstrap, GammaLimits, Ucls, bca, chebyshev, check_confidence};
use crate::{Observation, Result, err, land, normal, student_t};

#[derive(Debug, Clone, PartialEq)]
pub struct NdUcls {
    pub km: KaplanMeier,
    /// KM mean + t(n-1) SE (TG eq. 4-1..4-2).
    pub km_t: f64,
    pub km_z: f64,
    pub km_chebyshev: f64,
    /// Bootstrap of the (value, flag) pairs.
    pub km_percentile_bootstrap: f64,
    pub km_bca_bootstrap: f64,
    /// TG §4.7.
    pub km_bootstrap_t: f64,
    pub km_gamma: Option<KmGamma>,
    pub km_lognormal: Option<KmLognormal>,
    /// The uncensored UCLs on the data imputed by LROS and by GROS, or why there are none.
    pub lros: Result<Ucls>,
    pub gros: Result<Ucls>,
    /// Nondetects that GROS raised to its floor.
    pub gros_raised: usize,
}

/// Gamma UCLs on the KM estimates (TG §4.6.2). Like ProUCL 5.2's output they use the
/// bias-corrected shape; TG Table 4-4 still shows the older ones with k hat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KmGamma {
    /// KM mean² / KM variance.
    pub k_hat: f64,
    pub k_star: f64,
    pub limits: GammaLimits,
}

/// H-UCL on the KM estimates of the logged data, detection limits logged too (TG §4.6.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KmLognormal {
    pub mean_log: f64,
    pub sd_log: f64,
    pub h: f64,
    pub h_ucl: f64,
}

impl NdUcls {
    pub fn compute(observations: &[Observation], cc: f64, bootstrap: Bootstrap) -> Result<Self> {
        let n = observations.len();
        if n < 3 {
            return err("UCL computation requires at least 3 observations.");
        }
        check_confidence(cc)?;
        if observations.iter().filter(|o| !o.nondetect).count() < 2 {
            return err("ROS/KM UCLs require at least 2 detected observations.");
        }
        let alpha = 1.0 - cc;
        let km = KaplanMeier::compute(observations)?;

        let mut rng = SeededRng::new(bootstrap.seed);
        let mut means = Vec::with_capacity(bootstrap.runs);
        let mut pivots = Vec::with_capacity(bootstrap.runs);
        let mut resample = observations.to_vec();
        for _ in 0..bootstrap.runs {
            // A resample made only of nondetects has no KM estimate and is drawn again.
            // With 2 or more detects in the data its probability stays below e^-2.
            let estimate = loop {
                resample.fill_with(|| observations[rng.next_index(n)]);
                if let Ok(estimate) = KaplanMeier::compute(&resample) {
                    break estimate;
                }
            };
            means.push(estimate.mean);
            pivots.push(if estimate.se > 0.0 { (estimate.mean - km.mean) / estimate.se } else { 0.0 });
        }
        let means = sorted(&means);

        // With 2 or more detects every leave-one-out sample keeps at least one.
        let jackknife = (0..n)
            .map(|i| {
                let mut reduced = observations.to_vec();
                reduced.remove(i);
                KaplanMeier::compute(&reduced).map(|e| e.mean)
            })
            .collect::<Result<Vec<f64>>>()?;

        let gros = Ros::gamma(observations);
        Ok(Self {
            km,
            km_t: km.mean + student_t::quantile(cc, n as f64 - 1.0) * km.se,
            km_z: km.mean + normal::quantile(cc) * km.se,
            km_chebyshev: chebyshev(km.mean, km.se, cc),
            km_percentile_bootstrap: ordered(&means, 1.0 - alpha),
            km_bca_bootstrap: bca(&means, km.mean, mean(&jackknife), jackknife.iter().copied(), alpha),
            km_bootstrap_t: km.mean - ordered(&sorted(&pivots), alpha) * km.se,
            km_gamma: km_gamma(&km, n, alpha),
            km_lognormal: km_lognormal(observations, cc),
            lros: Ros::lognormal(observations).and_then(|r| Ucls::compute(&r.data, cc, bootstrap)),
            gros_raised: gros.as_ref().map_or(0, |r| r.raised),
            gros: gros.and_then(|r| Ucls::compute(&r.data, cc, bootstrap)),
        })
    }
}

/// The data may hold values <= 0: only the KM estimates must be positive (TG §4.6.2 note).
fn km_gamma(km: &KaplanMeier, n: usize, alpha: f64) -> Option<KmGamma> {
    if !(km.mean > 0.0 && km.sd > 0.0) {
        return None;
    }
    let k_hat = (km.mean / km.sd).powi(2);
    let k_star = bias_corrected_shape(k_hat, n);
    Some(KmGamma { k_hat, k_star, limits: GammaLimits::new(km.mean, k_star, n, alpha) })
}

fn km_lognormal(observations: &[Observation], cc: f64) -> Option<KmLognormal> {
    if observations.iter().any(|o| o.value <= 0.0) {
        return None;
    }
    let logs: Vec<Observation> =
        observations.iter().map(|o| Observation { value: o.value.ln(), ..*o }).collect();
    let km = KaplanMeier::compute(&logs).ok()?;
    let h = land::critical_h(logs.len(), km.sd, cc).ok()?;
    let h_ucl = land::h_ucl(km.mean, km.sd, logs.len(), h);
    Some(KmLognormal { mean_log: km.mean, sd_log: km.sd, h, h_ucl })
}
