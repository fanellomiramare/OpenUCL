//! Comparison of two independent samples (TG §6.7-6.9).

use crate::sample::{average_ranks, mean, standard_deviation};
use crate::special::beta_i;
use crate::{Alternative, Observation, Result, Test, err};

/// Mean, variance and size of each sample.
fn moments(sample1: &[f64], sample2: &[f64]) -> Result<[(f64, f64, f64); 2]> {
    if sample1.len() < 2 || sample2.len() < 2 {
        return err("At least 2 observations per sample are required.");
    }
    Ok([sample1, sample2].map(|x| (mean(x), standard_deviation(x).powi(2), x.len() as f64)))
}

/// Student's t test with pooled variance (TG §6.7.1).
pub fn t_test(sample1: &[f64], sample2: &[f64], alternative: Alternative) -> Result<Test> {
    let [(m1, v1, n1), (m2, v2, n2)] = moments(sample1, sample2)?;
    let df = n1 + n2 - 2.0;
    let pooled = ((n1 - 1.0) * v1 + (n2 - 1.0) * v2) / df;
    if pooled <= 0.0 {
        return err("The t test is not defined when both samples are constant.");
    }
    Ok(Test::t((m1 - m2) / (pooled * (1.0 / n1 + 1.0 / n2)).sqrt(), df, alternative))
}

/// Welch-Satterthwaite t test, unequal variances (TG §6.7.2).
pub fn satterthwaite_test(sample1: &[f64], sample2: &[f64], alternative: Alternative) -> Result<Test> {
    let [(m1, v1, n1), (m2, v2, n2)] = moments(sample1, sample2)?;
    let (e1, e2) = (v1 / n1, v2 / n2);
    if e1 + e2 <= 0.0 {
        return err("The t test is not defined when both samples are constant.");
    }
    let df = (e1 + e2).powi(2) / (e1 * e1 / (n1 - 1.0) + e2 * e2 / (n2 - 1.0));
    Ok(Test::t((m1 - m2) / (e1 + e2).sqrt(), df, alternative))
}

/// Test of equal variances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FTest {
    /// The larger variance over the smaller, with their degrees of freedom.
    pub f: f64,
    pub df1: f64,
    pub df2: f64,
    /// Two-sided.
    pub p_value: f64,
}

/// F test of equal variances (TG §6.8.1).
pub fn f_test(sample1: &[f64], sample2: &[f64]) -> Result<FTest> {
    let [(_, v1, n1), (_, v2, n2)] = moments(sample1, sample2)?;
    if v1 == 0.0 || v2 == 0.0 {
        return err("The F test requires nonzero sample variances.");
    }
    let (f, df1, df2) = if v1 >= v2 { (v1 / v2, n1 - 1.0, n2 - 1.0) } else { (v2 / v1, n2 - 1.0, n1 - 1.0) };
    // With close variances and different sizes F can lie below its median: then the smaller tail
    // is the lower one.
    let upper = f_upper_tail(f, df1, df2);
    Ok(FTest { f, df1, df2, p_value: 2.0 * upper.min(1.0 - upper) })
}

/// P(F > f) with (df1, df2) degrees of freedom.
pub(crate) fn f_upper_tail(f: f64, df1: f64, df2: f64) -> f64 {
    beta_i(df2 / (df1 * f + df2), 0.5 * df2, 0.5 * df1)
}

pub fn largest_detection_limit(observations: &[Observation]) -> Option<f64> {
    observations.iter().filter(|o| o.nondetect).map(|o| o.value).max_by(f64::total_cmp)
}

/// Ranks of pooled samples with everything below the largest detection limit tied at the
/// lowest rank (TG §6.9.1.2), and the sum of t³ - t over the ties. A detect equal to the
/// limit is not tied: ProUCL ties it (docs/differences-from-proucl.md).
pub(crate) fn censored_ranks(pooled: &[Observation]) -> (Vec<f64>, f64) {
    let limit = largest_detection_limit(pooled).unwrap_or(f64::NEG_INFINITY);
    let value = |o: &Observation| if o.nondetect || o.value < limit { f64::MIN } else { o.value };
    average_ranks(&pooled.iter().map(value).collect::<Vec<_>>(), 0.0)
}

