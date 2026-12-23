//! Minimum sample sizes from data quality objectives (TG chapter 8), and the chance that a test
//! with a given number of samples notices a difference.

use crate::special::{beta_i, gamma_p};
use crate::student_t::{self, bisect};
use crate::{Alternative, Result, err, noncentral_t, normal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// One sample.
    T,
    Proportion,
    Sign,
    SignedRank,
    /// Two samples: every size is that of each sample.
    TwoSampleT,
    Wmw,
}

impl Test {
    pub fn two_samples(self) -> bool {
        matches!(self, Test::TwoSampleT | Test::Wmw)
    }

    /// The power of the rank tests has no exact form: it is that of the t test with 16% fewer
    /// samples, the allowance of the TG.
    pub fn approximate(self) -> bool {
        matches!(self, Test::SignedRank | Test::Wmw)
    }
}

/// What a test must be able to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub test: Test,
    pub alternative: Alternative,
    /// False rejection rate.
    pub alpha: f64,
    /// False acceptance rate at the far end of the gray region.
    pub beta: f64,
    /// Width of the gray region.
    pub delta: f64,
    /// Standard deviation; not for the proportion.
    pub sd: f64,
    /// Of the proportion test.
    pub p0: f64,
}

/// Larger sizes come from values written by mistake.
pub const MOST: f64 = 1e6;
/// Above it the chances come from the normal distribution, equal to four digits.
const LARGE: usize = 10_000;
/// The exact size is looked for up to here.
const EXACT_MOST: usize = 2000;
/// The Wilcoxon tests need at most 1 / 0.864 of the samples of the t test.
const RANKS: f64 = 1.16;

/// Upwards, but not for the last digits of the arithmetic.
fn whole(size: f64, least: usize) -> Result<usize> {
    if size.is_nan() || size > MOST {
        return err("More than a million samples: check the values.");
    }
    Ok(((size - 1e-9).ceil() as usize).max(least))
}

impl Plan {
    fn check(&self) -> Result<()> {
        let rate = |r: f64| r > 0.0 && r <= 0.5;
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if !(rate(self.alpha) && rate(self.beta)) {
            return err("The error rates must be above 0 and not above 0.5.");
        }
        if !positive(self.delta) {
            return err("The gray region must be above 0.");
        }
        if self.test != Test::Proportion {
            return if positive(self.sd) { Ok(()) } else { err("The standard deviation must be above 0.") };
        }
        if !(self.p0 > 0.0 && self.p0 < 1.0) {
            return err("P0 must be between 0 and 1.");
        }
        if !self.ends().is_empty() {
            return Ok(());
        }
        let (sign, side) = match self.alternative {
            Alternative::Less => ('−', "below 0"),
            Alternative::Greater => ('+', "above 1"),
            Alternative::TwoSided => ('±', "below 0 and above 1"),
        };
        err(format!("Not feasible: P0 {sign} gray region is {side}."))
    }

    /// The value of the null hypothesis: P0, or no difference.
    pub fn null(&self) -> f64 {
        if self.test == Test::Proportion { self.p0 } else { 0.0 }
    }

    /// The far ends of the gray region, on the sides that the test looks at. Not a share below 0 or
    /// above 1, which cannot be: a two-sided test is then planned for the other side, as ProUCL does.
    pub fn ends(&self) -> Vec<f64> {
        let (low, high) = (self.null() - self.delta, self.null() + self.delta);
        let mut ends = match self.alternative {
            Alternative::Less => vec![low],
            Alternative::Greater => vec![high],
            Alternative::TwoSided => vec![low, high],
        };
        ends.retain(|end| self.test != Test::Proportion || (0.0..=1.0).contains(end));
        ends
    }

    /// Alpha for each side that the test looks at.
    fn side(&self) -> f64 {
        if self.alternative == Alternative::TwoSided { self.alpha / 2.0 } else { self.alpha }
    }

    fn z(&self) -> (f64, f64) {
        (-normal::quantile(self.side()), -normal::quantile(self.beta))
    }

    /// The size of ProUCL (TG eq. 8-5 to 8-16), for each sample.
    pub fn size(&self) -> Result<usize> {
        self.check()?;
        let (za, zb) = self.z();
        let both = (za + zb).powi(2);
        let ratio = (self.sd / self.delta).powi(2);
        let one = both * ratio + za * za / 2.0;
        let two = 2.0 * both * ratio + za * za / 4.0;
        match self.test {
            Test::T => whole(one, 2),
            Test::SignedRank => whole(RANKS * one, 2),
            Test::TwoSampleT => whole(two, 2),
            Test::Wmw => whole(RANKS * two, 2),
            Test::Sign => whole(both / (4.0 * (normal::cdf(self.delta / self.sd) - 0.5).powi(2)), 1),
            Test::Proportion => {
                let sd = |p: f64| (p * (1.0 - p)).sqrt();
                let size = |p1: f64| ((za * sd(self.p0) + zb * sd(p1)) / (p1 - self.p0)).powi(2);
                whole(self.ends().into_iter().map(size).fold(0.0, f64::max), 1)
            }
        }
    }

