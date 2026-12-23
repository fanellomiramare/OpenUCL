//! Comparison with the results of OpenUCL 0.16.2 (C#), checked there against live
//! ProUCL 5.2 runs: the single variables of ProUCL's sample files and random series.
//! `OPENUCL_REFERENCE` points to another file of the same form for wider runs.

use std::collections::BTreeMap;

use openucl_core::censored::Ros;
use openucl_core::decision::{Candidates, Distribution, recommend};
use openucl_core::format::significant;
use openucl_core::gamma::GammaGof;
use openucl_core::gof::{Lilliefors, ShapiroWilk};
use openucl_core::lognormal::{Mvue, hall_bootstrap};
use openucl_core::sample::{mean, standard_deviation};
use openucl_core::ucl::{Bootstrap, GammaUcls, Ucls};
use openucl_core::ucl_nd::NdUcls;
use openucl_core::{Observation, land};

/// The gamma columns carry the error of the digamma of the C# engine, 3e-7 (1/k² for 1/(21k²)).
fn tolerance(column: &str) -> f64 {
    const GAMMA: [&str; 13] = [
        "khat", "kstar", "chi_a", "chi_adj", "g_app", "g_adj", "a2", "ks", "gros_t", "gros_app", "gros_adj",
        "gr_a", "gr_b",
    ];
    if GAMMA.contains(&column) || column.starts_with("a2_c") || column.starts_with("ks_c") {
        1e-5
    } else {
        1e-9
    }
}

fn observation(token: &str) -> Observation {
    match token.strip_prefix('<') {
        Some(limit) => Observation::nondetect(limit.parse().unwrap()),
        None => Observation::detect(token.parse().unwrap()),
    }
}

const ROS_COLUMNS: [&str; 10] =
    ["lros_t", "lros_p", "gros_t", "gros_app", "gros_adj", "lr_a", "lr_b", "gr_a", "gr_b", "gr_neg"];

/// Here the C# engine could take Blom's positions, which TG §4.5.1 reserves to data whose
/// values below the only detection limit are all nondetects: see the R check below.
fn single_limit_above_a_detect(observations: &[Observation]) -> bool {
    let mut limits = observations.iter().filter(|o| o.nondetect).map(|o| o.value);
    let Some(limit) = limits.next() else { return false };
    limits.all(|l| l == limit) && observations.iter().any(|o| !o.nondetect && o.value < limit)
}

/// Whether a resample may well have the mean of the data: a shuffle of a few values, or values
/// repeated. C# counted some of those means as below it, by their rounding.
fn resamples_with_the_same_mean(observations: &[Observation]) -> bool {
    let repeated = |o: &Observation| observations.iter().filter(|p| *p == o).count() > 1;
    observations.iter().filter(|o| !o.nondetect).count() <= 12 || observations.iter().any(repeated)
}

