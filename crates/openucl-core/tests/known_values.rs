//! Values computed in R 4.6.2 and tables printed by ProUCL 5.2, above all where this
//! engine departs from OpenUCL 0.16.2 (C#) or from ProUCL.

use openucl_core::anova::{Anova, KruskalWallis};
use openucl_core::btv::{Btv, BtvOptions, NdBtv};
use openucl_core::gamma::GammaGof;
use openucl_core::lognormal::hall_bootstrap;
use openucl_core::noncentral_t::tolerance_factor;
use openucl_core::outliers::{Dixon, Rosner};
use openucl_core::special::{gamma_p, gamma_q};
use openucl_core::trend::Trend;
use openucl_core::ucl::{Bootstrap, Ucls};
use openucl_core::ucl_nd::NdUcls;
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
    // Tarone-ware-data.xls: F below its median, so the smaller tail is the lower one (R var.test).
    let (comp, background) = ([6.4, 10.9, 7.0, 14.3, 1.9, 10.0, 6.8], [101.5, 108.7, 105.1]);
    close(two_sample::f_test(&comp, &background).unwrap().p_value, 0.96370473665299);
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
/// SuperFund.xls, one of ProUCL's example files.
#[rustfmt::skip]
const ALUMINUM: [f64; 24] = [6280.0, 3830.0, 3900.0, 5130.0, 9310.0, 15300.0, 9730.0, 7840.0, 10400.0, 16200.0, 6350.0, 10700.0, 15400.0, 12500.0, 2850.0, 9040.0, 2700.0, 1710.0, 3430.0, 6790.0, 11600.0, 4110.0, 7230.0, 4610.0];
#[rustfmt::skip]
const IRON: [f64; 20] = [4600.0, 4330.0, 13000.0, 4300.0, 11300.0, 18700.0, 10000.0, 8900.0, 12400.0, 18200.0, 7340.0, 10900.0, 14400.0, 11800.0, 4090.0, 15300.0, 6030.0, 3060.0, 4470.0, 9230.0];
#[rustfmt::skip]
const THALLIUM: [f64; 24] = [0.0835, 0.068, 0.155, 0.0665, 0.071, 0.427, 0.352, 0.228, 0.068, 0.456, 0.067, 0.0695, 0.07, 0.214, 0.0665, 0.4355, 0.0675, 0.066, 0.067, 0.068, 0.13, 0.068, 0.095, 0.07];

/// Live ProUCL 5.2 on SuperFund.xls (sign, signed-rank with its z, t with S = 1000) and R 4.6.2
/// (wilcox.test, exact).
#[test]
fn two_sided_tests_and_the_substantial_difference() {
    let two = Alternative::TwoSided;
    let data = ALUMINUM.map(Observation::detect);
    close(one_sample::t_test(&ALUMINUM, 8000.0, two).unwrap().p_value, 0.8107444474968);
    close(one_sample::sign_test(&data, 8000.0, two).unwrap().p_value, 0.5412561893463);
    let exact = one_sample::signed_rank_test(&data, 8000.0, two).unwrap();
    assert_eq!(exact.statistic, 134.0);
    close(exact.p_value, 0.6634435653687);
    let z = one_sample::signed_rank_approximation(&data, 8000.0, two).unwrap();
    close(z.statistic, -0.4428571428571);
    close(z.p_value, 0.6578690681332);
    let shifted = IRON.map(|v| v + 1000.0);
    let less = Alternative::Less;
    let pooled = two_sample::t_test(&ALUMINUM, &shifted, less).unwrap();
    close(pooled.statistic, -2.066566103554);
    close(pooled.p_value, 0.02248839524739);
    close(two_sample::satterthwaite_test(&ALUMINUM, &shifted, less).unwrap().p_value, 0.02395193776689);
    let iron = IRON.map(Observation::detect);
    // At the centre of the distribution the correction must not go past it.
    let same = two_sample::wmw_test(&iron, &iron, two).unwrap();
    assert_eq!((same.statistic, same.p_value), (0.0, 1.0));
}

