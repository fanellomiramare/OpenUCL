//! The Excel workbook shows what the window shows: same words, same numbers, same order.

use openucl_core::btv::BtvOptions;
use openucl_core::{Alternative, Observation};
use openucl_data::{Cell, Clock, Series, Table};
use openucl_report::hypothesis::{self, Sample, TestOptions};
use openucl_report::workbook::{Entry, write};
use openucl_report::{Focus, Pick, Report, Source, btv, gof, outliers, stats, trend, ucl};

fn series(nondetects: bool) -> Series {
    let values = [3.1, 4.7, 2.2, 8.9, 5.5, 3.3, 12.4, 6.1, 4.4, 7.2, 2.9, 9.8, 5.1, 3.8, 6.6];
    let observations = values
        .iter()
        .enumerate()
        .map(
            |(i, v)| {
                if nondetects && i % 5 == 0 { Observation::nondetect(*v) } else { Observation::detect(*v) }
            },
        )
        .collect();
    Series {
        point: "Alluvial Fan".into(),
        parameter: "Zn".into(),
        observations,
        missing: 0,
        left_out: 0,
        times: vec![],
        clock: Default::default(),
        rows: vec![],
    }
}

/// random-136 of the reference data (n = 60): normal for OpenUCL at 0.01, not for ProUCL 5.2.
#[rustfmt::skip]
const RANDOM_136: [f64; 60] = [
    0.8333865288146491, 1.0782392701215349, 0.3214252799118958, 0.7264771178034205, 2.5932877277478776,
    1.6212924227139105, 2.236156453488088, 0.6091731055381705, 1.6786671889030174, 1.2297772856338636,
    1.489559803677169, 1.534948710328161, 0.9098568322858414, 2.241043987391833, 0.2314537295931051,
    0.8752960395538204, 0.5944544795676798, 0.8606012168030689, 0.7422446063845624, 1.1314978430568237,
    0.9246550280621981, 1.782346170621945, 0.8115939848430792, 0.7216432159906415, 0.9709786877927936,
    0.5077951951579226, 1.4822553732737982, 1.7069362320917745, 0.6608050935759621, 1.2177610967143584,
    0.8719019421146225, 0.5362805204061989, 1.7044551351596788, 0.8758486363784415, 2.0770210395664916,
    1.7517057907267124, 1.4516222921168984, 0.6910948903255475, 1.122914542014183, 0.9039370296144292,
    0.9520838028038291, 1.0163652403220005, 0.8968577979513339, 0.34398634068040146, 1.1888344954042447,
    0.7530777008894219, 1.5575462168700587, 0.800419630046311, 0.8063763982476402, 0.8544560212886275,
    1.3365521044315267, 1.306961551583245, 0.9562377190833546, 1.1303648245375906, 0.4471626338402758,
    1.2997313758103064, 0.8961926761321989, 0.47045345036956193, 0.40006898923714723, 2.1336438603483536,
];

fn random_136() -> Series {
    let observations = RANDOM_136.iter().map(|v| Observation::detect(*v)).collect();
    Series {
        point: String::new(),
        parameter: "random-136".into(),
        observations,
        missing: 0,
        left_out: 0,
        times: vec![],
        clock: Default::default(),
        rows: vec![],
    }
}

/// Every filled cell of a worksheet, row by row, as the text it shows.
fn cells(table: &Table) -> Vec<String> {
    // The reader names the empty cells of the first row V2, V3...
    let generated = |c: &str| c.strip_prefix('V').is_some_and(|n| n.parse::<usize>().is_ok());
    let mut out: Vec<String> =
        table.columns.iter().filter(|c| !c.is_empty() && !generated(c)).cloned().collect();
    for row in &table.rows {
        for cell in row {
            match cell {
                Cell::Empty => {}
                Cell::Number(v) | Cell::Written(v, _) => out.push(v.to_string()),
                Cell::Text(t) => out.push(t.clone()),
            }
        }
    }
    out
}

fn same(shown: &str, written: &str) -> bool {
    match (shown.parse::<f64>(), written.parse::<f64>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => shown == written,
    }
}

