//! The Excel workbook shows what the window shows: same words, same numbers, same order.

use openucl_core::Observation;
use openucl_core::btv::BtvOptions;
use openucl_data::{Cell, Series, Table};
use openucl_report::workbook::{Entry, write};
use openucl_report::{Focus, Report, Source, btv, ucl};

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
    Series { point: "Alluvial Fan".into(), parameter: "Zn".into(), observations, missing: 0 }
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
                Cell::Number(v) => out.push(v.to_string()),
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
    let mut out = Vec::new();
    for nondetects in [false, true] {
        for focus in Focus::MENU {
            let s = series(nondetects);
            let name = format!("{} nondetects {nondetects}", focus.label());
            let ucl = ucl::report(&s, &source, ucl::UclOptions::default(), focus).unwrap();
            out.push((format!("UCL {name}"), ucl));
            let btv = btv::report(&s, &source, BtvOptions::default(), focus).unwrap();
            out.push((format!("BTV {name}"), btv));
        }
    }
    out
}

#[test]
fn the_workbook_holds_every_word_and_number_of_the_sheet_in_order() {
    for (case, report) in reports() {
        let sheet = &report.sheet;
        assert!(sheet.key.len() >= 2, "{case}: key results");

        let dir = std::env::temp_dir().join(format!("openucl-workbook-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}.xlsx", case.replace(' ', "-")));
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
