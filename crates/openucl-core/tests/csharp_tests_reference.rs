//! Comparison of the background limits and hypothesis tests with OpenUCL 0.16.2 (C#).
//! `OPENUCL_TESTS_REFERENCE` points to another file of the same form for wider runs.

use std::collections::BTreeMap;

use openucl_core::anova::{Anova, KruskalWallis};
use openucl_core::btv::{Btv, BtvOptions, Factors, Limits, NdBtv, Parametric};
use openucl_core::outliers::{Dixon, Rosner};
use openucl_core::trend::Trend;
use openucl_core::{Alternative, Observation, Result, Test, one_sample, two_sample};

type Values = Vec<(String, Option<f64>)>;

fn named(prefix: &str, l: Option<Limits>) -> Values {
    let names = [("pct", l.map(|l| l.percentile)), ("upl", l.map(|l| l.upl))];
    let more = [("utl", l.map(|l| l.utl)), ("usl", l.map(|l| l.usl))];
    names.into_iter().chain(more).map(|(k, v)| (format!("{prefix}_{k}"), v)).collect()
}

fn list(values: &[(&str, f64)]) -> Values {
    values.iter().map(|(k, v)| (k.to_string(), Some(*v))).collect()
}

fn parametric(f: &Factors, p: &Parametric) -> Values {
    let mut v = list(&[
        ("k", f.utl),
        ("d2max", f.usl),
        ("upl_k", p.upl_k),
        ("upl_k_mean", p.upl_k_mean),
        ("upl_cheb", p.upl_chebyshev),
    ]);
    v.push(("gamma_pct".into(), p.gamma_percentile));
    v.extend(named("n", Some(p.normal)));
    v.extend(named("ln", p.lognormal));
    v.extend(named("wh", p.wilson_hilferty));
    v.extend(named("hw", p.hawkins_wixley));
    v
}

type OneSided<'a> = (&'a str, &'a dyn Fn(Alternative) -> Result<Test>);

fn both_sides(tests: &[OneSided]) -> Result<Values> {
    let mut v = Vec::new();
    for (side, alternative) in [("g", Alternative::Greater), ("l", Alternative::Less)] {
        for (name, test) in tests {
            let t = test(alternative)?;
            v.push((format!("{name}_{side}"), Some(t.statistic)));
            v.push((format!("{name}_p_{side}"), Some(t.p_value)));
            v.extend(t.df.map(|df| (format!("{name}_df_{side}"), Some(df))));
        }
    }
    Ok(v)
}

fn compute(kind: &str, parameters: &str, samples: &[Vec<Observation>]) -> Result<Values> {
    let data: Vec<Vec<f64>> = samples.iter().map(|s| s.iter().map(|o| o.value).collect()).collect();
    let x = &data[0];
    let p: Vec<f64> = parameters.split(',').filter(|p| !p.is_empty()).map(|p| p.parse().unwrap()).collect();
    let options = || BtvOptions { cc: p[0], coverage: p[1], future_k: p[2] as usize };
    Ok(match kind {
        "btv" => {
            let b = Btv::compute(x, options())?;
            let np = b.nonparametric;
            let mut v = parametric(&b.factors, &b.parametric);
            v.extend(list(&[("np_pct", np.percentile), ("np_upl", np.upl), ("np_utl", np.utl)]));
            v.extend(list(&[
                ("np_usl", np.usl),
                ("np_r", np.utl_order as f64),
                ("np_cc", np.utl_achieved_cc),
            ]));
            v
        }
        "ndbtv" => {
            let b = NdBtv::compute(&samples[0], options())?;
            let mut v = parametric(&b.factors, &b.parametric);
            v.extend(list(&[("np_usl", b.nonparametric.usl)]));
            v
        }
        "dixon" => {
            let d = Dixon::compute(x)?;
            let [c10, c5, c1] = d.critical;
            list(&[
                ("low", d.low_statistic),
                ("high", d.high_statistic),
                ("c10", c10),
                ("c5", c5),
                ("c1", c1),
            ])
        }
        "rosner" => {
            let mut v = Vec::new();
            for (i, s) in Rosner::compute(x, 10)?.steps.iter().enumerate() {
                // The C# engine divides by m instead of m-1: see the check on ProUCL's tables.
                let m = s.remaining as f64;
                let ratio = ((m - 1.0) / m).sqrt();
                for (k, value) in
                    [("v", s.value), ("m", s.mean), ("sd", s.sd * ratio), ("r", s.statistic / ratio)]
                {
                    v.push((format!("{k}{}", i + 1), Some(value)));
                }
            }
            v
        }
        "one" => both_sides(&[
            ("t", &|a| one_sample::t_test(x, p[0], a)),
            ("s", &|a| one_sample::sign_test(&detected(x), p[0], a)),
            ("w", &|a| one_sample::signed_rank_test(&detected(x), p[0], a)),
        ])?,
        "trend" => {
            let t = Trend::compute(&[], x, 0.05)?;
            let (r, mk) = (t.regression, t.mann_kendall);
            // The reference p is two-sided; the engine gives ProUCL's one-sided p.
            let sen = t.theil_sen.map(|ts| ts.slope).unwrap();
            let mut v = list(&[("s", mk.s), ("z", mk.z), ("p", 2.0 * mk.approximate), ("sen", sen)]);
            v.extend(list(&[("slope", r.slope), ("int", r.intercept), ("r2", r.r2), ("ols_p", r.p_value)]));
            v
        }
        "two" => {
            let y = &data[1];
            let f = two_sample::f_test(x, y)?;
            let mut v = list(&[("f", f.f), ("f_p", f.p_value), ("df1", f.df1), ("df2", f.df2)]);
            v.extend(both_sides(&[
                ("t", &|a| two_sample::t_test(x, y, a)),
                ("s", &|a| two_sample::satterthwaite_test(x, y, a)),
                ("w", &|a| two_sample::wmw_test(&detected(x), &detected(y), a)),
            ])?);
            v
        }
        "cens" => both_sides(&[
            ("g", &|a| two_sample::gehan_test(&samples[0], &samples[1], a)),
            ("tw", &|a| two_sample::tarone_ware_test(&samples[0], &samples[1], a)),
        ])?,
        "anova" => {
            let observations: Vec<_> = data.iter().map(|x| detected(x)).collect();
            let (a, k) = (Anova::compute(&data)?, KruskalWallis::compute(&observations)?);
            let mut v = list(&[("ssb", a.ss_between), ("ssw", a.ss_within), ("f", a.f), ("p", a.p_value)]);
            v.extend(list(&[("dfb", a.df_between), ("dfw", a.df_within), ("h", k.h), ("h_p", k.p_value)]));
            v
        }
        _ => panic!("{kind}"),
    })
}