/// Every module and menu entry of the window: UCLs and BTVs, each distribution, with and
/// without nondetects.
fn reports() -> Vec<(String, Report)> {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    let mut out = vec![(
        "UCL random-136, ProUCL suggests otherwise".to_string(),
        ucl::report(&random_136(), &source, ucl::UclOptions::default(), Focus::All).unwrap(),
    )];
    for nondetects in [false, true] {
        for focus in Focus::MENU {
            let s = series(nondetects);
            let name = format!("{} nondetects {nondetects}", focus.label());
            let ucl = ucl::report(&s, &source, ucl::UclOptions::default(), focus).unwrap();
            out.push((format!("UCL {name}"), ucl));
            let btv = btv::report(&s, &source, BtvOptions::default(), focus).unwrap();
            out.push((format!("BTV {name}"), btv));
        }
        let s = series(nondetects);
        out.push((format!("GOF nondetects {nondetects}"), gof::report(&s, &source, 0.05).unwrap()));
        for log in [false, true] {
            out.push((
                format!("Stats log {log} nondetects {nondetects}"),
                stats::report(&s, &source, log).unwrap(),
            ));
        }
        for half_dl in [false, true] {
            let report = outliers::report(&s, &source, 1, half_dl).unwrap();
            out.push((format!("Outliers DL/2 {half_dl} nondetects {nondetects}"), report));
        }
        for alternative in [Alternative::Greater, Alternative::Less, Alternative::TwoSided] {
            let options = TestOptions { alpha: 0.05, alternative, difference: 0.0, p0: Some(0.1) };
            for test in [Pick::T, Pick::Sign, Pick::SignedRank, Pick::Proportion] {
                let report = hypothesis::one_sample(&s, &source, 5.0, options, test).unwrap();
                out.push((format!("Test1 {test:?} {alternative:?} nondetects {nondetects}"), report));
            }
            let mut other = series(nondetects);
            other.observations.iter_mut().for_each(|o| o.value *= 0.6);
            let sample =
                |s: &Series| Sample { name: s.parameter.clone(), observations: s.observations.clone() };
            for test in [Pick::T, Pick::Wmw, Pick::Gehan, Pick::TaroneWare] {
                let headers = vec![("input", source.to_string())];
                let report =
                    hypothesis::two_sample(&sample(&s), &sample(&other), headers, options, test).unwrap();
                out.push((format!("Test2 {test:?} {alternative:?} nondetects {nondetects}"), report));
            }
        }
        let mut other = series(nondetects);
        other.point = "Basin Trough".into();
        for test in [Pick::Anova, Pick::KruskalWallis] {
            let report = hypothesis::anova(&[&s, &other], &source, 0.05, test).unwrap();
            out.push((format!("ANOVA {test:?} nondetects {nondetects}"), report));
        }
        let mut timed = series(nondetects);
        timed.times = (0..15).map(|i| f64::from(i / 2)).collect();
        for clock in [Clock::Events, Clock::Numbers, Clock::Dates] {
            timed.clock = clock;
            let report = trend::report(&timed, &source, 0.05, clock != Clock::Events).unwrap();
            out.push((format!("Trend {clock:?} nondetects {nondetects}"), report));
        }
    }
    out
}

fn value(report: &Report, section: &str, label: &str) -> String {
    let section = report.sheet.sections.iter().find(|s| s.name.starts_with(section)).expect(section);
    section.rows.iter().find(|r| r.cells[0] == label).expect(label).cells[1].clone()
}

/// 0.1 + 0.2 is 0.30000000000000004: the value 0.3 is equal to the reference, not below it.
#[test]
fn the_reference_with_a_substantial_difference_is_a_plain_number() {
    let mut s = series(false);
    s.observations = [0.3, 0.1, 0.5, 0.2].map(Observation::detect).to_vec();
    let options = TestOptions { alpha: 0.05, alternative: Alternative::Less, difference: 0.2, p0: None };
    let source = Source::of_bytes("test".into(), b"test");
    let report = hypothesis::one_sample(&s, &source, 0.1, options, Pick::Sign).unwrap();
    assert!(report.sheet.key.iter().any(|f| f.value == "1 / 2"), "{:?}", report.sheet.key);
}

