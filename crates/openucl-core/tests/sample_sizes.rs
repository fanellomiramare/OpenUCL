//! Sample sizes: the examples of the ProUCL 5.2 guides (TG chapter 8, UG section 2.3) and
//! values computed in R 4.6.2.

use openucl_core::Alternative::{self, Greater, Less, TwoSided};
use openucl_core::noncentral_t;
use openucl_core::sample_size::{Plan, Test, acceptance, mean_margin, mean_size, passes};

#[track_caller]
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-6 * expected.abs().max(1e-6), "{actual} != {expected}");
}

fn plan(test: Test, alternative: Alternative, (alpha, beta): (f64, f64), sd: f64, delta: f64) -> Plan {
    Plan { test, alternative, alpha, beta, delta, sd, p0: 0.3 }
}

/// The values that ProUCL's dialogs start with.
fn first(test: Test, alternative: Alternative) -> Plan {
    let delta = if test == Test::Proportion { 0.15 } else { 2.0 };
    plan(test, alternative, (0.05, 0.1), 3.0, delta)
}

#[test]
fn sizes_of_the_guides() {
    let sizes = |test, rates, sd, delta| {
        [Greater, Less, TwoSided].map(|side| plan(test, side, rates, sd, delta).size().unwrap())
    };
    assert_eq!(sizes(Test::T, (0.05, 0.2), 10.41, 10.0), [9, 9, 11]);
    assert_eq!(sizes(Test::SignedRank, (0.1, 0.2), 130.0, 100.0), [10, 10, 14]);
    assert_eq!(sizes(Test::TwoSampleT, (0.05, 0.2), 1.467, 2.5), [5, 5, 7]);
    for (test, expected) in [
        (Test::T, [21, 21, 26]),
        (Test::Sign, [35, 35, 43]),
        (Test::TwoSampleT, [40, 40, 49]),
        (Test::Wmw, [46, 46, 56]),
        (Test::Proportion, [87, 66, 105]),
    ] {
        assert_eq!([Greater, Less, TwoSided].map(|side| first(test, side).size().unwrap()), expected);
    }
    let epa = |side| Plan { p0: 0.2, ..plan(Test::Proportion, side, (0.05, 0.2), 0.0, 0.05) };
    assert_eq!([Greater, Less, TwoSided].map(|side| epa(side).size().unwrap()), [419, 368, 528]);
    assert_eq!([Greater, TwoSided].map(|side| first(Test::Wmw, side).noether().unwrap()), [87, 107]);
    assert_eq!([(5.0, 10.0), (10.0, 25.0)].map(|(e, sd)| mean_size(0.95, sd, e).unwrap()), [18, 26]);
}

/// Another plan for every test: from the formulas in R, and the same on live ProUCL 5.2.
#[test]
fn sizes_of_another_plan() {
    let sizes = |test| [Greater, TwoSided].map(|side| plan(test, side, (0.025, 0.2), 4.0, 1.5));
    for (test, expected) in [
        (Test::T, [58, 71]),
        (Test::Sign, [92, 112]),
        (Test::SignedRank, [67, 82]),
        (Test::TwoSampleT, [113, 137]),
        (Test::Wmw, [131, 159]),
    ] {
        assert_eq!(sizes(test).map(|p| p.size().unwrap()), expected, "{test:?}");
    }
    assert_eq!(sizes(Test::Wmw).map(|p| p.noether().unwrap()), [240, 290]);
    let share = |side| Plan { p0: 0.1, ..plan(Test::Proportion, side, (0.025, 0.2), 0.0, 0.05) };
    assert_eq!([Greater, Less, TwoSided].map(|side| share(side).size().unwrap()), [316, 239, 379]);
}

#[test]
fn exact_sizes_and_chances() {
    let exact = |test| [Greater, Less, TwoSided].map(|side| first(test, side).exact());
    assert_eq!(exact(Test::T), [Some(21), Some(21), Some(26)]);
    assert_eq!(exact(Test::TwoSampleT), [Some(40), Some(40), Some(49)]);
    assert_eq!(exact(Test::Sign), [Some(35), Some(35), Some(44)]);
    assert_eq!(exact(Test::Proportion), [Some(98), Some(73), Some(117)]);
    assert_eq!(exact(Test::Wmw), [None; 3]);
    assert_eq!(plan(Test::TwoSampleT, Greater, (0.05, 0.2), 1.467, 2.5).exact(), Some(6));
    let epa = |side| Plan { p0: 0.2, ..plan(Test::Proportion, side, (0.05, 0.2), 0.0, 0.05) };
    assert_eq!([Greater, Less].map(|side| epa(side).exact()), [Some(458), Some(398)]);

    close(first(Test::T, Greater).with(21).least(), 0.9039451);
    close(first(Test::T, Greater).with(21).at(1.0), 0.43282471989592);
    close(first(Test::T, Less).with(21).at(-1.0), 0.43282471989592);
    close(first(Test::T, TwoSided).with(26).least(), 0.904253994428044);
    close(first(Test::TwoSampleT, Greater).with(40).least(), 0.904995523242212);
    close(first(Test::Proportion, Greater).with(87).least(), 0.8887538);
    close(first(Test::Sign, Greater).with(35).least(), 0.919223);
    // By mistake: never above alpha.
    for test in [Test::T, Test::Proportion, Test::Sign, Test::SignedRank, Test::TwoSampleT, Test::Wmw] {
        for side in [Greater, Less, TwoSided] {
            for n in [2, 7, 40, 20_000] {
                let plan = first(test, side);
                let power = plan.with(n);
                assert!(power.at(plan.null()) <= 0.05 + 1e-9, "{test:?} {side:?} {n}");
                assert!((0.0..=1.0 + 1e-9).contains(&power.least()), "{test:?} {side:?} {n}");
            }
        }
    }
}

