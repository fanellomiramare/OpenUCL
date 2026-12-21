use std::path::{Path, PathBuf};

use openucl_core::Observation;
use openucl_data::packed::{self, PackedOptions};
use openucl_data::{Cell, Selection, Series, Table, TableOptions};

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
    let s = packed("p.csv", "point,parameter,values\nW1,Pb,\"1,2;<0,8;NA\"\nW2,Zn,3|4|<5\nW3,,1\nW4,Cu,7\n");
    let first = s[0].as_ref().unwrap();
    assert_eq!((&first.observations[..], first.missing), (&[d(1.2), nd(0.8)][..], 1));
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
    assert_eq!(second.columns, ["Time", "Value"]);
    assert_eq!(second.rows[7], [Cell::Number(8.0), Cell::Number(20.0)]);
    assert!(Table::read_sheet(&path, 2).is_err());
    assert!(Table::sheet_names(Path::new("x.csv")).unwrap().is_empty());
}