/// Wilcoxon-Mann-Whitney test (TG §6.9.1): normal approximation with the continuity and
/// tie corrections; the statistic is z. With nondetects everything below the largest
/// detection limit is tied at the lowest rank (TG §6.9.1.2).
pub fn wmw_test(sample1: &[Observation], sample2: &[Observation], alternative: Alternative) -> Result<Test> {
    if sample1.is_empty() || sample2.is_empty() {
        return err("The Wilcoxon-Mann-Whitney test requires two non-empty samples.");
    }
    let (n1, n2) = (sample1.len() as f64, sample2.len() as f64);
    let total = n1 + n2;
    let pooled = [sample1, sample2].concat();
    let (ranks, ties) = censored_ranks(&pooled);
    let u = ranks[..sample1.len()].iter().sum::<f64>() - n1 * (n1 + 1.0) / 2.0;
    let variance = n1 * n2 / 12.0 * (total + 1.0 - ties / (total * (total - 1.0)));
    if variance <= 0.0 {
        return err("The Wilcoxon-Mann-Whitney test is not defined: all values are tied.");
    }
    Ok(Test::z(alternative.corrected(u - n1 * n2 / 2.0) / variance.sqrt(), alternative))
}

fn check_censored(sample1: &[Observation], sample2: &[Observation]) -> Result<()> {
    if sample1.len() < 2 || sample2.len() < 2 {
        return err("Gehan and Tarone-Ware tests require at least 2 observations per sample.");
    }
    Ok(())
}

/// Gehan test for data with nondetects (TG §6.9.2).
///
/// Score of an observation: how many others are certainly below it minus how many are
/// certainly above, so ties share their rank and the order of the samples does not
/// matter, as it does in ProUCL. Permutation variance (TG eq. 6-12).
pub fn gehan_test(
    sample1: &[Observation],
    sample2: &[Observation],
    alternative: Alternative,
) -> Result<Test> {
    check_censored(sample1, sample2)?;
    // A nondetect is below every detect not smaller than its DL.
    let below = |a: &Observation, b: &Observation| {
        !b.nondetect && if a.nondetect { a.value <= b.value } else { a.value < b.value }
    };
    let pooled = [sample1, sample2].concat();
    let scores: Vec<f64> = pooled
        .iter()
        .map(|x| pooled.iter().map(|y| f64::from(below(y, x)) - f64::from(below(x, y))).sum())
        .collect();
    let (n1, n2, total) = (sample1.len() as f64, sample2.len() as f64, pooled.len() as f64);
    let squares: f64 = scores.iter().map(|s| s * s).sum();
    if squares == 0.0 {
        return err("The Gehan test is not defined: no observation can be ranked against another.");
    }
    let variance = n1 * n2 * squares / (total * (total - 1.0));
    Ok(Test::z(scores[..sample1.len()].iter().sum::<f64>() / variance.sqrt(), alternative))
}

/// Tarone-Ware test for data with nondetects (TG §6.9.3): at each detected value, the
/// observations up to it are at risk; weights sqrt(at risk).
pub fn tarone_ware_test(
    sample1: &[Observation],
    sample2: &[Observation],
    alternative: Alternative,
) -> Result<Test> {
    check_censored(sample1, sample2)?;
    let mut events: Vec<f64> =
        sample1.iter().chain(sample2).filter(|o| !o.nondetect).map(|o| o.value).collect();
    events.sort_by(f64::total_cmp);
    events.dedup();
    let (mut sum, mut variance) = (0.0, 0.0);
    for z in events {
        let at_risk = |s: &[Observation]| s.iter().filter(|o| o.value <= z).count() as f64;
        let detected = |s: &[Observation]| s.iter().filter(|o| !o.nondetect && o.value == z).count() as f64;
        let (m1, m2) = (at_risk(sample1), at_risk(sample2));
        let (d1, d) = (detected(sample1), detected(sample1) + detected(sample2));
        let n = m1 + m2;
        if n > 1.0 {
            sum += n.sqrt() * (d1 - d * m1 / n);
            variance += d * (n - d) * m1 * m2 / (n * (n - 1.0));
        }
    }
    if variance <= 0.0 {
        return err("The Tarone-Ware test is not defined: no detected value can be compared.");
    }
    Ok(Test::z(sum / variance.sqrt(), alternative))
}
