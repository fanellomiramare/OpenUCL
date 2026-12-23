//! The goodness of fit with nondetects against ProUCL 5.2: Statistical Tests → Goodness-of-Fit
//! Tests → With NDs → GOF Statistics, Full Precision, on Zn of Zn-Cu-two-zones-NDs.xls.

use openucl_core::Observation;
use openucl_core::censored::Ros;
use openucl_data::Series;
use openucl_report::graph::Nondetects::{self, *};
use openucl_report::{FULL_PRECISION, Focus, Source, gof, set_digits};

/// Each value with how many times it appears.
const DETECTS: [(f64, usize); 28] = [
    (3.0, 2),
    (4.0, 2),
    (5.0, 3),
    (6.0, 1),
    (7.0, 1),
    (8.0, 2),
    (9.0, 1),
    (10.0, 25),
    (11.0, 3),
    (12.0, 3),
    (13.0, 1),
    (14.0, 1),
    (15.0, 1),
    (17.0, 3),
    (18.0, 1),
    (19.0, 1),
    (20.0, 25),
    (23.0, 1),
    (25.0, 1),
    (29.0, 1),
    (30.0, 5),
    (33.0, 1),
    (40.0, 4),
    (50.0, 3),
    (60.0, 2),
    (70.0, 1),
    (90.0, 1),
    (620.0, 1),
];
const NONDETECTS: [(f64, usize); 2] = [(3.0, 2), (10.0, 18)];

fn series(observations: Vec<Observation>) -> Series {
    let rows = (1..=observations.len()).collect();
    Series {
        point: String::new(),
        parameter: "Zn".into(),
        observations,
        missing: 0,
        left_out: 0,
        times: vec![],
        clock: Default::default(),
        rows,
    }
}

fn zinc() -> Series {
    let all = |counts: &[(f64, usize)], one: fn(f64) -> Observation| -> Vec<Observation> {
        counts.iter().flat_map(|&(v, n)| std::iter::repeat_n(one(v), n)).collect()
    };
    series([all(&DETECTS, Observation::detect), all(&NONDETECTS, Observation::nondetect)].concat())
}

/// The statistic of the row that begins with `test`.
fn statistic(s: &Series, treatment: Nondetects, focus: Focus, test: &str) -> f64 {
    let section = gof::tests(s, treatment, focus, 0.05).unwrap();
    let row = section.rows.iter().find(|r| r.cells[0].contains(test));
    let text = &row.unwrap_or_else(|| panic!("no {test} in {:?}", section.rows)).cells[1];
    text.rsplit(' ').next().unwrap().parse().unwrap()
}

#[test]
fn every_treatment_as_proucl() {
    set_digits(FULL_PRECISION);
    let s = zinc();
    // ProUCL raises the gamma ROS values below 0.01 to 0.01, OpenUCL to 1% of the detection limit:
    // here the values are ProUCL's, 0.01 for the 20 nondetects the line puts below zero.
    let ros = Ros::gamma(&s.observations).unwrap();
    assert_eq!(ros.raised, 20);
    let raised = std::iter::repeat_n(0.01, ros.raised);
    let as_proucl = series(ros.data[..97].iter().copied().chain(raised).map(Observation::detect).collect());
    let near = |found: f64, printed: f64, what: &str| {
        assert!((found - printed).abs() < 2e-6, "{what}: {found} != {printed}");
    };
    // R, then Lilliefors, or Anderson-Darling and Kolmogorov-Smirnov.
    for (treatment, focus, r, statistics) in [
        (Hidden, Focus::Normal, 0.4469976, [0.3592313, 0.0]),
        (AtLimit, Focus::Normal, 0.4315566, [0.3649129, 0.0]),
        (HalfLimit, Focus::Normal, 0.4439804, [0.3607978, 0.0]),
        (NormalRos, Focus::Normal, 0.5754998, [0.3008610, 0.0]),
        (Hidden, Focus::Gamma, 0.6266804, [6.7050053, 0.2636019]),
        (AtLimit, Focus::Gamma, 0.6086240, [9.2017499, 0.2567095]),
        (HalfLimit, Focus::Gamma, 0.6289460, [5.9787353, 0.2296140]),
        (GammaRos, Focus::Gamma, 0.7076930, [9.2563557, 0.2646865]),
        (Hidden, Focus::Lognormal, 0.9493149, [0.1710350, 0.0]),
        (AtLimit, Focus::Lognormal, 0.9374752, [0.1896849, 0.0]),
        (HalfLimit, Focus::Lognormal, 0.9662549, [0.1260698, 0.0]),
        (LognormalRos, Focus::Lognormal, 0.9748412, [0.1251927, 0.0]),
    ] {
        let what = format!("{treatment:?} {focus:?}");
        let (s, treatment) = if treatment == GammaRos { (&as_proucl, Hidden) } else { (&s, treatment) };
        let cells = gof::cells(s, treatment, 0.05).unwrap();
        let at = gof::DISTRIBUTIONS.iter().position(|f| *f == focus).unwrap();
        near(cells[at].plot.as_ref().unwrap().r, r, &what);
        assert_eq!(gof::phrase(cells[at].conclusion), "does not fit", "{what}");
        if focus == Focus::Gamma {
            // ProUCL takes 1 - F at 620, which has few digits left (R: 9.201734 for AtLimit).
            let a2 = statistic(s, treatment, focus, "A-D");
            assert!((a2 - statistics[0]).abs() < 3e-5, "{what}: {a2}");
            near(statistic(s, treatment, focus, "K-S"), statistics[1], &what);
        } else {
            near(statistic(s, treatment, focus, "Lilliefors"), statistics[0], &what);
        }
    }
    set_digits(6);
}

#[test]
fn the_sheet_has_every_treatment() {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    let s = zinc();
    let report = gof::report(&s, &source, 0.05).unwrap();
    assert_eq!(report.cells.len(), gof::HEADER.len());
    // Normal ROS gives values below zero: no gamma, no lognormal.
    let at = gof::first_column(NormalRos);
    assert_eq!(gof::HEADER[at], "normal_nros");
    assert_eq!(report.cells[at..at + 3], ["does not fit", "not defined", "not defined"]);
    let text = report.sheet.render_text();
    for part in ["(LOG ROS)", "DL/2 (substituted)", "Censored plot"] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    let note = gof::censored_note(&s, Focus::Lognormal).unwrap();
    assert!(!note.contains("ProUCL") && note.contains("(Helsel-Cohn)"), "{note}");

    // Without nondetects there is one treatment, and nothing on the others.
    let detects = series(s.observations.iter().copied().filter(|o| !o.nondetect).collect());
    let plain = gof::report(&detects, &source, 0.05).unwrap();
    assert_eq!(plain.cells[5..8], report.cells[5..8]);
    assert_eq!(plain.cells.len(), gof::HEADER.len());
    assert!(plain.cells[5..].chunks(3).all(|c| c == &plain.cells[5..8]));
    assert!(!plain.sheet.render_text().contains("ROS"));
    assert_eq!(gof::censored_note(&detects, Focus::Normal), None);
    let few = series(s.observations[..2].to_vec());
    assert!(gof::report(&few, &source, 0.05).is_err());
}