#[test]
fn general_statistics_have_kaplan_meier_only_with_nondetects_and_percentiles_of_all_values() {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    let full = stats::report(&series(false), &source, false).unwrap();
    let censored = stats::report(&series(true), &source, false).unwrap();
    assert!(full.sheet.sections.iter().all(|s| !s.name.starts_with("Kaplan-Meier")));
    assert_eq!(value(&censored, "Kaplan-Meier", "nondetects"), "3");
    assert_eq!(value(&full, "values", "number"), "15");
    assert_eq!(value(&censored, "detected values", "number"), "12");
    // Nondetects stay at their detection limit in the percentiles: the same as without them.
    assert_eq!(value(&full, "percentiles", "50% (median)"), value(&censored, "percentiles", "50% (median)"));
    assert_eq!(value(&full, "percentiles", "50% (median)"), "5.1");
    let log = stats::report(&series(false), &source, true).unwrap();
    assert_eq!(value(&log, "values (logarithms)", "maximum"), openucl_report::num(12.4_f64.ln()));
    let mut zero = series(false);
    zero.observations[0] = Observation::detect(0.0);
    assert!(stats::report(&zero, &source, true).unwrap_err().contains("zero or negative"));
}

#[test]
fn outlier_tests_leave_nondetects_out_or_take_them_at_half_their_limit() {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    let s = series(true);
    let detects = outliers::report(&s, &source, 1, false).unwrap();
    let half = outliers::report(&s, &source, 1, true).unwrap();
    assert_eq!(detects.sheet.key[0].value, "12");
    assert_eq!(half.sheet.key[0].value, "15");
    assert_eq!(half.sheet.key[0].detail, "3 NDs at DL/2");
    // Dixon below 25 values: the smallest nondetect halved, 2.9 / 2, is the low suspect.
    let dixon = half.sheet.sections.iter().find(|s| s.name.starts_with("dixon")).unwrap();
    assert_eq!(dixon.rows[0].cells[1], "1.45");
    assert_eq!(half.sheet.key[1].label, "Outliers at 5%");
}

