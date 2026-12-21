//! Values computed in R 4.6.2 and tables printed by ProUCL 5.2, above all where this
//! engine departs from OpenUCL 0.16.2 (C#) or from ProUCL.

use openucl_core::anova::{Anova, KruskalWallis};
use openucl_core::btv::{Btv, BtvOptions, NdBtv};
use openucl_core::lognormal::hall_bootstrap;
use openucl_core::noncentral_t::tolerance_factor;
use openucl_core::outliers::{Dixon, Rosner};
use openucl_core::trend::Trend;
use openucl_core::ucl::Bootstrap;
use openucl_core::{Alternative, Observation, one_sample, two_sample};

const X: [f64; 7] = [2.1, 3.4, 1.9, 5.6, 4.4, 3.3, 2.8];
const Y: [f64; 6] = [4.1, 6.6, 5.2, 7.9, 3.9, 6.1];

#[track_caller]
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-9 * expected.abs(), "{actual} != {expected}");
}

/// qt(cc, n-1, ncp) / sqrt(n), confirmed by numerical integration; at n = 5000 only the
/// integral counts, because R's qt gives up above ncp = 37.62.
#[test]
fn tolerance_factors() {
    for (n, cc, coverage, k) in [
        (3, 0.95, 0.9, 6.155281103335),
        (3, 0.99, 0.95, 17.37019619488),
        (4, 0.95, 0.95, 5.143874861009),
        (5, 0.9, 0.5, 0.685670690465),
        (10, 0.95, 0.3, -0.004368895531842),
        (10, 0.95, 0.95, 2.910963413081),
        (56, 0.95, 0.95, 2.0377386135),
        (400, 0.95, 0.95, 1.777760789375),
        (5000, 0.95, 0.95, 1.681045362319),
    ] {
        close(tolerance_factor(n, cc, coverage).unwrap(), k);
    }
}

/// which.min(abs(pbinom(0:(n-1), n, 0.95) - 0.95)). The C# engine took the minimum of
/// the sample from n = 249.
#[test]
fn nonparametric_utl_of_large_samples() {
    for (n, order, cc) in [
        (237, 231, 0.954216785051),
        (249, 242, 0.9333258090678),
        (300, 291, 0.9350303191362),
        (5000, 4776, 0.952796318284),
    ] {
        let data: Vec<f64> = (1..=n).map(f64::from).collect();
        let np = Btv::compute(&data, BtvOptions::default()).unwrap().nonparametric;
        assert_eq!((np.utl_order, np.utl), (order, order as f64));
        close(np.utl_achieved_cc, cc);
    }
}

/// With nondetects the order statistics come from all values, nondetects at their DL, as
/// ProUCL does (on Zn-Cu-two-zones-NDs.xls both give UPL 51 and r = 115 of 117).
#[test]
fn nonparametric_btvs_with_nondetects_use_every_value() {
    let mut data: Vec<Observation> = (1..=17).map(|v| Observation::detect(v as f64)).collect();
    data.extend([30.0; 3].map(Observation::nondetect));
    let b = NdBtv::compute(&data, BtvOptions::default()).unwrap();
    let all: Vec<f64> = data.iter().map(|o| o.value).collect();
    assert_eq!(b.nonparametric, Btv::compute(&all, BtvOptions::default()).unwrap().nonparametric);
    assert_eq!((b.nonparametric.upl, b.max_dl), (30.0, 30.0));
}

/// ProUCL 5.2 on Al-with-Outlier.xls (TG Table 7-5): mean, sd, outlier and test value of
/// each stage. ProUCL's first stage has the population sd, 7315 and 2.695.
#[test]
fn rosner_stages_match_proucl() {
    let aluminum = [
        6280., 3830., 3900., 5130., 9310., 15300., 9730., 7840., 10400., 16200., 6350., 10700., 15400.,
        12500., 2850., 9040., 2700., 1710., 3430., 6790., 11600., 4110., 7230., 4610., 25000., 30000.,
        24000., 22000.,
    ];
    let test = Rosner::compute(&aluminum, 10).unwrap();
    let table = [
        (10284., 7449., 30000., 2.647),
        (9553., 6490., 25000., 2.38),
        (8959., 5822., 24000., 2.584),
        (8358., 5050., 22000., 2.702),
        (7789., 4264., 16200., 1.973),
        (7423., 3956., 15400., 2.016),
        (7061., 3637., 15300., 2.265),
        (6669., 3215., 12500., 1.814),
        (6377., 3000., 11600., 1.741),
    ];
    for (step, (mean, sd, value, statistic)) in test.steps.iter().zip(table) {
        assert_eq!((step.mean.round(), step.sd.round(), step.value), (mean, sd, value));
        assert!((step.statistic - statistic).abs() < 6e-4, "{step:?}");
    }
    // ProUCL prints 2.88 and 3.2, then 2.86 and 3.18.
    close(test.steps[0].critical_5, 2.876209134338);
    close(test.steps[0].critical_1, 3.198850919940);
    assert_eq!((test.outliers_5(), test.outliers_1()), (0, 0));
}

