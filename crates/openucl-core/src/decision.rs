//! UCL suggested by the ProUCL 5.2 flowcharts (TG Appendix C, Figures C-1..C-5).

use crate::format::significant;
use crate::gamma::{GammaGof, GammaMle};
use crate::gof::{Conclusion, normality, normality_as_proucl};
use crate::sample::standard_deviation;
use crate::ucl::Ucls;
use crate::ucl_nd::NdUcls;

/// Levels of significance of the flowcharts.
pub const NORMAL_ALPHA: f64 = 0.01;
pub const GAMMA_ALPHA: f64 = 0.05;
pub const LOGNORMAL_ALPHA: f64 = 0.10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    StudentT,
    AdjustedGamma,
    ApproximateGamma,
    HUcl,
    KmT,
    KmBca,
    KmBootstrapT,
    KmHUcl,
    KmAdjustedGamma,
    KmApproximateGamma,
    GrosAdjustedGamma,
    GrosApproximateGamma,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::StudentT => "Student's t",
            Self::AdjustedGamma => "adjusted gamma",
            Self::ApproximateGamma => "approximate gamma",
            Self::HUcl => "H-UCL",
            Self::KmT => "KM (t)",
            Self::KmBca => "KM BCA bootstrap",
            Self::KmBootstrapT => "KM bootstrap-t",
            Self::KmHUcl => "KM H-UCL",
            Self::KmAdjustedGamma => "KM adjusted gamma",
            Self::KmApproximateGamma => "KM approximate gamma",
            Self::GrosAdjustedGamma => "GROS adjusted gamma",
            Self::GrosApproximateGamma => "GROS approximate gamma",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    Normal,
    Gamma,
    Lognormal,
    Nonparametric,
    /// Not normal and n < 10.
    Undetermined,
}

impl Branch {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Gamma => "gamma",
            Self::Lognormal => "lognormal",
            Self::Nonparametric => "nonparametric",
            Self::Undetermined => "undetermined",
        }
    }
}

/// Distribution of the detected data at the levels of the flowcharts; a distribution
/// holds when at least one of its two tests accepts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distribution {
    pub normal: bool,
    pub gamma: bool,
    pub lognormal: bool,
    /// Gamma fit of the detects, when it exists.
    pub fit: Option<GammaMle>,
    /// sd of ln(detects); None when a value is <= 0.
    pub sd_log: Option<f64>,
}

impl Distribution {
    pub fn evaluate(detects: &[f64]) -> Self {
        let holds = |c: crate::Result<Conclusion>| c.is_ok_and(|c| c != Conclusion::Fail);
        let logs: Option<Vec<f64>> =
            detects.iter().all(|v| *v > 0.0).then(|| detects.iter().map(|v| v.ln()).collect());
        Self {
            normal: holds(normality(detects, NORMAL_ALPHA)),
            gamma: holds(GammaGof::compute(detects).and_then(|g| g.conclusion(GAMMA_ALPHA))),
            lognormal: logs.as_ref().is_some_and(|x| holds(normality(x, LOGNORMAL_ALPHA))),
            fit: GammaMle::fit(detects).ok(),
            sd_log: logs.filter(|x| x.len() >= 2).map(|x| standard_deviation(&x)),
        }
    }

    /// As ProUCL 5.2 sees it: its own Shapiro-Wilk in the normal and lognormal tests
    /// (decision #94, plan 1.2); gamma is the same.
    pub fn evaluate_as_proucl(detects: &[f64]) -> Self {
        let holds = |c: crate::Result<Option<Conclusion>>| matches!(c, Ok(Some(c)) if c != Conclusion::Fail);
        let logs: Option<Vec<f64>> =
            detects.iter().all(|v| *v > 0.0).then(|| detects.iter().map(|v| v.ln()).collect());
        Self {
            normal: holds(normality_as_proucl(detects, NORMAL_ALPHA)),
            lognormal: logs.as_ref().is_some_and(|x| holds(normality_as_proucl(x, LOGNORMAL_ALPHA))),
            ..Self::evaluate(detects)
        }
    }
}

