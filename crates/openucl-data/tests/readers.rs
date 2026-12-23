use std::path::{Path, PathBuf};

use openucl_core::Observation;
use openucl_data::packed::{self, PackedOptions};
use openucl_data::{Cell, Clock, Model, Reading, Selection, Series, Table, TableOptions};

fn file(name: &str, content: &[u8]) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, content).unwrap();
    path
}

fn table(name: &str, content: &str) -> Table {
    Table::read(&file(name, content.as_bytes()), &TableOptions::default()).unwrap()
}

fn packed(name: &str, content: &str) -> Vec<Result<Series, openucl_data::DataError>> {
    packed::read(&file(name, content.as_bytes()), PackedOptions::default()).unwrap().collect()
}

fn d(v: f64) -> Observation {
    Observation::detect(v)
}

fn nd(v: f64) -> Observation {
    Observation::nondetect(v)
}

#[test]
fn csv_detects_separator_decimal_comma_and_quotes() {
    let t = table("a.csv", "\u{feff}Well;\"Lead; total\"\r\nA;1,5\r\n\r\nB;1e999\r\nC\r\n");
    assert_eq!(t.columns, ["Well", "Lead; total"]);
    assert_eq!(t.rows[0], [Cell::Text("A".into()), Cell::Number(1.5)]);
    assert_eq!(t.number(1, 1), None); // overflow is not a number
    assert_eq!(t.rows[2], [Cell::Text("C".into()), Cell::Empty]);
}

#[test]
fn csv_in_utf16_is_read() {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("X\tY\n1\t2\n".encode_utf16().flat_map(u16::to_le_bytes));
    let t = Table::read(&file("utf16.csv", &bytes), &TableOptions::default()).unwrap();
    assert_eq!((t.columns.len(), t.number(0, 1)), (2, Some(2.0)));
}

#[test]
fn csv_row_wider_than_the_header_is_an_error() {
    let error = Table::read(&file("wide.csv", b"a,b\n1,2,3\n"), &TableOptions::default()).unwrap_err();
    assert!(error.0.contains("line 2: 3 fields"), "{error}");
}

#[test]
fn series_are_split_by_group_with_flags_and_limits() {
    let t = table("g.csv", "Zone,X,Y,Flag,DL\nb,1,10,,\na,2,,nd,5\nb,3,30,ND,\n");
    let s = t
        .series(&Selection {
            value_columns: vec!["x".into(), "Y".into()],
            group_column: Some("zone".into()),
            nd_flag_columns: vec!["Flag".into()],
            detection_limit_column: Some("DL".into()),
            ..Default::default()
        })
        .unwrap();
    let ids: Vec<(&str, &str)> = s.iter().map(|s| (s.point.as_str(), s.parameter.as_str())).collect();
    assert_eq!(ids, [("b", "x"), ("b", "Y"), ("a", "x"), ("a", "Y")]);
    assert_eq!(s[0].observations, [d(1.0), nd(3.0)]);
    assert_eq!(s[2].observations, [nd(5.0)]);
    assert_eq!((s[3].observations.len(), s[3].missing), (0, 1));
}

#[test]
fn a_flag_column_without_a_known_meaning_is_refused() {
    let select = |flag: &str| Selection {
        value_columns: vec!["X".into()],
        nd_flag_columns: vec![flag.into()],
        ..Default::default()
    };
    let t = table("f.csv", "X,D_X,Cens\n1,0,0\n2,1,1\n");
    assert_eq!(t.series(&select("D_X")).unwrap()[0].observations, [nd(1.0), d(2.0)]);
    assert!(t.series(&select("Cens")).unwrap_err().0.contains("--nd-flag-value"));
    let stated = Selection { nd_flag_value: Some("1".into()), ..select("Cens") };
    assert_eq!(t.series(&stated).unwrap()[0].observations, [d(1.0), nd(2.0)]);
}

#[test]
fn packed_rows_keep_nondetects_missing_values_and_decimal_commas() {
    let s =
        packed("p.csv", "point,parameter,values\nW1,Pb,\"1,2;<0,8;NA;1E31\"\nW2,Zn,3|4|<5\nW3,,1\nW4,Cu,7\n");
    let first = s[0].as_ref().unwrap();
    assert_eq!((&first.observations[..], first.missing, first.left_out), (&[d(1.2), nd(0.8)][..], 2, 2));
    assert_eq!(s[1].as_ref().unwrap().observations, [d(3.0), d(4.0), nd(5.0)]);
    assert!(s[2].as_ref().unwrap_err().0.contains("line 4: empty parameter"));
    assert_eq!(s[3].as_ref().unwrap().detects(), [7.0]);
}