fn number_of(expected: &str, name: &str) -> Option<f64> {
    let values = expected.split(' ').filter_map(|p| p.split_once('='));
    values.filter(|(k, _)| *k == name).find_map(|(_, v)| v.parse().ok())
}

#[test]
fn limits_and_tests_match_the_csharp_engine() {
    let path = std::env::var("OPENUCL_TESTS_REFERENCE")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/tests.tsv").into());
    let mut failures = Vec::new();
    let mut worst: BTreeMap<String, f64> = BTreeMap::new();
    let (mut compared, mut ties) = (0, 0);
    for (number, line) in std::fs::read_to_string(path).unwrap().lines().enumerate() {
        let [kind, parameters, samples, expected] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let samples: Vec<Vec<Observation>> = samples
            .split('|')
            .map(|s| {
                s.split(';')
                    .map(|t| match t.strip_prefix('<') {
                        Some(limit) => Observation::nondetect(limit.parse().unwrap()),
                        None => Observation::detect(t.parse().unwrap()),
                    })
                    .collect()
            })
            .collect();
        let id = format!("line {} {kind} n={}", number + 1, samples[0].len());
        let actual = match (compute(kind, parameters, &samples), expected) {
            (Err(_), "error") => continue,
            // C# gives limits all equal to the only value, and NaN for Dixon.
            (Err(e), _) if matches!(kind, "ndbtv" | "dixon") && e.0.contains("identical") => continue,
            (Err(e), _) => {
                failures.push(format!("{id}: {e}"));
                continue;
            }
            (Ok(_), "error") => {
                failures.push(format!("{id}: only C# refuses it"));
                continue;
            }
            (Ok(v), _) => v.into_iter().collect::<BTreeMap<_, _>>(),
        };
        for pair in expected.split(' ') {
            let (name, value) = pair.split_once('=').unwrap();
            let a = *actual.get(name).unwrap_or_else(|| panic!("{kind} {name}"));
            let error = match (value, a) {
                ("NA", _) => continue,
                (_, None) => f64::INFINITY,
                (e, Some(a)) => {
                    let e: f64 = e.parse().unwrap();
                    // p-values and statistics near zero carry the rounding of 1 - P and of sums.
                    if a == e { 0.0 } else { (a - e).abs() / e.abs().max(1e-3) }
                }
            };
            // Where the C# engine is off; known_values.rs checks these against R.
            let n = samples[0].len();
            let tolerance = match (kind, name) {
                // It leaves out P(T' < -t) from the noncentral t.
                ("btv" | "ndbtv", "k" | "n_utl" | "ln_utl" | "wh_utl" | "hw_utl") if n < 15 => 0.1,
                // 0.05^n underflows: it takes the minimum of the sample.
                ("btv", "np_utl" | "np_r" | "np_cc") if n > 150 => continue,
                // It misses ties such as 0.3 - 0.2 and 0.2 - 0.1.
                ("one", "w_g" | "w_l" | "w_p_g" | "w_p_l") if actual["w_g"] != number_of(expected, "w_g") => {
                    ties += 1;
                    continue;
                }
                // The error of its digamma, 3e-7.
                ("btv" | "ndbtv", "gamma_pct") => 1e-5,
                // Its log-gamma had 10 digits, and the noncentral t adds up many.
                _ => 2e-9,
            };
            compared += 1;
            let w = worst.entry(format!("{kind}.{name}")).or_default();
            *w = w.max(error);
            if error > tolerance {
                failures.push(format!("{id} {name}: {a:?} != {value} ({error:.1e})"));
            }
        }
    }
    println!("{compared} numbers compared, {ties} skipped for ties; worst difference per column:");
    for (name, error) in worst {
        print!("{name} {error:.0e}  ");
    }
    assert!(failures.is_empty(), "{} differences\n{}", failures.len(), failures.join("\n"));
}

fn detected(x: &[f64]) -> Vec<Observation> {
    x.iter().map(|v| Observation::detect(*v)).collect()
}