#[test]
fn rosner_counts_every_stage_up_to_the_last_rejection() {
    let mut data: Vec<f64> = (0..30).map(|i| 10.0 + f64::from(i % 7)).collect();
    data.extend([60.0, 61.0, 200.0]);
    assert_eq!(Rosner::compute(&data, 5).unwrap().outliers_1(), 3);
}

/// Two-sided 10%, 5% and 1% of Rorabacher (1991) are one-sided 5%, 2.5% and 0.5%; the
/// one-sided 10%, 5% and 1% below are Dixon's (1951) tables.
#[test]
fn dixon_critical_values_match_the_historical_tables() {
    for (n, table) in [
        (3, [0.886, 0.941, 0.988]),
        (7, [0.434, 0.507, 0.637]),
        (10, [0.409, 0.477, 0.597]),
        (13, [0.467, 0.521, 0.615]),
        (25, [0.360, 0.406, 0.489]),
    ] {
        let data: Vec<f64> = (1..=n).map(f64::from).collect();
        let critical = Dixon::compute(&data).unwrap().critical;
        for (c, expected) in critical.iter().zip(table) {
            assert!((c - expected).abs() < 2e-3, "n={n}: {critical:?}");
        }
    }
}

#[test]
fn two_samples_and_groups() {
    let f = two_sample::f_test(&X, &Y).unwrap();
    close(f.f, 1.400789177001);
    close(f.p_value, 0.6864766651782);
    let less = Alternative::Less;
    close(
        two_sample::wmw_test(&X.map(Observation::detect), &Y.map(Observation::detect), less).unwrap().p_value,
        0.0134045653578,
    );
    close(two_sample::t_test(&X, &Y, less).unwrap().p_value, 0.007288351605312);
    close(two_sample::satterthwaite_test(&X, &Y, less).unwrap().p_value, 0.008637683395196);
    let groups = [X.to_vec(), Y.to_vec(), vec![1.0, 2.1, 3.4, 9.0]];
    let observations = groups.clone().map(|g| g.into_iter().map(Observation::detect).collect());
    let (a, k) = (Anova::compute(&groups).unwrap(), KruskalWallis::compute(&observations).unwrap());
    close(a.f, 2.05830449999);
    close(a.p_value, 0.1645727289125);
    close(k.h, 4.916344916345);
    close(k.p_value, 0.08559122967319);
}

/// R 4.6.2, wilcox.test(exact = FALSE) after giving one low value to everything below the
/// largest DL. First pair: ProUCL's WMW-with NDs.xls, largest DL 11.
#[test]
fn wmw_ties_everything_below_the_largest_detection_limit() {
    let sample = |values: &[f64], nondetects: &[usize]| -> Vec<Observation> {
        let observation =
            |(i, v): (usize, &f64)| Observation { value: *v, nondetect: nondetects.contains(&i) };
        values.iter().enumerate().map(observation).collect()
    };
    let p = |x: &[Observation], y: &[Observation], side| two_sample::wmw_test(x, y, side).unwrap().p_value;
    let site = sample(&[2.0, 4.0, 8.0, 17.0, 20.0, 25.0, 34.0, 35.0, 40.0, 43.0, 11.0], &[1, 2, 10]);
    let background = sample(&[1.0, 4.0, 5.0, 7.0, 12.0, 15.0, 18.0, 21.0, 25.0, 27.0, 9.0], &[1, 3, 10]);
    close(p(&site, &background, Alternative::Greater), 0.116919593388);
    close(p(&site, &background, Alternative::Less), 0.895904894198);
    // A detect equal to the largest DL stays above it; ProUCL ties it (docs/differences-from-proucl.md).
    let (x, y) = (sample(&[5.0, 5.0, 8.0, 9.0], &[0]), sample(&[5.0, 1.0, 6.0, 2.0], &[0, 3]));
    close(p(&x, &y, Alternative::Greater), 0.109301868604);
    let only_nondetects = sample(&[1.0, 2.0], &[0, 1]);
    assert!(two_sample::wmw_test(&only_nondetects, &only_nondetects, Alternative::Less).is_err());
}