/// Written by openpyxl, which marks every number with t="n": ProUCL 5.2 reads these as 0.
#[test]
fn excel_sheets_by_index_and_explicitly_typed_numbers() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/two-sheets-typed-numbers.xlsx");
    assert_eq!(Table::sheet_names(&path).unwrap(), ["Alluminio", "Trend"]);
    let first = Table::read(&path, &TableOptions::default()).unwrap();
    assert_eq!((first.columns.as_slice(), first.rows.len()), (["Aluminum".to_string()].as_slice(), 24));
    assert_eq!(first.rows[0][0], Cell::Number(6280.0));
    let second = Table::read_sheet(&path, 1).unwrap();
    for sheet in ["trend", "2"] {
        let options = TableOptions { sheet: Some(sheet.into()), ..Default::default() };
        assert_eq!(Table::read(&path, &options).unwrap().columns, second.columns);
    }
    let absent = TableOptions { sheet: Some("Zinc".into()), ..Default::default() };
    assert!(Table::read(&path, &absent).unwrap_err().0.contains("Available: Alluminio, Trend"));
    assert_eq!(second.columns, ["Time", "Value"]);
    assert_eq!(second.rows[7], [Cell::Number(8.0), Cell::Number(20.0)]);
    assert!(Table::read_sheet(&path, 2).is_err());
    assert!(Table::sheet_names(Path::new("x.csv")).unwrap().is_empty());
}

/// ProUCL 5.2 User Guide 1.2.4, but for "<0.5", which ProUCL leaves out.
#[test]
fn a_long_table_keeps_inline_nondetects_and_names_what_it_leaves_out() {
    let t = table(
        "messy.csv",
        "Zn,D_Zn,Day\n12.5,1,1\n<0.5,,2\nND,,3\n3.2 J,1,4\n8,1,5\n1E31,1,6\n0.8,,7\n1,0,8\n6,1,\n<2,1,10\n,1,11\n",
    );
    assert_eq!((t.reading(1, 0), t.reading(5, 0)), (Reading::Below(0.5), Reading::MissingCode));
    assert_eq!(t.status_column("Zn"), Some("D_Zn"));
    let selection = Selection {
        value_columns: vec!["Zn".into()],
        nd_flag_columns: vec!["D_Zn".into()],
        ..Default::default()
    };
    let (s, notes) = t.series_and_notes(&selection).unwrap();
    assert_eq!(s[0].observations, [d(12.5), nd(0.5), d(8.0), nd(0.8), nd(1.0), d(6.0), nd(2.0)]);
    assert_eq!((s[0].missing, s[0].left_out), (4, 3));
    assert_eq!(
        notes,
        [
            "Zn: 2 cells are not numbers and are left out: \"ND\" (row 3), \"3.2 J\" (row 4)",
            "1 value of Zn is 1E31 or more and counts as missing, as in ProUCL (row 6)",
            "1 blank in D_Zn beside a value of Zn marks a nondetect, as in ProUCL (row 7)",
            "1 value of Zn is written with < but D_Zn says detected: it counts as a nondetect (row 10)",
        ]
    );
    let (s, notes) = t.series_and_notes(&Selection { time_column: Some("Day".into()), ..selection }).unwrap();
    assert_eq!((s[0].observations.len(), s[0].times.len(), s[0].left_out), (6, 6, 4));
    assert_eq!(notes[4], "1 value of Zn has no number or date in Day and is left out (row 9)");
}

#[test]
fn unusable_flags_short_rows_and_repeated_names_are_reported() {
    let t = table("odd.csv", "Zn,D_Zn,D_Cu,Pb,D_Pb,zn\n1,2,0,5,,7\n2,1\n");
    let note = "1 row has fewer cells than the header: the last ones are read as blank (row 2)";
    assert_eq!(t.short_rows_note().as_deref(), Some(note));
    assert_eq!(t.columns[5], "zn (2)");
    let flags = t.unused_flags();
    assert_eq!(flags.len(), 3, "{flags:?}");
    assert!(flags[0].starts_with("D_Zn is not used: it holds values other than 0 and 1, such as \"2\"."));
    assert_eq!(flags[1], "D_Cu marks no nondetects: there is no column Cu.");
    assert!(flags[2].starts_with("D_Pb is not used: it is empty."));
}

