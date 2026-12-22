//! Statistical methods of OpenUCL, a clean-room implementation of the methods
//! of EPA ProUCL 5.2 written from its public Technical Guide (TG) and the cited
//! literature. No dependency outside the standard library.

pub mod anova;
pub mod btv;
pub mod censored;
pub mod date;
pub mod decision;
pub mod format;
pub mod gamma;
mod gamma_gof_tables;
pub mod gof;
pub mod land;
pub mod lognormal;
pub mod noncentral_t;
pub mod normal;
pub mod one_sample;
pub mod outliers;
pub mod qq;
pub mod rng;
pub mod sample;
pub mod sample_size;
pub mod special;
pub mod student_t;
mod sw1965;
pub mod trend;
pub mod two_sample;
pub mod ucl;
pub mod ucl_nd;

/// A data set or an option for which the requested method is not defined.
#[derive(Debug, Clone, PartialEq)]
pub struct StatError(pub String);

impl std::fmt::Display for StatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StatError {}

pub type Result<T> = std::result::Result<T, StatError>;

pub(crate) fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(StatError(message.into()))
}

/// What a test tries to show of the first sample (or the data) against the second (or the
/// comparison value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alternative {
    Less,
    Greater,
    TwoSided,
}

impl Alternative {
    /// The p-value from the two tails of the null distribution, each with the value observed.
    /// Two-sided, it is twice the smaller one.
    pub(crate) fn p_value(self, lower: f64, upper: f64) -> f64 {
        match self {
            Alternative::Less => lower,
            Alternative::Greater => upper,
            Alternative::TwoSided => (2.0 * lower.min(upper)).min(1.0),
        }
    }

    /// `difference` from the mean of a discrete statistic with the continuity correction of 0.5
    /// towards the null hypothesis.
    pub(crate) fn corrected(self, difference: f64) -> f64 {
        match self {
            Alternative::Less => difference + 0.5,
            Alternative::Greater => difference - 0.5,
            Alternative::TwoSided => (difference.abs() - 0.5).max(0.0) * difference.signum(),
        }
    }
}

/// Outcome of a test.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Test {
    pub statistic: f64,
    /// Degrees of freedom of the t tests.
    pub df: Option<f64>,
    pub p_value: f64,
}

impl Test {
    pub fn rejects(&self, alpha: f64) -> bool {
        self.p_value <= alpha
    }

    fn t(statistic: f64, df: f64, alternative: Alternative) -> Self {
        let p_value = alternative.p_value(student_t::cdf(statistic, df), student_t::cdf(-statistic, df));
        Self { statistic, df: Some(df), p_value }
    }

    fn z(statistic: f64, alternative: Alternative) -> Self {
        let p_value = alternative.p_value(normal::cdf(statistic), normal::cdf(-statistic));
        Self { statistic, df: None, p_value }
    }
}

/// One observation: a detected value, or a nondetect carrying its detection limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    pub value: f64,
    pub nondetect: bool,
}

impl Observation {
    pub fn detect(value: f64) -> Self {
        Self { value, nondetect: false }
    }

    pub fn nondetect(detection_limit: f64) -> Self {
        Self { value: detection_limit, nondetect: true }
    }
}