#[test]
fn one_sample_and_trend() {
    let greater = Alternative::Greater;
    let signed_rank = one_sample::signed_rank_test(&X.map(Observation::detect), 2.5, greater).unwrap();
    close(signed_rank.p_value, 0.078125);
    assert!(signed_rank.rejects(0.10) && !signed_rank.rejects(0.05));
    close(one_sample::sign_test(&X.map(Observation::detect), 2.5, greater).unwrap().p_value, 0.2265625);
    let r = Trend::compute(&[], &X, 0.05).unwrap().regression;
    close(r.slope, 0.1571428571429);
    close(r.p_value, 0.5715961342708);
    close(r.r2, 0.06820744081172);
}

/// R 4.6.2, kruskal.test after giving one low value to everything below the largest DL, 4.
#[test]
fn kruskal_wallis_ties_everything_below_the_largest_detection_limit() {
    let (d, nd) = (Observation::detect, Observation::nondetect);
    let groups = [
        vec![nd(4.0), d(2.0), d(6.0), d(9.0)],
        vec![nd(1.0), nd(2.0), d(4.0), d(5.0), nd(4.0)],
        vec![d(7.0), d(8.0), d(12.0), d(3.0)],
    ];
    let k = KruskalWallis::compute(&groups).unwrap();
    close(k.h, 2.9626139817629);
    close(k.p_value, 0.2273403623444);
    // A nondetect above every detect leaves nothing to rank.
    assert!(KruskalWallis::compute(&[vec![nd(20.0), d(1.0)], vec![d(3.0), d(5.0)]]).is_err());
}

/// Cs = 3. Sign: 2 above (4, 7) and 3 below (1, <1, <2); 3, <3 and <8 are left out.
/// Signed-rank: differences 1, 4, -2, -2.5, -2, -1.5 and 1 (the 3 is left out), hence
/// T+ = 1.5 + 7 + 1.5 = 10; p-values from all 128 sign assignments.
#[test]
fn one_sample_tests_with_nondetects() {
    let mut data = [4.0, 7.0, 3.0, 1.0].map(Observation::detect).to_vec();
    data.extend([1.0, 2.0, 3.0, 8.0].map(Observation::nondetect));
    for (side, sign, signed_rank) in [
        (Alternative::Greater, (2.0, 26.0 / 32.0), 97.0 / 128.0),
        (Alternative::Less, (3.0, 0.5), 33.0 / 128.0),
    ] {
        let test = one_sample::sign_test(&data, 3.0, side).unwrap();
        assert_eq!(test.statistic, sign.0);
        close(test.p_value, sign.1);
        let test = one_sample::signed_rank_test(&data, 3.0, side).unwrap();
        assert_eq!(test.statistic, 10.0);
        close(test.p_value, signed_rank);
    }
    assert!(one_sample::sign_test(&[Observation::nondetect(5.0)], 3.0, Alternative::Less).is_err());
}

/// |0.1 - 0.2| and |0.3 - 0.2| tie: ranks 1.5 and 1.5, then 3.
#[test]
fn decimal_ties_share_their_rank() {
    let test =
        one_sample::signed_rank_test(&[0.1, 0.3, 0.6].map(Observation::detect), 0.2, Alternative::Greater)
            .unwrap();
    assert_eq!(test.statistic, 4.5);
}

#[test]
fn constant_data_are_refused() {
    let constant = [0.1; 30];
    assert!(Btv::compute(&constant, BtvOptions::default()).is_err());
    assert!(one_sample::t_test(&constant, 0.1, Alternative::Less).is_err());
    let sample = constant.map(Observation::detect);
    assert!(two_sample::wmw_test(&sample, &sample, Alternative::Less).is_err());
    assert!(Dixon::compute(&constant[..5]).is_err());
    assert!(Anova::compute(&[constant.to_vec(), constant.to_vec()]).is_err());
}