/// Zn of Basin Trough in ProUCL's Zn-Cu-two-zones-NDs.xls; ProUCL 5.2 imputed the four
/// nondetects (lognormal ROS) as 3.48713, 4.98477, 1.87133 and 6.36391.
const BASIN: &str = "20;10;60;20;12;8;<10;14;<10;17;<3;11;5;12;4;3;6;3;15;13;4;20;20;70;60;40;30;40;17;10;20;20;5;10;50;30;25;<10;10;40;20;10;20;20;30;20;30;50;90;20";

#[test]
fn imputed_nondetects_are_the_ones_of_proucl_each_in_its_own_row() {
    // Another group first, with a blank cell: ProUCL gives it no column and shifts the rest.
    let mut csv = String::from("Zn,Zone\n10,A\n,A\n<5,A\n20,A\n7,C\n<3,E\n");
    BASIN.split(';').for_each(|v| csv += &format!("{v},B\n"));
    let mut t = table("ros.csv", &csv);
    let imputed = t.impute("Zn", Some("Zone"), Model::Lognormal).unwrap();
    let value = |row: usize| match imputed.cells[row] {
        Cell::Number(v) => Some((v * 1e5).round() / 1e5),
        _ => None,
    };
    for (row, expected) in [(7, 3.48713), (9, 4.98477), (11, 1.87133), (38, 6.36391)] {
        assert_eq!(value(5 + row), Some(expected), "row {row} of the group");
    }
    for (row, token) in BASIN.split(';').enumerate().filter(|(_, v)| !v.starts_with('<')) {
        assert_eq!(value(6 + row), Some(token.parse().unwrap()));
    }
    assert_eq!([0, 1, 3, 4, 5].map(value), [Some(10.0), None, Some(20.0), Some(7.0), None]);
    assert!(value(2).is_some_and(|v| v > 0.0 && v < 10.0));
    assert_eq!(imputed.count, 5);
    assert_eq!(imputed.notes.len(), 1, "{:?}", imputed.notes);
    assert!(imputed.notes[0].starts_with("Zn · E: not imputed, left blank."), "{:?}", imputed.notes);

    let gamma = t.impute("Zn", Some("Zone"), Model::Gamma).unwrap();
    assert!(
        gamma
            .notes
            .iter()
            .any(|n| n == "Zn · B: 2 of the 4 imputed values are raised to the minimum of 0.01.")
    );
    assert_eq!(t.add_column("LnROS_Zn", imputed.cells.clone()), "LnROS_Zn");
    assert_eq!(t.add_column("LnROS_Zn", imputed.cells), "LnROS_Zn (2)");
    assert_eq!(t.number(12, 2), t.number(12, 3));
}

#[test]
fn normal_ros_is_lognormal_ros_on_the_logarithms_and_warns() {
    let t = table(
        "nros.csv",
        "X,LnX\n1,0\n7.38905609893065,2\n20.085536923187668,3\n<2.718281828459045,<1\n<0.5,<-0.6931471805599453\n",
    );
    let normal = t.impute("LnX", None, Model::Normal).unwrap();
    let lognormal = t.impute("X", None, Model::Lognormal).unwrap();
    for (n, l) in normal.cells.iter().zip(&lognormal.cells) {
        let (Cell::Number(n), Cell::Number(l)) = (n, l) else { panic!("{n:?} {l:?}") };
        assert!((n.exp() - l).abs() < 1e-9 * l, "{n} {l}");
    }
    assert_eq!(normal.notes, ["LnX: 2 of the 2 imputed values are zero or negative."]);
    let mostly = table("most.csv", "X\n<1\n<2\n<3\n4\n5\n").impute("X", None, Model::Lognormal).unwrap();
    assert!(mostly.notes[0].starts_with("X: 60% of the values are nondetects."), "{:?}", mostly.notes);
}

