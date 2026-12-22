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
/// alternative; two-sided, those above.
pub fn sign_test(data: &[Observation], cs: f64, alternative: Alternative) -> Result<Test> {
    let above = data.iter().filter(|o| !o.nondetect && o.value > cs).count();
    let below = data.iter().filter(|o| o.value < cs).count();
    if above + below == 0 {
        return err("Sign test: no observation is known to be above or below the comparison value.");
    }
    let n = above + below;
    let p_value = alternative.p_value(at_least(below, n, 0.5), at_least(above, n, 0.5));
    let count = if alternative == Alternative::Less { below } else { above };
    Ok(Test { statistic: count as f64, df: None, p_value })
}

/// P(Bin(n, p) >= count).
fn at_least(count: usize, n: usize, p: f64) -> f64 {
    if count == 0 { 1.0 } else { beta_i(p, count as f64, (n - count) as f64 + 1.0) }
}

/// Test of the share of the population above a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Proportion {
    pub n: usize,
    pub above: usize,
    /// Exact binomial; the statistic is the number of values above.
    pub exact: Test,
    /// Normal approximation (TG eq. 6-2), the p-value ProUCL prints.
    pub approximate: Test,
    /// The smaller of n p0 and n (1 - p0): the TG asks for at least 5 to use the approximation.
    pub expected: f64,
}

/// Test of the share of values above `cs` against `p0` (TG §6.6.2). Two-sided, the p-value is
/// twice the smaller tail: the rule of the TG, which compares the count with n/2, is right for
/// p0 = 0.5 only, and ProUCL does not use it (docs/differences-from-proucl.md).
pub fn proportion_test(
    data: &[Observation],
    cs: f64,
    p0: f64,
    alternative: Alternative,
) -> Result<Proportion> {
    if data.is_empty() || !(p0 > 0.0 && p0 < 1.0) {
        return err("The proportion test requires data and a proportion P0 between 0 and 1.");
    }
    let unknown: Vec<f64> = data.iter().filter(|o| o.nondetect && o.value > cs).map(|o| o.value).collect();
    if let Some(limit) = unknown.iter().copied().max_by(f64::total_cmp) {
        return err(format!(
            "{} nondetects have a detection limit above the comparison value, so they may be above or below \
             it; it must be at least {limit}, the largest detection limit.",
            unknown.len()
        ));
    }
    let n = data.len();
    let above = data.iter().filter(|o| o.value > cs).count();
    let p_value = alternative.p_value(at_least(n - above, n, 1.0 - p0), at_least(above, n, p0));
    let exact = Test { statistic: above as f64, df: None, p_value };
    let mean = n as f64 * p0;
    // Towards the expected count in every form, as the TG.
    let difference = Alternative::TwoSided.corrected(above as f64 - mean);
    let approximate = Test::z(difference / (mean * (1.0 - p0)).sqrt(), alternative);
    Ok(Proportion { n, above, exact, approximate, expected: mean.min(n as f64 - mean) })
}

/// Up to this many nonzero differences the signed-rank p-value is exact (0.3 s here);
/// above it the normal approximation of TG eq. 6-4 is used. ProUCL switches above 20.
pub const SIGNED_RANK_EXACT_MAX: usize = 1000;

/// The ranks of the distances from `cs`, the sum of t³ - t over their ties, and T+; half the
/// detection limit for the nondetects.
fn signed_ranks(data: &[Observation], cs: f64) -> Result<(Vec<f64>, f64, f64)> {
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
    Ok((ranks, ties, t_plus))
}

/// Normal approximation of the signed-rank test (TG eq. 6-4), with ProUCL's continuity
/// correction; the statistic is z.
pub fn signed_rank_approximation(data: &[Observation], cs: f64, alternative: Alternative) -> Result<Test> {
    let (ranks, ties, t_plus) = signed_ranks(data, cs)?;
    let n = ranks.len() as f64;
    let variance = n * (n + 1.0) * (2.0 * n + 1.0) / 24.0 - ties / 48.0;
    Ok(Test::z(alternative.corrected(t_plus - n * (n + 1.0) / 4.0) / variance.sqrt(), alternative))
}

/// Wilcoxon signed-rank test of the median (TG §6.6.4), with half the detection limit for
/// the nondetects; the statistic is T+.
pub fn signed_rank_test(data: &[Observation], cs: f64, alternative: Alternative) -> Result<Test> {
    let (ranks, _, t_plus) = signed_ranks(data, cs)?;
    if ranks.len() > SIGNED_RANK_EXACT_MAX {
        return Ok(Test { statistic: t_plus, ..signed_rank_approximation(data, cs, alternative)? });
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
    let tail = |p: &[f64]| p.iter().sum::<f64>().min(1.0);
    let p_value = alternative.p_value(tail(&probability[..=observed]), tail(&probability[observed..]));
    Ok(Test { statistic: t_plus, df: None, p_value })
}