/// Text results, then the numbers in the column order of the file; None = not available.
fn compute(cc: f64, observations: &[Observation]) -> ([String; 3], Vec<Option<f64>>) {
    let d: Vec<f64> = observations.iter().filter(|o| !o.nondetect).map(|o| o.value).collect();
    let nondetects = d.len() < observations.len();
    let bootstrap = Bootstrap::default();

    let full = Ucls::compute(&d, cc, bootstrap).ok();
    let nd = nondetects.then(|| NdUcls::compute(observations, cc, bootstrap).ok()).flatten();
    let logs: Option<Vec<f64>> =
        (!d.is_empty() && d.iter().all(|v| *v > 0.0)).then(|| d.iter().map(|v| v.ln()).collect());
    let log_fit = logs.map(|x| (mean(&x), standard_deviation(&x))).filter(|(_, s)| *s > 0.0);
    let h = log_fit.and_then(|(_, s)| land::critical_h(d.len(), s, cc).ok());
    let h_ucl = log_fit.zip(h).map(|((m, s), h)| land::h_ucl(m, s, d.len(), h));
    let mvue = log_fit.and_then(|(m, s)| Mvue::new(m, s, d.len()).ok());
    let sw = ShapiroWilk::compute(&d).ok();
    let lf = Lilliefors::compute(&d).ok();
    let gof = GammaGof::compute(&d).ok();

    let dist = Distribution::evaluate(&d);
    let candidates = Candidates { full: full.as_ref(), h_ucl, nd: nd.as_ref() };
    let rec = recommend(cc, observations.len(), nondetects, &dist, &candidates);
    let suggested: Vec<&str> = rec.suggestions.iter().map(|(m, _)| m.label()).collect();
    let text = [
        format!("{},{},{}", dist.normal, dist.gamma, dist.lognormal),
        rec.branch.label().to_string(),
        suggested.join("+"),
    ];

    let mut v: Vec<Option<f64>> = Vec::new();
    let u = |f: fn(&Ucls) -> f64| full.as_ref().map(f);
    let gamma_columns = |g: Option<GammaUcls>| {
        [g.map(|g| g.limits.approximate), g.and_then(|g| g.limits.adjusted).map(|a| a.ucl)]
    };
    let g = full.as_ref().and_then(|u| u.gamma);
    let adjusted = g.and_then(|g| g.limits.adjusted);
    v.extend([u(|u| u.mean), u(|u| u.sd), u(|u| u.skewness), u(|u| u.student_t), u(|u| u.modified_t)]);
    v.extend([u(|u| u.clt), u(|u| u.adjusted_clt), u(|u| u.chebyshev)]);
    v.extend([g.map(|g| g.fit.k_hat), g.map(|g| g.fit.k_star), g.map(|g| g.limits.chi2_approximate)]);
    v.extend([adjusted.map(|a| a.beta), adjusted.map(|a| a.chi2)]);
    v.extend(gamma_columns(g));
    v.extend([u(|u| u.standard_bootstrap), u(|u| u.percentile_bootstrap)]);
    v.extend([u(|u| u.bca_bootstrap), u(|u| u.bootstrap_t), hall_bootstrap(&d, cc, bootstrap).ok()]);
    v.extend([mvue.map(|m| m.mean), mvue.map(|m| m.sd), mvue.map(|m| m.se), h]);
    v.extend([sw.map(|s| s.w), sw.map(|s| s.p_value)]);
    v.extend([0.01, 0.05, 0.10].map(|a| sw.map(|s| s.critical_value(a))));
    v.push(lf.map(|s| s.d));
    v.extend([0.01, 0.05, 0.10, 0.20].map(|a| lf.map(|s| s.critical_value(a))));
    v.extend([gof.map(|s| s.a2), gof.map(|s| s.d)]);
    v.extend([0.01, 0.05, 0.10].map(|a| gof.map(|s| s.a2_critical(a).unwrap())));
    v.extend([0.01, 0.05, 0.10].map(|a| gof.map(|s| s.d_critical(a).unwrap())));

    let k = |f: fn(&NdUcls) -> f64| nd.as_ref().map(f);
    v.extend([k(|u| u.km.mean), k(|u| u.km.sd), k(|u| u.km.se), k(|u| u.km_t), k(|u| u.km_z)]);
    v.extend([k(|u| u.km_chebyshev), k(|u| u.km_bootstrap_t)]);
    v.extend([k(|u| u.km_percentile_bootstrap), k(|u| u.km_bca_bootstrap)]);
    let g = nd.as_ref().and_then(|u| u.km_gamma);
    v.extend([g.map(|g| g.k_hat), g.map(|g| g.k_star), g.map(|g| g.limits.approximate)]);
    v.push(g.and_then(|g| g.limits.adjusted).map(|a| a.ucl));
    let l = nd.as_ref().and_then(|u| u.km_lognormal);
    v.extend([l.map(|l| l.mean_log), l.map(|l| l.sd_log), l.map(|l| l.h), l.map(|l| l.h_ucl)]);
    let lros = nd.as_ref().and_then(|u| u.lros.as_ref().ok());
    let gros = nd.as_ref().and_then(|u| u.gros.as_ref().ok());
    v.extend([lros.map(|u| u.student_t), lros.map(|u| u.percentile_bootstrap), gros.map(|u| u.student_t)]);
    v.extend(gamma_columns(gros.and_then(|u| u.gamma)));
    let positive = observations.iter().all(|o| o.nondetect || o.value > 0.0);
    let line = nondetects.then(|| Ros::lognormal(observations).ok()).flatten().filter(|_| positive);
    v.extend([line.as_ref().map(|r| r.intercept), line.as_ref().map(|r| r.slope)]);
    let line = nondetects.then(|| Ros::gamma(observations).ok()).flatten();
    v.extend([line.as_ref().map(|r| r.intercept), line.as_ref().map(|r| r.slope)]);
    // C# had a floor of 0.01 in any unit: where it, or ours, comes into play the limits are not comparable.
    let floored = line.as_ref().is_some_and(|r| r.raised > 0 || r.data[d.len()..].iter().any(|v| *v <= 0.01));
    v.push(line.as_ref().map(|_| f64::from(floored)));
    (text, v.into_iter().map(|x| x.filter(|x| !x.is_nan())).collect())
}