    /// Both samples together for the Wilcoxon-Mann-Whitney test as MARSSIM asks (Noether 1987,
    /// TG §8.3.3), without its 20% more.
    pub fn noether(&self) -> Result<usize> {
        self.check()?;
        let (za, zb) = self.z();
        let p = normal::cdf(self.delta / (self.sd * 2f64.sqrt()));
        whole((za + zb).powi(2) / (3.0 * (p - 0.5).powi(2)), 4)
    }

    /// The smallest p that a rank test can give on one side with `n` samples (each), when every
    /// value is on that side: TG 6.6.4, and TG 6.9.1 with its continuity correction.
    fn smallest_p(&self, n: usize) -> f64 {
        let n = n as f64;
        match self.test {
            Test::SignedRank => 0.5f64.powf(n),
            Test::Wmw => normal::cdf((0.5 - n * n / 2.0) / (n * n * (2.0 * n + 1.0) / 12.0).sqrt()),
            _ => 0.0,
        }
    }

    /// The fewest samples (each) with which the test can reject at all, for the rank tests:
    /// their formulas can give fewer.
    pub fn fewest(&self) -> usize {
        (1..).find(|n| self.smallest_p(*n) <= self.side()).unwrap_or(1)
    }

    /// The test with `n` samples (each), ready to be asked for its chances.
    pub fn with(&self, n: usize) -> Power {
        let (n, side) = (n.max(1), self.side());
        let binomial = matches!(self.test, Test::Proportion | Test::Sign);
        let df = if self.test.two_samples() { 2.0 * n as f64 - 2.0 } else { n as f64 - 1.0 };
        let limits = if self.smallest_p(n) > side {
            Limits::Counts { low: -1, high: n as i64 } // never rejects
        } else if n > LARGE {
            Limits::Normal(-normal::quantile(side))
        } else if binomial {
            let p = if self.test == Test::Sign { 0.5 } else { self.p0 };
            // Few enough, or many enough, to reject.
            let low = first(n, |k| at_most(k, n, p) > side);
            let high = first(n, |k| 1.0 - at_most(k, n, p) <= side);
            let two = self.alternative == Alternative::TwoSided;
            Limits::Counts {
                low: if two || self.alternative == Alternative::Less { low - 1 } else { -1 },
                high: if two || self.alternative == Alternative::Greater { high } else { n as i64 },
            }
        } else {
            Limits::T(student_t::quantile(1.0 - side, df.max(1.0)), df.max(1.0))
        };
        Power { plan: *self, n, limits }
    }

    /// The least size from which the exact test always reaches the chance asked for: that of a
    /// binomial test goes up and down as the size grows. None for the rank tests, and for sizes
    /// above [`EXACT_MOST`].
    pub fn exact(&self) -> Option<usize> {
        let size = self.size().ok().filter(|n| *n <= EXACT_MOST && !self.test.approximate())?;
        let enough = |n: usize| self.with(n).least() >= 1.0 - self.beta - 1e-12;
        let steady = matches!(self.test, Test::T | Test::TwoSampleT);
        let start = if steady { size + 5 } else { size + size / 3 + 40 };
        let mut n = (start..start + 1000).find(|n| enough(*n))?;
        let least = if steady { 2 } else { 1 };
        while n > least && enough(n - 1) {
            n -= 1;
        }
        Some(n)
    }
}

/// The first count from 0 to n that `reached` accepts, as every one after it.
fn first(n: usize, reached: impl Fn(i64) -> bool) -> i64 {
    let (mut low, mut high) = (0, n as i64);
    while low < high {
        let middle = (low + high) / 2;
        if reached(middle) { high = middle } else { low = middle + 1 }
    }
    low
}