#[test]
fn a_table_can_be_edited_and_stays_rectangular() {
    let mut t = table("edit.csv", "Zn,D_Zn,Zone\n1,1,a\n2,0\n3,1,b\n");
    let flags = |t: &Table| t.status_column("Zinc").map(String::from);
    // The status column follows the variable; one name belongs to one column.
    assert_eq!(t.rename(0, " Zinc "), Ok(Some("D_Zinc".into())));
    assert_eq!(flags(&t).as_deref(), Some("D_Zinc"));
    assert!(t.rename(0, "zone").unwrap_err().0.contains("already named"));
    assert!(t.rename(0, " ").is_err());
    assert_eq!(t.rename(0, "ZINC"), Ok(Some("D_ZINC".into())));

    // The incomplete row 2 moves with its row, and is complete once written.
    t.insert_row(0);
    assert_eq!(t.short_rows, [3]);
    t.remove_rows(0..1);
    assert_eq!(t.short_rows, [2]);
    t.set(1, 2, "b", false);
    assert!(t.short_rows.is_empty());

    // Beyond the end the table grows; decimal commas and "<" are read as from a file.
    t.set(4, 4, "0,5", false);
    assert_eq!((t.rows.len(), &t.columns[3..]), (5, &["V4".to_string(), "V5".to_string()][..]));
    assert_eq!((t.number(4, 4), t.is_blank(3)), (Some(0.5), true));
    let block = [vec!["<0,2".to_string(), "x".into()], vec!["7".into()]];
    t.paste(4, 4, &block, Some(&["zone".into(), "Cu".into()]), false);
    assert_eq!(t.reading(4, 4), Reading::Below(0.2));
    assert_eq!(&t.columns[4..], ["zone (2)", "Cu"]);
    t.insert_column(1);
    t.remove_columns(2..4);
    assert_eq!(t.columns, ["ZINC", "V2", "V4", "zone (2)", "Cu"]);
    assert!(t.rows.iter().all(|r| r.len() == t.columns.len()));

    // A blank row is not a missing value.
    let zinc = Selection { value_columns: vec!["ZINC".into()], ..Default::default() };
    assert_eq!((t.series(&zinc).unwrap()[0].observations.len(), t.series(&zinc).unwrap()[0].missing), (3, 2));
    t.remove_columns(0..5);
    assert_eq!((t.columns.len(), t.rows.len()), (0, 0));
}

#[test]
fn a_packed_file_is_recognised_and_read_as_the_command_line_reads_it() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-packed.csv");
    let t = packed::read_table(&demo).unwrap();
    assert!(t.is_packed() && t.may_be_packed());
    let rows: Vec<Series> = t.packed_rows().into_iter().map(|(_, s)| s.unwrap()).collect();
    let read = packed::read(&demo, PackedOptions::default()).unwrap();
    assert_eq!(rows, read.collect::<Result<Vec<_>, _>>().unwrap());

    // Names stay as written; a bad row does not stop the others; blank rows do not count.
    let text = "point;parameter;values\n1.10;007;\"1,5;<2;1E31;4\"\n;;\n1.1;007;\"1;6.2 J;3\"\n1.1;TCE;8\n";
    let t = packed::read_table(&file("names.csv", text.as_bytes())).unwrap();
    let rows = t.packed_rows();
    assert_eq!(rows.iter().map(|(row, _)| *row).collect::<Vec<_>>(), [0, 2, 3]);
    let first = rows[0].1.as_ref().unwrap();
    assert_eq!((first.point.as_str(), first.parameter.as_str()), ("1.10", "007"));
    assert_eq!((&first.observations[..], first.left_out), (&[d(1.5), nd(2.0), d(4.0)][..], 1));
    assert_eq!(rows[1].1.as_ref().unwrap_err(), "'6.2 J' is not a valid number");
    assert_eq!(rows[2].1.as_ref().unwrap().observations, [d(8.0)]);
    assert_eq!(packed::nondetect_ranges("1,5;<2;1E31;<4"), [4..6, 12..14]);

    // Without a header the first series is not lost.
    let t = packed::read_table(&file("bare.csv", b"A;Zn;\"1;2;3\"\nB;Zn;\"4;5\"\n")).unwrap();
    assert_eq!(t.packed_rows().len(), 2);

    // Ordinary data are not packed, whatever the names of their columns.
    let t = packed::read_table(&file("long.csv", b"Well;Zone;Zn\nA;B, C;1,5\nA;B;<2\n")).unwrap();
    assert!(!t.is_packed() && !t.may_be_packed());
}