/// The approximate p of live ProUCL 5.2 (aluminum) and of the TG's Table 6-3 (thallium), and R 4.6.2
/// (binom.test one-sided; twice the smaller tail).
#[test]
fn proportion_test() {
    let two = Alternative::TwoSided;
    let test = |data: &[f64], cs, p0, side| {
        let data: Vec<_> = data.iter().copied().map(Observation::detect).collect();
        one_sample::proportion_test(&data, cs, p0, side).unwrap()
    };
    let aluminum = test(&ALUMINUM, 10000.0, 0.1, two);
    assert_eq!((aluminum.above, aluminum.n), (7, 24));
    close(aluminum.exact.p_value, 0.01491229387653);
    close(test(&ALUMINUM, 10000.0, 0.1, Alternative::Greater).exact.p_value, 0.007456146938263);
    // Printed by live ProUCL (0.0052757) although n P0 is 2.4.
    assert!((aluminum.approximate.p_value - 0.0052757).abs() < 1e-7);
    assert!((aluminum.expected - 2.4).abs() < 1e-12);
    let thallium = test(&THALLIUM, 0.2, 0.1, two);
    assert_eq!(thallium.above, 6);
    assert!((thallium.approximate.p_value - 0.0349).abs() < 5e-5);
    // ProUCL, zinc of Zn-Cu-two-zones-NDs: 51 of 117 above 15.
    let zinc: Vec<f64> = (0..117).map(|i| if i < 51 { 20.0 } else { 10.0 }).collect();
    let z = test(&zinc, 15.0, 0.1, Alternative::Greater).approximate;
    close(z.statistic, 11.95687089641);
    close(test(&zinc, 15.0, 0.5, two).exact.p_value, 0.1953490594046);
    close(test(&[1.0, 2.0], 5.0, 0.5, Alternative::Less).exact.p_value, 0.25);
    let mixed = [Observation::detect(9.0), Observation::nondetect(5.0)];
    assert_eq!(one_sample::proportion_test(&mixed, 5.0, 0.5, two).unwrap().above, 1);
    assert!(one_sample::proportion_test(&mixed, 4.0, 0.5, two).is_err(), "<5 may be above 4");
}

/// Below the published tables (n = 5): the values of an independent simulation in NumPy, 4 million samples each.
#[test]
fn gamma_critical_values_with_3_and_4_observations() {
    for (n, k_hat, a2, d) in [
        (3, 0.5, 0.5918, 0.4248),
        (3, 20.0, 0.5837, 0.4169),
        (4, 0.5, 0.6807, 0.4101),
        (4, 2.0, 0.6609, 0.3981),
        (4, 20.0, 0.6569, 0.3943),
    ] {
        let gof = openucl_core::gamma::GammaGof { n, k_hat, a2: 0.0, d: 0.0 };
        assert!((gof.a2_critical(0.05).unwrap() - a2).abs() < 0.0005, "A-D, n = {n}, k = {k_hat}");
        assert!((gof.d_critical(0.05).unwrap() - d).abs() < 0.0005, "K-S, n = {n}, k = {k_hat}");
    }
}