#[test]
fn every_result_matches_the_csharp_engine() {
    let path = std::env::var("OPENUCL_REFERENCE")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ucl.tsv").into());
    let file = std::fs::read_to_string(path).unwrap();
    let mut lines = file.lines();
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let mut failures: Vec<String> = Vec::new();
    let mut worst: BTreeMap<&str, f64> = BTreeMap::new();
    let mut compared = 0;
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        let observations: Vec<Observation> = fields[2].split(';').map(observation).collect();
        let skip_ros = single_limit_above_a_detect(&observations);
        let detects = observations.iter().filter(|o| !o.nondetect).count();
        let (text, values) = compute(fields[1].parse().unwrap(), &observations);
        assert_eq!(values.len(), header.len() - 6, "columns");
        let shape = |name: &str| values[header[6..].iter().position(|h| *h == name).unwrap()].unwrap_or(0.0);
        // C# stopped the incomplete gamma after 1000 terms: too few for the chi-square of these.
        let nearly_constant = shape("khat").max(shape("km_k")) * observations.len() as f64 > 1e4;
        for i in 0..3 {
            // Below 5 detects C# judged the gamma, the second verdict, with the row of n = 5.
            let verdicts =
                |t: &str| if i == 0 && detects < 5 { t.replacen(",true,", ",false,", 1) } else { t.into() };
            if verdicts(&text[i]) != verdicts(fields[3 + i]) {
                failures.push(format!("{} {}: {} != {}", fields[0], header[3 + i], text[i], fields[3 + i]));
            }
        }
        for ((name, expected), actual) in header[6..].iter().zip(&fields[6..]).zip(values.iter().copied()) {
            let expected: Option<f64> = (*expected != "NA").then(|| expected.parse().unwrap());
            let error = match (expected, actual) {
                (None, None) => continue,
                (Some(e), Some(a)) if e == a => 0.0,
                (Some(e), Some(a)) => (a - e).abs() / e.abs().max(1e-6),
                _ => f64::INFINITY,
            };
            if skip_ros && ROS_COLUMNS.contains(name) {
                continue;
            }
            if shape("gr_neg") == 1.0 && ["gros_t", "gros_app", "gros_adj", "gr_neg"].contains(name) {
                continue;
            }
            if detects < 5 && (name.starts_with("a2_c") || name.starts_with("ks_c")) {
                continue; // C# used the row of n = 5
            }
            if ["hall", "b_t", "km_bt"].contains(name) {
                // C# took the next of the ordered resamples, by the rounding of 1 - 0.95. The limits
                // are checked in R with the same resamples: validation/arbiter.R.
                continue;
            }
            if ["b_bca", "km_bca"].contains(name) && resamples_with_the_same_mean(&observations) {
                continue;
            }
            if nearly_constant
                && ["a2", "ks", "chi_a", "chi_adj", "g_app", "g_adj", "km_app", "km_adj"].contains(name)
            {
                continue;
            }
            compared += 1;
            let w = worst.entry(name).or_default();
            *w = w.max(error);
            if error > tolerance(name) {
                failures.push(format!("{} {name}: {actual:?} != {expected:?} ({error:.1e})", fields[0]));
            }
        }
    }
    println!("{compared} numbers compared; worst relative difference per column:");
    for (name, error) in worst {
        print!("{name} {error:.0e}  ");
    }
    assert!(failures.is_empty(), "{} differences\n{}", failures.len(), failures.join("\n"));
}

/// Comp of ProUCL's Tarone-ware-data.xls: one nondetect at 5 and a detect at 1.9. Line
/// fitted in R 4.6.2 (lm) on the Helsel-Cohn positions.
#[test]
fn a_detect_below_the_only_limit_uses_helsel_cohn_positions() {
    let data = "6.4;10.9;7;14.3;1.9;10;6.8;<5".split(';').map(observation).collect::<Vec<_>>();
    let ros = Ros::lognormal(&data).unwrap();
    assert!((ros.intercept - 1.838568326145).abs() < 1e-11, "{}", ros.intercept);
    assert!((ros.slope - 0.786660623769).abs() < 1e-11, "{}", ros.slope);
    assert!((ros.data[7] - 2.543736).abs() < 1e-6, "{}", ros.data[7]);
}

/// ln(0) made the line infinite, and the nondetects were imputed as 0 without a warning.
#[test]
fn lognormal_ros_needs_positive_detects() {
    for values in ["0;1;2;3;<1;5", "-1;1;2;3;<1;5"] {
        let data = values.split(';').map(observation).collect::<Vec<_>>();
        assert!(Ros::lognormal(&data).is_err(), "{values}");
        assert!(Ros::normal(&data).is_ok(), "{values}");
    }
}

#[test]
fn numbers_are_written_as_in_the_csharp_reports() {
    for line in include_str!("data/format.tsv").lines() {
        let [value, g4, g6] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let v: f64 = value.parse().unwrap();
        assert_eq!((significant(v, 4).as_str(), significant(v, 6).as_str()), (g4, g6), "{value}");
    }
}
