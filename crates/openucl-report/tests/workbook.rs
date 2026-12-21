//! The Excel workbook shows what the window shows: same words, same numbers, same order.

use openucl_core::Observation;
use openucl_data::{Cell, Series, Table};
use openucl_report::workbook::{Entry, write};
use openucl_report::{Source, ucl};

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

#[test]
fn the_workbook_holds_every_word_and_number_of_the_sheet_in_order() {
    let source = Source::of_bytes("zn.xls".into(), b"data");
    for nondetects in [false, true] {
        let report = ucl::report(&series(nondetects), &source, ucl::UclOptions::default()).unwrap();
        let sheet = &report.sheet;
        assert_eq!(sheet.key.len(), 3, "key results");
        assert!(sheet.key[2].suggested && sheet.why.is_some());

        let dir = std::env::temp_dir().join(format!("openucl-workbook-{}-{nondetects}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ucl.xlsx");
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
        shown.extend(["Why".to_string(), sheet.why.clone().unwrap()]);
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
        assert_eq!(written.len(), shown.len(), "nondetects {nondetects}");
        for (a, b) in shown.iter().zip(&written) {
            assert!(same(a, b), "window {a:?}, workbook {b:?}");
        }

        let summary = cells(&Table::read_sheet(&path, 0).unwrap());
        assert!(summary.contains(&"Zn · Alluvial Fan".to_string()));
        assert!(summary.contains(&"fewer than 3 detects".to_string()));
        let failed = cells(&Table::read_sheet(&path, 2).unwrap());
        assert_eq!(failed, ["Cu · Alluvial Fan", "No result: fewer than 3 detects"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
