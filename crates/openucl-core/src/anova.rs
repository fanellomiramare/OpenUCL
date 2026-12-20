//! Comparison of several groups (TG chapter 9): one-way ANOVA and Kruskal-Wallis.

use crate::sample::{mean, sum_of_squares};
use crate::special::gamma_q;
use crate::two_sample::{censored_ranks, f_upper_tail};
use crate::{Observation, Result, err};

/// One-way analysis of variance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anova {
    pub ss_between: f64,
    pub ss_within: f64,
    pub df_between: f64,
    pub df_within: f64,
    pub f: f64,
    pub p_value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KruskalWallis {
    /// Corrected for ties.
    pub h: f64,
    pub df: f64,
    pub p_value: f64,
}

/// Number of groups and of observations.
fn sizes<T>(groups: &[Vec<T>]) -> Result<(f64, f64)> {
    if groups.len() < 2 || groups.iter().any(Vec::is_empty) {
        return err("At least 2 non-empty groups are required.");
    }
    Ok((groups.len() as f64, groups.iter().map(Vec::len).sum::<usize>() as f64))
}

impl Anova {
    pub fn compute(groups: &[Vec<f64>]) -> Result<Self> {
        let (k, n) = sizes(groups)?;
        let grand_mean = mean(&groups.concat());
        let ss_between = groups.iter().map(|g| g.len() as f64 * (mean(g) - grand_mean).powi(2)).sum::<f64>();
        let ss_within = groups.iter().map(|g| sum_of_squares(g, mean(g))).sum::<f64>();
        let (df_between, df_within) = (k - 1.0, n - k);
        if ss_within <= 0.0 {
            return err("ANOVA is not defined: no group has any variability.");
        }
        let f = (ss_between / df_between) / (ss_within / df_within);
        let p_value = f_upper_tail(f, df_between, df_within);
        Ok(Self { ss_between, ss_within, df_between, df_within, f, p_value })
    }
}

impl KruskalWallis {
    /// With nondetects, everything below the largest detection limit is tied: for two
    /// groups it is the Wilcoxon-Mann-Whitney test. The TG (§9.3) asks for tied nondetects
    /// and is silent on the detects below a detection limit.
    pub fn compute(groups: &[Vec<Observation>]) -> Result<Self> {
        let (k, n) = sizes(groups)?;
        let (ranks, ties) = censored_ranks(&groups.concat());
        let correction = 1.0 - ties / (n * n * n - n);
        if correction <= 0.0 {
            return err("The Kruskal-Wallis test is not defined: all values are tied.");
        }
        let (mut sum, mut rest) = (0.0, &ranks[..]);
        for g in groups {
            let (own, others) = rest.split_at(g.len());
            sum += own.iter().sum::<f64>().powi(2) / g.len() as f64;
            rest = others;
        }
        let h = (12.0 / (n * (n + 1.0)) * sum - 3.0 * (n + 1.0)) / correction;
        Ok(Self { h, df: k - 1.0, p_value: gamma_q(0.5 * (k - 1.0), 0.5 * h.max(0.0)) })
    }
}