#[test]
fn times_are_events_that_leave_room_for_the_missing_values_numbers_or_dates() {
    let content = "Well,Date,Day,Zn\nA,2024-01-31,1.5,5\nB,2024-02-29,2,6\nA,2024-03-31,3,NS\nA,31/04/2024,x,7\nA,,5,8\n";
    let t = table("times.csv", content);
    let read = |group: Option<&str>, time: Option<&str>| {
        let selection = Selection {
            value_columns: vec!["Zn".into()],
            group_column: group.map(String::from),
            time_column: time.map(String::from),
            ..Default::default()
        };
        t.series(&selection).unwrap().into_iter().map(|s| (s.clock, s.times)).collect::<Vec<_>>()
    };
    assert_eq!(read(None, None), [(Clock::Events, vec![1.0, 2.0, 4.0, 5.0])]);
    assert_eq!(read(Some("Well"), None), [(Clock::Events, vec![1.0, 3.0, 4.0]), (Clock::Events, vec![1.0])]);
    assert_eq!(read(None, Some("Day")), [(Clock::Numbers, vec![1.5, 2.0, 5.0])]);
    assert_eq!(read(None, Some("Date")), [(Clock::Dates, vec![45322.0, 45351.0])]);
    assert!(t.holds_dates(1) && !t.holds_dates(2));
    let packed = packed("times-packed.csv", "point;parameter;values\nMW-1;TCE;5|NA|7\n");
    assert_eq!(packed[0].as_ref().unwrap().times, [1.0, 3.0]);
}

/// Audit S5, 1: "1,234" is 1234 in the United States and 1.234 in Italy.
#[test]
fn an_ambiguous_comma_is_read_as_the_rest_of_the_column_says_or_left_out() {
    let read = |content: &str| -> Vec<Option<f64>> {
        let t = table("commas.csv", content);
        (0..t.rows.len()).map(|row| t.number(row, 0)).collect()
    };
    let some = |values: [f64; 2]| values.map(Some).to_vec();
    assert_eq!(read("Zn,x\n\"1,234\",\n\"2,5\",\n"), some([1.234, 2.5]));
    assert_eq!(read("Zn,x\n\"1,234\",\n\"0,125\",\n"), some([1.234, 0.125]));
    assert_eq!(read("Zn,x\n\"1,234\",\n\"1,234,567\",\n"), some([1234.0, 1234567.0]));
    assert_eq!(read("Zn,x\n\"1,234\",\n\"-1,234.5\",\n"), some([1234.0, -1234.5]));
    assert_eq!(read("Zn,x\n\"1,234\",\n0.5,\n"), some([1234.0, 0.5]));
    assert_eq!(read("Zn;x\n1,234;\n900;\n"), some([1.234, 900.0]));
    // Nothing tells, or the numbers disagree.
    assert_eq!(read("Zn,x\n\"1,234\",\n900,\n"), [None, Some(900.0)]);
    assert_eq!(read("Zn;x\n1,234;\n0.5;\n"), [None, Some(0.5)]);
    assert_eq!(read("Zn,x\n\"1,234\",\n\"2,5\",\n\"1,234,567\",\n"), [None, Some(2.5), Some(1234567.0)]);
    assert_eq!(read("Zn\n\"1,234\"\n900\n"), [None, Some(900.0)]);
    // One column does not speak for another.
    let t = table("two.csv", "Zn,Cu\n\"1,234\",\"2,5\"\n\"<1,234\",\"<1,234\"\n");
    assert_eq!((t.reading(0, 0), t.reading(1, 0)), (Reading::Ambiguous, Reading::Ambiguous));
    assert_eq!(t.reading(1, 1), Reading::Below(1.234));
    // The column is still seen, and the warning names the cells.
    assert_eq!(t.numeric_columns(&[]), ["Zn", "Cu"]);
    let selection = Selection { value_columns: vec!["Zn".into()], ..Default::default() };
    let (series, notes) = t.series_and_notes(&selection).unwrap();
    assert_eq!((series[0].observations.len(), series[0].left_out), (0, 2));
    assert_eq!(
        notes,
        ["Zn: 2 cells are left out, because their comma may mark decimals or thousands (write them \
          without): \"1,234\" (row 1), \"<1,234\" (row 2)"]
    );

    // Packed: the list tells, or the ';' between its values.
    let s = packed("lists.csv", "p,a,v\nW,Zn,\"1,234;900\"\nW,Cu,\"1,234|0.5\"\nW,Pb,\"1,234|900\"\n");
    let list = |i: usize| (s[i].as_ref().unwrap().detects(), s[i].as_ref().unwrap().left_out);
    assert_eq!(list(0), (vec![1.234, 900.0], 0));
    assert_eq!(list(1), (vec![1234.0, 0.5], 0));
    assert_eq!(list(2), (vec![900.0], 1));

    // Pasted or typed: as this computer writes numbers.
    let mut t = table("paste.csv", "Zn\n1\n");
    t.paste(0, 0, &[vec!["1,234".into()], vec!["900".into()]], None, true);
    t.set(2, 0, "1,234", false);
    assert_eq!((t.number(0, 0), t.reading(2, 0)), (Some(1.234), Reading::Ambiguous));
}