/// 2.9e18 in the C# engine.
#[test]
fn hall_bootstrap_survives_constant_resamples() {
    let data = [0.045037142090960866, 1.6590219108293816, 0.8548453217994176];
    let ucl = hall_bootstrap(&data, 0.95, Bootstrap::default()).unwrap();
    assert!(ucl > 0.85 && ucl < 100.0, "{ucl}");
}

#[test]
fn dixon_finds_an_outlier_beside_tied_values() {
    let d = Dixon::compute(&[5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 90.0]).unwrap();
    assert_eq!((d.low_statistic, d.high_statistic), (0.0, 1.0));
}

/// On symmetric data Hall's formula takes its limit for zero skewness.
#[test]
fn hall_bootstrap_holds_without_skewness() {
    let hall = |data: &[f64]| {
        openucl_core::lognormal::hall_bootstrap(data, 0.95, openucl_core::ucl::Bootstrap::default()).unwrap()
    };
    let symmetric = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let (exact, nearby) = (hall(&symmetric), hall(&symmetric.map(|v| v + 1e-7 * v * v)));
    assert!((exact - nearby).abs() < 1e-4, "{exact} {nearby}");
    assert!((5.0..7.0).contains(&exact), "{exact}");
}

/// ProUCL 5.2's Shapiro-Wilk (decision #94, plan 1.2) against its live output: the 1965 table
/// up to n = 50 (run M on SuperFund, run K on the Oahu detects), AS 181 above (silver, n = 56).
#[test]
fn shapiro_wilk_as_proucl_matches_its_output() {
    use openucl_core::gof::ProUclShapiroWilk;
    let w = |x: &[f64]| ProUclShapiroWilk::compute(x).unwrap();
    let aluminum = [
        6280., 3830., 3900., 5130., 9310., 15300., 9730., 7840., 10400., 16200., 6350., 10700., 15400.,
        12500., 2850., 9040., 2700., 1710., 3430., 6790., 11600., 4110., 7230., 4610.,
    ];
    let iron = [
        4600., 4330., 13000., 4300., 11300., 18700., 10000., 8900., 12400., 18200., 7340., 10900., 14400.,
        11800., 4090., 15300., 6030., 3060., 4470., 9230.,
    ];
    let vanadium =
        [12., 8.4, 11., 9., 22., 32., 19., 17., 21., 32., 15., 21., 28., 25., 8., 24., 11., 7.2, 8.1, 16.];
    let oahu = [0.5, 0.5, 0.5, 0.6, 0.7, 0.7, 0.9, 1.5, 1.7, 2.8, 3.2];
    for (x, expected) in
        [(&aluminum[..], 0.9391002), (&iron, 0.9360343), (&vanadium, 0.9245089), (&oahu, 0.7767117)]
    {
        assert!((w(x).w - expected).abs() < 5e-7, "W {} expected {expected}", w(x).w);
        assert_eq!(w(x).p_value, None, "ProUCL uses the 1965 table up to n = 50");
    }
    let aluminum = w(&aluminum);
    assert_eq!(aluminum.critical_value(0.05), Some(0.916));
    assert_eq!(aluminum.passes(0.05), Some(true));
    assert_eq!(aluminum.passes(0.03), None);

    let silver: Vec<f64> =
        "0.1 0.1 0.1 0.1 0.2 0.2 0.2 0.2 0.2 0.3 0.5 0.5 0.7 0.8 1 1 1 1 1 1 1 1 1 1 1 1 1 1.2 1.4 \
                            1.5 2 2 2 2 2 2.5 2.7 3.2 4.4 5 5 5 5 6 10 10 10 10 10 10 20 20 20 25 90 560"
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
    let logs = |x: &[f64]| x.iter().map(|v| v.ln()).collect::<Vec<_>>();
    let without_560 = &silver[..55];
    for (x, expected_w, expected_p) in [
        (silver.clone(), 0.2058465, None),
        (logs(&silver), 0.9512797, Some(0.0464454)),
        (without_560.to_vec(), 0.4256735, None),
        (logs(without_560), 0.9589167, Some(0.1141161)),
    ] {
        let sw = w(&x);
        assert!((sw.w - expected_w).abs() < 5e-7, "W {} expected {expected_w}", sw.w);
        if let Some(p) = expected_p {
            // ProUCL's p differs by up to 4e-7 (single precision in AS 181).
            assert!((sw.p_value.unwrap() - p).abs() < 5e-7, "p {:?} expected {p}", sw.p_value);
        }
    }
}