/// P(Bin(n, p) <= k).
fn at_most(k: i64, n: usize, p: f64) -> f64 {
    if k < 0 {
        0.0
    } else if k >= n as i64 {
        1.0
    } else {
        beta_i(1.0 - p, (n as i64 - k) as f64, k as f64 + 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
enum Limits {
    Normal(f64),
    /// The critical value and its degrees of freedom.
    T(f64, f64),
    /// Rejects up to `low` values above and from more than `high`.
    Counts {
        low: i64,
        high: i64,
    },
}

/// A test with a number of samples.
#[derive(Debug, Clone, Copy)]
pub struct Power {
    plan: Plan,
    pub n: usize,
    limits: Limits,
}

impl Power {
    /// The chance that the test rejects when the truth is `truth`: a share for the proportion
    /// test, otherwise the distance of the mean (or the median) from the null hypothesis.
    pub fn at(&self, truth: f64) -> f64 {
        let Plan { test, alternative, sd, p0, .. } = self.plan;
        let n = self.n as f64;
        let share = if test == Test::Sign { normal::cdf(truth / sd) } else { truth };
        if let Limits::Counts { low, high } = self.limits {
            return at_most(low, self.n, share) + 1.0 - at_most(high, self.n, share);
        }
        // The distance in units of its standard error, and the spread around it.
        let (away, spread) = match test {
            Test::Proportion | Test::Sign => {
                let p0 = if test == Test::Sign { 0.5 } else { p0 };
                let sd = |p: f64| (p * (1.0 - p)).sqrt();
                ((share - p0) * n.sqrt() / sd(p0), (sd(share) / sd(p0)).max(1e-9))
            }
            Test::T => (truth / sd * n.sqrt(), 1.0),
            Test::SignedRank => (truth / sd * (n / RANKS).sqrt(), 1.0),
            Test::TwoSampleT => (truth / sd * (n / 2.0).sqrt(), 1.0),
            Test::Wmw => (truth / sd * (n / RANKS / 2.0).sqrt(), 1.0),
        };
        let above = |away: f64| match self.limits {
            Limits::Normal(z) => normal::cdf((away - z) / spread),
            // Far away the series of the noncentral t is long and says 0 or 1.
            Limits::T(t, _) if away > t + 12.0 && t < 12.0 => 1.0,
            Limits::T(..) if away < -40.0 => 0.0,
            Limits::T(t, df) => 1.0 - noncentral_t::cdf(t, df, away),
            Limits::Counts { .. } => unreachable!("answered above"),
        };
        match alternative {
            Alternative::Greater => above(away),
            Alternative::Less => above(-away),
            Alternative::TwoSided => above(away) + above(-away),
        }
    }

    /// The smallest chance at the far ends of the gray region.
    pub fn least(&self) -> f64 {
        self.plan.ends().into_iter().map(|end| self.at(end)).fold(1.0, f64::min)
    }
}

fn mean_z(confidence: f64) -> f64 {
    normal::quantile(0.5 + confidence / 2.0)
}

/// The size to estimate a mean within `margin` (TG eq. 8-4), as ProUCL.
pub fn mean_size(confidence: f64, sd: f64, margin: f64) -> Result<usize> {
    if !(confidence > 0.0 && confidence < 1.0 && sd > 0.0 && margin > 0.0) {
        return err("The standard deviation and the margin of error must be above 0.");
    }
    let z = mean_z(confidence);
    whole((z * sd / margin).powi(2) + z * z / 2.0, 2)
}

/// The margin of error of the mean of `n` values, from the same equation; None below the
/// smallest size that it can give.
pub fn mean_margin(confidence: f64, sd: f64, n: f64) -> Option<f64> {
    let z = mean_z(confidence);
    let rest = n - z * z / 2.0;
    (rest > 0.0).then(|| z * sd / rest.sqrt())
}

/// The chance that a lot passes: at most `allowed` of `n` items are non-conforming when the
/// share of the lot is `share`.
pub fn passes(n: usize, allowed: usize, share: f64) -> f64 {
    at_most(allowed as i64, n, share)
}

/// How many items to check so that at most `allowed` non-conforming ones show, with that
/// confidence, a lot with less than `share` of them: exact (TG eq. 8-22), and Scheffé and
/// Tukey's approximation (TG eq. 8-17). The lot is taken as much larger than the sample.
pub fn acceptance(confidence: f64, share: f64, allowed: usize) -> Result<(usize, usize)> {
    if !(confidence > 0.0 && confidence < 1.0 && share > 0.0 && share < 1.0) {
        return err("The confidence and the share must be between 0 and 1.");
    }
    let m = allowed as f64 + 1.0;
    let half = bisect(0.0, 20.0 * m + 100.0, |x| gamma_p(m, x) < confidence);
    let approximate = whole((m - 1.0) / 2.0 + (2.0 - share) / (4.0 * share) * 2.0 * half, allowed + 1)?;
    let enough = |n: usize| passes(n, allowed, share) <= 1.0 - confidence + 1e-12;
    // The approximation is a few items away at most: start below it, whatever it says.
    let (mut low, mut high) = (allowed, approximate.max(allowed + 1));
    while !enough(high) {
        (low, high) = (high, high * 2);
    }
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if enough(middle) { high = middle } else { low = middle }
    }
    Ok((high, approximate))
}