/// Audit S5, 2: the wells 1.10 and 1.1 were one group.
#[test]
fn groups_keep_the_text_of_the_file() {
    let t = table("wells.csv", "Zn,Well\n5,1.10\n10,1.10\n80,1.1\n7.00,001\n8,1\n9,1e5\n");
    let selection = Selection {
        value_columns: vec!["Zn".into()],
        group_column: Some("Well".into()),
        ..Default::default()
    };
    let series = t.series(&selection).unwrap();
    let points: Vec<&str> = series.iter().map(|s| s.point.as_str()).collect();
    assert_eq!(points, ["1.10", "1.1", "001", "1", "1e5"]);
    assert_eq!(series[0].detects(), [5.0, 10.0]);
    // A value or a flag is only a number, however it is written.
    assert_eq!(series[2].detects(), [7.0]);
    let t = table("flags.csv", "Zn,D_Zn\n5,0.0\n10,1.0\n");
    assert_eq!(t.status_column("Zn"), Some("D_Zn"));
}

/// Audit S5, 4: Excel saves a plain CSV in Windows-1252.
#[test]
fn a_file_that_is_not_utf8_is_read_as_windows_1252() {
    let t = Table::read(&file("1252.csv", b"Citt\xE0,Zn\nPerch\xE8,5\n"), &TableOptions::default()).unwrap();
    assert_eq!((t.columns[0].as_str(), &*t.text(0, 0)), ("Città", "Perchè"));
    let bytes = b"p;a;v\nCitt\xE0;Zn;1|2\n";
    let s = packed::read(&file("1252p.csv", bytes), PackedOptions::default()).unwrap().next().unwrap();
    assert_eq!(s.unwrap().point, "Città");
}

/// Audit S5, 7.
#[test]
fn a_line_end_between_quotes_does_not_break_the_row() {
    let t = table("lines.csv", "Name,Zn\r\n\"line1\r\nline2\",5\r\nb,6\r\n");
    assert_eq!((t.number(0, 1), t.number(1, 1)), (Some(5.0), Some(6.0)));
    assert_eq!(t.group_of(0, 0), "line1 line2");
    assert!(t.short_rows.is_empty());
    let error = Table::read(&file("wide2.csv", b"a,b\n\"x\ny\",1\n1,2,3\n"), &TableOptions::default());
    assert!(error.unwrap_err().0.contains("line 4: 3 fields"));
    // Quotes that are inches, or that never close, are characters.
    let t = table("inches.csv", "Pipe,Zn\n3\" pipe,5\n\"4 pipe,6\n5,7\n");
    assert_eq!((t.rows.len(), &*t.text(0, 0), t.number(0, 1)), (3, "3\" pipe", Some(5.0)));
    assert_eq!(
        openucl_data::records("a,\"b\nc,d", ','),
        [(1, vec!["a".to_string(), "\"b".into()]), (2, vec!["c".to_string(), "d".into()])]
    );
}

/// Audit S5, 6: Zn and Well in B2:C5, and a cell forgotten in XFD1048576.
#[test]
fn a_cell_forgotten_at_the_end_of_a_worksheet_takes_no_memory() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/far-cell.xlsx");
    let t = Table::read(&path, &TableOptions::default()).unwrap();
    assert_eq!(
        (t.rows.len(), t.columns.len(), &t.columns[..2]),
        (4, 16383, &["Zn".into(), "Well".into()][..])
    );
    // The text cells of Excel follow the same rules.
    assert_eq!((t.number(0, 0), t.number(1, 0)), (Some(1234.0), Some(1250.5)));
    assert_eq!((t.group_of(0, 1), t.group_of(1, 1)), ("1.10".into(), "1.1".into()));
    let broken = file("broken.xls", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 not a workbook");
    assert!(Table::read(&broken, &TableOptions::default()).is_err());
}