/// pgamma of R. Audit S5, 9: with 1000 terms the sums stopped short, and data that hardly vary
/// were "not gamma".
#[test]
fn incomplete_gamma_of_a_large_shape() {
    #[rustfmt::skip]
    let known = [
        (9e4, 88200.0, 7.73632114145489e-10, 0.999999999226368),
        (9e4, 89400.0, 0.0225698628762405, 0.977430137123759),
        (9e4, 89910.0, 0.382474274874497, 0.617525725125503),
        (9e4, 90000.0, 0.500443269227808, 0.499556730772192),
        (9e4, 90300.0, 0.84134519310295, 0.15865480689705),
        (9e4, 91200.0, 0.999966041748025, 3.39582519745911e-05),
        (1.1e5, 108010.02512578676, 7.92054476610888e-10, 0.999999999207945),
        (1.1e5, 109336.67504192892, 0.0225870982121877, 0.977412901787812),
        (1.1e5, 109900.50125628934, 0.382437447744211, 0.617562552255789),
        (1.1e5, 110000.0, 0.500400952098159, 0.499599047901841),
        (1.1e5, 110331.66247903554, 0.841345111906541, 0.158654888093459),
        (1.1e5, 111326.64991614217, 0.999966264997763, 3.37350022371066e-05),
        (1.26e7, 12578702.112780841, 9.66793823478322e-10, 0.999999999033206),
        (1.26e7, 12592900.70426028, 0.0227349195744491, 0.977265080425551),
        (1.26e7, 12598935.105639042, 0.382121169621841, 0.617878830378159),
        (1.26e7, 12600000.0, 0.500037463085091, 0.499962536914909),
        (1.26e7, 12603549.647869859, 0.841344749268513, 0.158655250731487),
        (1.26e7, 12614198.59147944, 0.999968139845818, 3.18601541821712e-05),
        (1e13, 9999981026334.04, 9.86565229500165e-10, 0.999999999013435),
        (1e13, 9999993675444.68, 0.022750114875148, 0.977249885124852),
        (1e13, 9999999051316.701, 0.382088614300907, 0.617911385699093),
        (1e13, 10000000000000.0, 0.500000042052209, 0.499999957947791),
        (1e13, 10000003162277.66, 0.841344746067619, 0.158655253932381),
        (1e13, 10000012649110.64, 0.99996832854656, 3.1671453439844e-05),
    ];
    for (a, x, p, q) in known {
        let (mine_p, mine_q) = (gamma_p(a, x), gamma_q(a, x));
        assert!((mine_p - p).abs() < 1e-9 && (mine_q - q).abs() < 1e-9, "{a} {x}: {mine_p} {mine_q}");
    }
    let nearly_constant = [999.2, 999.6, 999.9, 1000.0, 1000.1, 1000.3, 1000.4, 1000.9, 1001.1, 1001.3];
    let gof = GammaGof::compute(&nearly_constant).unwrap();
    assert!((gof.d - 0.1366593694).abs() < 1e-5 && (gof.a2 - 0.2044137723).abs() < 1e-5, "{gof:?}");
}

/// Audit S5, 3: rounding left a spread to resamples of one repeated value, and the limit was 6e7.
/// R, with a million resamples: 0.7365466.
#[test]
fn bootstrap_t_survives_repeated_values() {
    let ucl = |data: &[f64]| Ucls::compute(data, 0.95, Bootstrap::default()).unwrap();
    let limit = ucl(&[0.1, 0.1, 0.1, 0.4, 0.9]).bootstrap_t;
    close(limit, ucl(&[10.0, 10.0, 10.0, 40.0, 90.0]).bootstrap_t / 100.0);
    assert!((limit / 0.7365466 - 1.0).abs() < 0.05, "{limit}");
    // Id5 of ProUCL's ASHALL7groups.xls, well 6: 1e8 when the spread came from the sum of the squares.
    let counts = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 9, 1, 9, 1].map(f64::from);
    assert!(ucl(&counts).bootstrap_t < 10.0);
}

/// Audit S5, 8: equal means differed in the last digit, and the BCA limit with the unit.
#[test]
fn bootstrap_limits_follow_the_unit_of_the_data() {
    for n in 4..=20_usize {
        // One decimal, many ties.
        let tenths: Vec<f64> = (0..n).map(|i| ((i * i * 7 + 3 * i) % 13 + 11) as f64).collect();
        let limits = |unit: f64| -> Vec<f64> {
            // As a file is read: the double nearest to the decimal number.
            let read = |v: &f64| if unit < 1.0 { v / 10.0 } else { v * unit };
            let data: Vec<f64> = tenths.iter().map(read).collect();
            let u = Ucls::compute(&data, 0.95, Bootstrap::default()).unwrap();
            let hall = hall_bootstrap(&data, 0.95, Bootstrap::default()).unwrap();
            let censored: Vec<Observation> = data
                .iter()
                .enumerate()
                .map(|(i, v)| Observation { value: *v, nondetect: i % 4 == 1 })
                .collect();
            let nd = NdUcls::compute(&censored, 0.95, Bootstrap::default()).unwrap();
            vec![
                u.standard_bootstrap,
                u.percentile_bootstrap,
                u.bca_bootstrap,
                u.bootstrap_t,
                hall,
                nd.km_percentile_bootstrap,
                nd.km_bca_bootstrap,
                nd.km_bootstrap_t,
            ]
        };
        for (small, large) in limits(0.1).into_iter().zip(limits(100.0)) {
            close(small * 1000.0, large);
        }
    }
}
