//! Tests of the mean or median against a comparison value Cs (TG §6.6).

use crate::sample::{average_ranks, mean, standard_deviation};
use crate::special::beta_i;
use crate::{Alternative, Observation, Result, Test, err};

/// Student's t test of the mean (TG §6.6.1).
pub fn t_test(data: &[f64], cs: f64, alternative: Alternative) -> Result<Test> {
    let n = data.len() as f64;
    if data.len() < 2 {
        return err("The t test requires at least 2 observations.");
    }
    let sd = standard_deviation(data);
    if sd <= 0.0 {
        return err("The t test is not defined for identical values.");
    }
    Ok(Test::t((mean(data) - cs) / (sd / n.sqrt()), n - 1.0, alternative))
}

/// Exact sign test of the median (TG §6.6.3); values equal to Cs are left out, and so are
/// the nondetects not below it. The statistic is the number of values on the side of the
/// alternative.
pub fn sign_test(data: &[Observation], cs: f64, alternative: Alternative) -> Result<Test> {
    let above = data.iter().filter(|o| !o.nondetect && o.value > cs).count();
    let below = data.iter().filter(|o| o.value < cs).count();
    if above + below == 0 {
        return err("Sign test: no observation is known to be above or below the comparison value.");
    }
    let (count, others) = match alternative {
        Alternative::Greater => (above, below),
        Alternative::Less => (below, above),
    };
    // P(Bin(above + below, 1/2) >= count)
    let p_value = if count == 0 { 1.0 } else { beta_i(0.5, count as f64, others as f64 + 1.0) };
    Ok(Test { statistic: count as f64, df: None, p_value })
}

/// Up to this many nonzero differences the signed-rank p-value is exact (0.3 s here);
/// above it the normal approximation of TG eq. 6-4 is used. ProUCL switches above 20.
const SIGNED_RANK_EXACT_MAX: usize = 1000;

/// Wilcoxon signed-rank test of the median (TG §6.6.4), with half the detection limit for
/// the nondetects; the statistic is T+.
pub fn signed_rank_test(data: &[Observation], cs: f64, alternative: Alternative) -> Result<Test> {
    let data: Vec<f64> = data.iter().map(|o| if o.nondetect { 0.5 * o.value } else { o.value }).collect();
    // 0.3 - 0.2 and 0.2 - 0.1 are ties but differ in the last binary digit.
    let tolerance = 1e-14 * data.iter().fold(cs.abs(), |m, v| m.max(v.abs()));
    let differences: Vec<f64> = data.iter().map(|v| v - cs).filter(|d| d.abs() > tolerance).collect();
    if differences.is_empty() {
        return err("Wilcoxon signed-rank test: every observation equals the comparison value.");
    }
    let sizes: Vec<f64> = differences.iter().map(|d| d.abs()).collect();
    let (ranks, ties) = average_ranks(&sizes, tolerance);
    let t_plus: f64 = ranks.iter().zip(&differences).filter(|(_, d)| **d > 0.0).map(|(r, _)| r).sum();
    let n = ranks.len() as f64;
    if ranks.len() > SIGNED_RANK_EXACT_MAX {
        let variance = n * (n + 1.0) * (2.0 * n + 1.0) / 24.0 - ties / 48.0;
        let z = (t_plus - n * (n + 1.0) / 4.0) / variance.sqrt();
        return Ok(Test { statistic: t_plus, ..Test::z(z, alternative) });
    }
    // Null distribution of 2 T+ over the sign assignments; doubled ranks are integers.
    let doubled: Vec<usize> = ranks.iter().map(|r| (2.0 * r).round() as usize).collect();
    let mut probability = vec![0.0; doubled.iter().sum::<usize>() + 1];
    probability[0] = 1.0;
    let mut reach = 0;
    for rank in doubled {
        for w in (0..=reach).rev() {
            let half = 0.5 * probability[w];
            probability[w] = half;
            probability[w + rank] += half;
        }
        reach += rank;
    }
    let observed = (2.0 * t_plus).round() as usize;
    let tail = match alternative {
        Alternative::Greater => &probability[observed..],
        Alternative::Less => &probability[..=observed],
    };
    Ok(Test { statistic: t_plus, df: None, p_value: tail.iter().sum::<f64>().min(1.0) })
}