/// The formulas can give fewer samples than the rank tests need to reject at all: the chance is
/// then 0. The limits are those of the tests themselves, on the most extreme data.
#[test]
fn a_rank_test_with_too_few_samples_never_rejects() {
    use openucl_core::{Observation, one_sample::signed_rank_test, two_sample::wmw_test};
    let row = |from: usize, n: usize| -> Vec<Observation> {
        (from..from + n).map(|v| Observation { value: v as f64, nondetect: false }).collect()
    };
    for (alpha, side) in
        [0.05, 0.025, 0.01, 0.1].into_iter().flat_map(|a| [Greater, Less, TwoSided].map(|s| (a, s)))
    {
        for n in 1..=12 {
            let level = if side == Less { 2 * n + 9 } else { 0 };
            let ranked = signed_rank_test(&row(1, n), level as f64, side).unwrap();
            let (low, high) = (row(1, n), row(n + 1, n));
            let (x, y) = if side == Less { (&low, &high) } else { (&high, &low) };
            let pair = wmw_test(x, y, side).unwrap();
            for (test, result) in [(Test::SignedRank, ranked), (Test::Wmw, pair)] {
                let chance = plan(test, side, (alpha, 0.1), 2.0, 5.0).with(n).least();
                assert_eq!(chance > 0.0, result.rejects(alpha), "{test:?} {side:?} {alpha} {n}");
            }
        }
    }
    let four = plan(Test::SignedRank, Greater, (0.05, 0.1), 2.0, 5.0);
    assert_eq!((four.size().unwrap(), four.with(4).least(), four.fewest()), (4, 0.0, 5));
}

/// pt(t, df, ncp) of R; the third by numerical care, where R warns of its precision.
#[test]
fn noncentral_t_distribution() {
    close(noncentral_t::cdf(1.7, 20.0, 1.2), 0.678069684437547);
    close(noncentral_t::cdf(-0.5, 12.0, 1.5), 0.0238659955851651);
    close(noncentral_t::cdf(2.0, 45.0, 4.0), 0.0245561660187268);
    close(noncentral_t::cdf(0.0, 9.0, 0.7), 0.241963652223073);
}

#[test]
fn acceptance_sampling() {
    assert_eq!(acceptance(0.95, 0.05, 0).unwrap(), (59, 59));
    assert_eq!(acceptance(0.95, 0.05, 1).unwrap(), (93, 94));
    assert_eq!(acceptance(0.95, 0.05, 2).unwrap(), (124, 124));
    close(passes(59, 0, 0.05), 0.95f64.powi(59));
}

#[test]
fn margins_and_impossible_plans() {
    assert!(mean_margin(0.95, 10.0, 18.0).unwrap() <= 5.0);
    assert!(mean_margin(0.95, 10.0, 17.0).unwrap() > 5.0);
    assert_eq!(mean_margin(0.95, 10.0, 1.0), None);
    let far = plan(Test::Proportion, Less, (0.025, 0.2), 0.0, 0.4);
    assert!(far.size().unwrap_err().to_string().contains("below 0"));
    assert_eq!(Plan { alternative: Greater, ..far }.size().unwrap(), 11);
    // One side cannot be: live ProUCL plans for the other one.
    assert_eq!(Plan { alternative: TwoSided, ..far }.size().unwrap(), 13);
    assert!(Plan { alternative: TwoSided, delta: 0.8, ..far }.size().is_err());
    assert!(Plan { sd: 0.0, ..first(Test::T, Greater) }.size().is_err());
    assert!(Plan { delta: 1e-9, ..first(Test::T, Greater) }.size().is_err());
    assert!(Plan { delta: f64::NAN, ..first(Test::T, Greater) }.size().is_err());
    assert!(acceptance(0.95, 1.0, 0).is_err() && acceptance(0.95, 1e-8, 0).is_err());
}