/// The computed UCLs the flowcharts choose from.
#[derive(Debug, Clone, Copy)]
pub struct Candidates<'a> {
    pub full: Option<&'a Ucls>,
    pub h_ucl: Option<f64>,
    pub nd: Option<&'a NdUcls>,
}

impl Candidates<'_> {
    /// The UCL of `method`. The flowcharts discard values that are 0, negative or NA;
    /// the t limits only have to be finite, since a mean may be negative.
    fn value(&self, method: Method) -> Option<f64> {
        let gamma = |u: Option<&Ucls>| u.and_then(|u| u.gamma).map(|g| g.limits);
        let km_gamma = self.nd.and_then(|u| u.km_gamma).map(|g| g.limits);
        let gros = gamma(self.nd.and_then(|u| u.gros.as_ref()));
        let value = match method {
            Method::StudentT => return self.full.map(|u| u.student_t).filter(|v| v.is_finite()),
            Method::KmT => return self.nd.map(|u| u.km_t).filter(|v| v.is_finite()),
            Method::AdjustedGamma => gamma(self.full)?.adjusted?.ucl,
            Method::ApproximateGamma => gamma(self.full)?.approximate,
            Method::HUcl => self.h_ucl?,
            Method::KmBca => self.nd?.km_bca_bootstrap,
            Method::KmBootstrapT => self.nd?.km_bootstrap_t,
            Method::KmHUcl => self.nd?.km_lognormal?.h_ucl,
            Method::KmAdjustedGamma => km_gamma?.adjusted?.ucl,
            Method::KmApproximateGamma => km_gamma?.approximate,
            Method::GrosAdjustedGamma => gros?.adjusted?.ucl,
            Method::GrosApproximateGamma => gros?.approximate,
        };
        Some(value).filter(|v| *v > 0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recommendation {
    /// Empty when the flowcharts give no UCL; two methods when they leave the choice.
    pub suggestions: Vec<(Method, f64)>,
    pub branch: Branch,
    pub rationale: String,
}

/// Follows the flowcharts for `n` observations, with nondetects or without.
pub fn recommend(cc: f64, n: usize, nondetects: bool, dist: &Distribution, c: &Candidates) -> Recommendation {
    let branch = if dist.normal {
        Branch::Normal
    } else if n < 10 {
        Branch::Undetermined
    } else if dist.gamma {
        Branch::Gamma
    } else if dist.lognormal {
        Branch::Lognormal
    } else {
        Branch::Nonparametric
    };
    if (cc - 0.95).abs() > 1e-9 {
        let rationale = format!(
            "ProUCL 5.2 suggests UCLs only at 95% confidence (User Guide, UCL module); the {}% UCLs are \
             all listed above (distribution branch: {}).",
            significant(cc * 100.0, 4),
            branch.label()
        );
        return Recommendation { suggestions: vec![], branch, rationale };
    }

    let data = if nondetects { "detected data" } else { "data" };
    let t_method = if nondetects { Method::KmT } else { Method::StudentT };
    let choice = match branch {
        Branch::Normal => Choice::new(
            format!("{data} normal or approximately normal at alpha 0.01"),
            &[t_method],
            if nondetects { "Figure C-1" } else { "2.5.2.1, Figure C-1" },
        ),
        Branch::Undetermined => {
            Choice::none(format!("{data} not normal at alpha 0.01 and n = {n} < 10"), "Figure C-1")
        }
        Branch::Nonparametric => Choice::new(
            format!("{data} not normal at alpha 0.01, not gamma at 0.05, not lognormal at 0.10"),
            &[t_method],
            if nondetects { "Figure C-1" } else { "2.5.2.4, Figure C-1" },
        ),
        Branch::Gamma => {
            let fit = dist.fit.expect("the gamma branch requires a gamma fit");
            let path = format!("{data} gamma or approximately gamma at alpha 0.05 (not normal at 0.01)");
            if nondetects { gamma_nd(path, n, fit.k_star, c) } else { gamma(path, n, fit.k_hat) }
        }
        Branch::Lognormal => {
            let sd_log = dist.sd_log.expect("the lognormal branch requires logged data");
            let path = format!(
                "{data} lognormal or approximately lognormal at alpha 0.10 (not normal at 0.01, not gamma \
                 at 0.05)"
            );
            if nondetects { lognormal_nd(path, n, sd_log) } else { lognormal(path, n, sd_log) }
        }
    };
    choice.resolve(branch, c)
}

/// What a flowchart box prescribes, before knowing whether the UCLs exist.
struct Choice {
    path: String,
    methods: Vec<Method>,
    source: &'static str,
}

impl Choice {
    fn new(path: String, methods: &[Method], source: &'static str) -> Self {
        Self { path, methods: methods.to_vec(), source }
    }

    fn none(path: String, source: &'static str) -> Self {
        Self::new(path, &[], source)
    }

    fn resolve(self, branch: Branch, c: &Candidates) -> Recommendation {
        let names: Vec<&str> = self.methods.iter().map(|m| m.label()).collect();
        let names = names.join(" or ");
        let suggestions: Vec<(Method, f64)> =
            self.methods.iter().filter_map(|m| Some((*m, c.value(*m)?))).collect();
        let outcome = match (self.methods.is_empty(), suggestions.is_empty()) {
            (true, _) => "no recommendation".to_string(),
            (false, true) => format!("{names} not available, no recommendation"),
            (false, false) => format!("{names} UCL"),
        };
        Recommendation {
            suggestions,
            branch,
            rationale: format!("{}: {outcome} (TG {}).", self.path, self.source),
        }
    }
}

/// Figure C-2.
fn gamma(path: String, n: usize, k_hat: f64) -> Choice {
    let path = format!("{path}; k-hat = {}, n = {n}", significant(k_hat, 4));
    let method = if k_hat < 0.5 || n < 50 { Method::AdjustedGamma } else { Method::ApproximateGamma };
    Choice::new(path, &[method], "Figure C-2")
}

/// Figure C-3.
fn lognormal(path: String, n: usize, sd_log: f64) -> Choice {
    let path = format!("{path}; n = {n}, sd(log) = {}", significant(sd_log, 4));
    if n > 1001 {
        return Choice::none(format!("{path}; H flag, n > 1001"), "Figure C-3");
    }
    let method = if n >= 28 || sd_log < 1.5 { Method::HUcl } else { Method::StudentT };
    Choice::new(path, &[method], "Table 2-13, Figure C-3")
}

/// Figure C-4.
fn gamma_nd(path: String, n: usize, k_star: f64, c: &Candidates) -> Choice {
    use Method::*;
    let mut path = format!("{path}; k* (detects) = {}, n = {n}", significant(k_star, 4));
    let methods: &[Method] = if k_star > 1.0 {
        if n < 50 {
            &[KmAdjustedGamma, GrosAdjustedGamma]
        } else {
            &[KmApproximateGamma, GrosApproximateGamma]
        }
    } else if n < 15 {
        path += "; if these limits look erratic or inflated, use an adjusted gamma UCL";
        &[KmBootstrapT, KmHUcl]
    } else if n < 50 && c.value(KmAdjustedGamma).is_some() {
        &[KmAdjustedGamma]
    } else {
        &[KmApproximateGamma]
    };
    Choice::new(path, methods, "Figure C-4")
}

/// Figure C-5.
fn lognormal_nd(path: String, n: usize, sd_log: f64) -> Choice {
    let path = format!("{path}; n = {n}, sd(log detects) = {}", significant(sd_log, 4));
    if n >= 75 {
        Choice::new(path, &[Method::KmHUcl], "Figure C-5")
    } else if sd_log < 1.5 {
        Choice::new(path, &[Method::KmT, Method::KmBca], "Figure C-5")
    } else {
        Choice::none(path, "Figure C-5")
    }
}