#[test]
fn the_workbook_holds_every_word_and_number_of_the_sheet_in_order() {
    for (case, report) in reports() {
        let sheet = &report.sheet;
        assert!(sheet.key.len() >= 2, "{case}: key results");

        let dir = std::env::temp_dir().join(format!("openucl-workbook-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}.xlsx", case.replace([' ', '/'], "-")));
        let entries = [
            Entry { name: "Zn · Alluvial Fan", outcome: Ok(&report) },
            Entry { name: "Cu · Alluvial Fan", outcome: Err("fewer than 3 detects") },
        ];
        write(&path, "UCL", &[("input", "zn.xls".into())], &ucl::HEADER, &entries).unwrap();

        // What the window shows, in its order.
        let mut shown = vec![sheet.title.clone()];
        for (key, value) in &sheet.header {
            shown.extend([key.to_string(), value.clone()]);
        }
        shown.push("Key results".into());
        shown.extend(sheet.key.iter().map(|f| f.label.clone()));
        shown.extend(sheet.key.iter().map(|f| f.value.clone()));
        shown.extend(sheet.key.iter().map(|f| f.detail.clone()).filter(|d| !d.is_empty()));
        if let Some(warning) = &sheet.warning {
            shown.extend(["Warning".to_string(), warning.clone()]);
        }
        if let Some(notice) = &sheet.notice {
            shown.extend(["Note".to_string(), notice.clone()]);
        }
        if let Some(why) = &sheet.why {
            shown.extend(["Why".to_string(), why.clone()]);
        }
        for section in &sheet.sections {
            let mut name = section.name.clone();
            name[..1].make_ascii_uppercase();
            shown.push(name);
            shown.extend(section.columns.iter().map(|c| c.to_string()));
            shown.extend(section.rows.iter().flat_map(|r| r.cells.clone()));
            shown.extend(section.notes.iter().map(|n| format!("Note: {n}")));
        }
        let shown: Vec<String> = shown.into_iter().filter(|s| !s.is_empty()).collect();

        let written = cells(&Table::read_sheet(&path, 1).unwrap());
        assert_eq!(written.len(), shown.len(), "{case}");
        for (a, b) in shown.iter().zip(&written) {
            assert!(same(a, b), "{case}: window {a:?}, workbook {b:?}");
        }

        let summary = cells(&Table::read_sheet(&path, 0).unwrap());
        assert!(summary.contains(&"Zn · Alluvial Fan".to_string()));
        assert!(summary.contains(&"fewer than 3 detects".to_string()));
        let failed = cells(&Table::read_sheet(&path, 2).unwrap());
        assert_eq!(failed, ["Cu · Alluvial Fan", "No result: fewer than 3 detects"]);
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn a_sheet_of_one_distribution_keeps_its_methods_and_the_suggestion_of_all() {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    let rows = |sheet: &openucl_report::sheet::Sheet| -> Vec<String> {
        sheet.sections.iter().flat_map(|s| s.rows.iter().map(|r| r.cells[0].clone())).collect()
    };
    let all = ucl::report(&series(false), &source, ucl::UclOptions::default(), Focus::All).unwrap();
    let suggested = all.sheet.key.last().unwrap().value.clone();
    let gamma = ucl::report(&series(false), &source, ucl::UclOptions::default(), Focus::Gamma).unwrap();
    let names = rows(&gamma.sheet);
    assert!(
        names.contains(&"gamma adjusted".to_string()) && names.contains(&"Gamma A-D (SSI 2002)".to_string())
    );
    assert!(!names.iter().any(|n| n == "Student's t" || n == "CLT" || n.starts_with("Shapiro-Wilk")));
    assert!(gamma.sheet.sections.iter().all(|s| s.name != "recommendation"));
    let key = &gamma.sheet.key;
    assert_eq!(key[1].label, "Gamma fit of the detects");
    assert_eq!(key[2].label, "Gamma 95% UCL");
    assert_eq!(key[2].value, openucl_report::num(gamma_adjusted(&gamma)));
    assert_eq!(key[3].value, suggested, "the suggestion of All...");
    assert_eq!(gamma.cells, all.cells, "the summary row does not depend on the menu entry");

    let nonparametric =
        ucl::report(&series(false), &source, ucl::UclOptions::default(), Focus::Nonparametric).unwrap();
    assert!(nonparametric.sheet.sections.iter().all(|s| !s.name.starts_with("goodness of fit")));
    assert!(rows(&nonparametric.sheet).contains(&"BCA bootstrap".to_string()));

    // With nondetects the Kaplan-Meier normal and nonparametric UCLs are on every sheet, as in ProUCL.
    let lognormal =
        ucl::report(&series(true), &source, ucl::UclOptions::default(), Focus::Lognormal).unwrap();
    let names = rows(&lognormal.sheet);
    assert!(names.contains(&"KM (t)".to_string()) && names.contains(&"KM H-UCL".to_string()));
    assert!(!names.iter().any(|n| n.starts_with("GROS") || n.starts_with("KM gamma")));

    let btv = btv::report(&series(false), &source, BtvOptions::default(), Focus::Normal).unwrap();
    let names = rows(&btv.sheet);
    assert!(names.contains(&"UTL95-95 normal".to_string()));
    assert!(
        !names.iter().any(|n| n.contains("nonparametric") || n.contains("gamma") || n.contains("lognormal"))
    );
}

fn gamma_adjusted(report: &Report) -> f64 {
    let row = report.sheet.sections.iter().flat_map(|s| &s.rows).find(|r| r.cells[0] == "gamma adjusted");
    row.unwrap().cells[1].parse().unwrap()
}

/// Decision #131: a sheet gives OpenUCL's results only. On these data ProUCL suggests another UCL.
#[test]
fn a_ucl_sheet_gives_one_suggestion_and_one_shapiro_wilk() {
    let source = Source::of_bytes("random.xls".into(), b"data");
    let report = ucl::report(&random_136(), &source, ucl::UclOptions::default(), Focus::All).unwrap();
    let text = report.sheet.render_text();
    assert_eq!(text.matches("uggest").count(), 1, "{text}");
    assert_eq!(text.matches(" Shapiro-Wilk").count(), 2, "{text}"); // the values and their logarithms
    // The guide of the EPA may be named, for its flowcharts and its advice.
    assert!(!text.replace("the EPA ProUCL guide", "").contains("ProUCL"), "{text}");
}

/// The text of the UCL sheet; `<` marks a nondetect.
fn ucl_text(values: &str) -> String {
    let observation = |v: &str| match v.strip_prefix('<') {
        Some(limit) => Observation::nondetect(limit.parse().unwrap()),
        None => Observation::detect(v.parse().unwrap()),
    };
    let s = Series { observations: values.split(' ').map(observation).collect(), ..series(false) };
    let source = Source::of_bytes("values.csv".into(), b"data");
    ucl::report(&s, &source, ucl::UclOptions::default(), Focus::All).unwrap().sheet.render_text()
}

#[test]
fn no_suggestion_leaves_no_empty_brackets() {
    let text = ucl_text("1 1 1 1 1 1 1 1 90");
    assert!(text.contains("Suggested 95% UCL: none\n"), "{text}");
}

#[test]
fn a_ucl_sheet_says_why_a_nondetect_method_is_missing() {
    let text = ucl_text("0 1 2 3 <1 5 4 6 <2 7 8 3");
    for why in [
        "KM H-UCL not applicable: a value or a detection limit is zero or less.",
        "LROS not available: Lognormal ROS requires strictly positive detected observations.",
        "GROS not available: Gamma fit requires strictly positive observations.",
    ] {
        assert!(text.contains(why), "{text}");
    }
    assert!(!ucl_text("1 2 3 <1 5 4 6 <2 7 8 3").contains("not available"));
}

#[test]
fn a_test_that_cannot_be_done_is_not_a_failed_test() {
    let text = ucl_text("0 1 2 3 <1 5 4 6 <2 7 8 3");
    assert!(text.contains("normal fits (0.01), gamma not applicable, lognormal not applicable"), "{text}");
    assert!(text.contains("gamma at 0.05 not applicable, lognormal at 0.10 not applicable"), "{text}");
}

#[test]
fn identical_detects_are_not_called_not_normal() {
    let text = ucl_text("2 2 2 2 2 2 2 2 <1 <1 <1");
    assert!(text.contains("Suggested 95% UCL: 1.98746 (KM (t))"), "{text}");
    assert!(text.contains("normal not applicable, gamma not applicable, lognormal not applicable"), "{text}");
    assert!(
        text.contains("detected values all identical, no distribution can be tested: KM (t) UCL"),
        "{text}"
    );
    assert!(
        text.contains("LROS not available: Lognormal ROS requires detected values that differ."),
        "{text}"
    );
    assert!(!text.contains("not normal") && !text.contains("LROS (t)"), "{text}");
}

#[test]
fn limits_above_every_detect_are_noted_beside_the_kaplan_meier_limits() {
    let note = "2 of the 3 nondetects have a detection limit above every detected value";
    assert!(ucl_text("1 2 3 4 5 6 7 8 9 3 <2 <50 <50").contains(note));
    assert!(!ucl_text("1 2 3 4 5 6 7 8 9 3 <2 <9").contains("above every detected value"));
}

#[test]
fn a_ucl_sheet_says_how_many_nondetects_gros_raised() {
    let text = ucl_text("1 2 5 <1 <1 <1 <1 <1 <1 <1 <1 <1");
    let note =
        "GROS: 9 of the 9 nondetects raised to the minimum, 1% of their detection limit: prefer KM or LROS";
    assert!(text.contains(note), "{text}");
    assert!(!ucl_text("0.5 0.7 1.5 1.7 2.8 3.2 <1 <1").contains("raised"));
}
