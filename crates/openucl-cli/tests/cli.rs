//! Runs the `openucl` binary on small files.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use calamine::{Data, Reader};

const PACKED: &str = "point;parameter;values
001;TCE;\"1.2;0.8;<0.5;2.1;3.3\"
MW-02;TCE;\"4;5;6;7\"
mw-02;TCE;\"4;4;4;4\"
";

/// A folder of its own for every test, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("openucl-cli-{test}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Exit code, standard output, standard error.
fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_openucl")).args(args).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
}

#[test]
fn every_command_writes_its_summary() {
    let folder = Folder::new("batch");
    let input = folder.file("wells.csv", PACKED);
    let out = folder.0.join("out").display().to_string();
    for command in ["summary", "gof", "ndstats", "ucl", "btv", "outlier", "test1", "trend"] {
        let mut args = vec![command, &input, "-o", &out];
        if command == "test1" {
            args.extend(["--cs", "4"]);
        }
        let (code, _, errors) = run(&args);
        assert_eq!(code, 0, "{command}: {errors}");
        let summary = folder.read(&format!("out/wells_{command}_summary.csv"));
        assert!(summary.starts_with(&format!("\u{feff}# command: {command}\n# arguments: ")));
        // Four lines on the run, the header, and a row for every series, also the skipped ones.
        assert_eq!(summary.lines().count(), 8, "{command}");
    }
    // The third series is constant: no UCL, but the others are done.
    assert!(folder.read("out/wells_ucl_summary.csv").contains("mw-02,TCE,4,0,0,,"));
    assert_eq!(fs::read_dir(folder.0.join("out/ucl")).unwrap().count(), 2);
    // Names that differ only in case need two files.
    assert!(folder.read("out/trend/mw-02__TCE(2).txt").contains("mw-02 / TCE"));

    let mut workbook = calamine::open_workbook_auto(folder.0.join("out/wells_ucl_summary.xlsx")).unwrap();
    let sheet = workbook.worksheet_range("summary").unwrap();
    assert_eq!(sheet[(1, 0)], Data::String("001".into()));
    assert_eq!(sheet[(1, 2)], Data::Float(5.0));
}

#[test]
fn bundle_holds_every_sheet_of_the_last_run() {
    let folder = Folder::new("bundle");
    let input = folder.file("wells.csv", PACKED);
    let out = folder.0.join("out").display().to_string();
    for _ in 0..2 {
        assert_eq!(run(&["trend", &input, "--out", &out, "--bundle"]).0, 0);
    }
    let text = folder.read("out/trend/wells_trend_bundle.txt");
    assert_eq!(text.matches("TREND ANALYSIS").count(), 3);
    assert_eq!(fs::read_dir(folder.0.join("out/trend")).unwrap().count(), 1);
}

#[test]
fn the_workbook_of_the_window_is_written_on_request() {
    let folder = Folder::new("workbook");
    let input = folder.file("wells.csv", PACKED);
    let out = folder.0.join("out").display().to_string();
    let path = folder.0.join("out/wells_ucl_results.xlsx");
    assert_eq!(run(&["ucl", &input, "-o", &out]).0, 0);
    assert!(!path.exists(), "only when asked");
    let (code, output, errors) = run(&["ucl", &input, "-o", &out, "--workbook"]);
    assert_eq!(code, 0, "{errors}");
    assert!(output.contains("wells_ucl_results.xlsx") || errors.contains("wells_ucl_results.xlsx"));
    let workbook = calamine::open_workbook_auto(path).unwrap();
    // The summary, and a sheet for every series, also the one without a result.
    assert_eq!(workbook.sheet_names().len(), 4, "{:?}", workbook.sheet_names());
}

#[test]
fn two_samples_from_files_groups_or_columns_agree() {
    let folder = Folder::new("two");
    let a = folder.file("a.csv", "point;parameter;values\nA;Zn;\"1.5;2.2;2.9\"\n");
    let b = folder.file("b.csv", "point;parameter;values\nB;Zn;\"0.8;<1.2;3.1;4.2\"\n");
    let long = folder
        .file("long.csv", "Group;Zn;D_Zn\nA;1.5;1\nA;2.2;1\nA;2.9;1\nB;0.8;1\nB;1.2;0\nB;3.1;1\nB;4.2;1\n");
    let columns = folder.file("columns.csv", "A;D;B\n1.5;1;0.8\n2.2;1;1.2\n2.9;1;3.1\n;1;4.2\n");
    let results = |args: &[&str]| -> Vec<String> {
        let (code, text, errors) = run(args);
        assert_eq!(code, 0, "{errors}");
        let squeeze = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
        text.lines().filter(|l| l.contains("Form 1 (HA")).map(squeeze).collect()
    };
    let files = results(&["test2", &a, &b]);
    assert_eq!(files.len(), 5, "with nondetects Gehan and Tarone-Ware are there too");
    let options = ["--group-col", "Group", "--value-col", "Zn", "--nd-flag-col", "D_Zn"];
    let groups = [&["test2", &long, "--group-a", "a", "--group-b", "B"], &options[..]].concat();
    assert_eq!(results(&groups), files);
    assert_eq!(results(&["test2", &columns, "--value-col", "A", "--value-col", "B"]).len(), 3);

    // Every column with its own flags, whatever the place of the options.
    let flagged = folder.file("flagged.csv", "A;B;D_A;D_B\n1.5;0.8;1;1\n2.2;1.2;1;0\n2.9;3.1;1;1\n;4.2;;1\n");
    let pairs = ["--nd-flag-col", "D_A", "--value-col", "A", "--value-col", "B", "--nd-flag-col", "D_B"];
    assert_eq!(results(&[&["test2", &flagged], &pairs[..]].concat()), files);
    let too_many = [&["summary", &flagged], &pairs[..], &["--nd-flag-col", "D_B"]].concat();
    assert_eq!(run(&too_many).0, 3);
    assert_eq!(run(&["summary", &flagged, "--nd-flag-col", "D_A", "--nd-flag-col", "D_B"]).0, 3);

    let (code, text, _) = run(&[&["anova", &long], &options[..]].concat());
    assert_eq!(code, 0);
    assert!(text.contains("Zn    2 groups, 7 observations"));
}

#[test]
fn a_test_rejects_when_its_p_value_says_so() {
    let folder = Folder::new("reject");
    let input = folder.file("one.csv", "p;x;v\nA;few;\"1;2;3\"\nA;many;\"1;5;6;7;8;9;10;11;12;13;14\"\n");
    let (_, text, _) = run(&["test1", &input, "--cs", "3.5"]);
    let sign: Vec<&str> = text.lines().filter(|l| l.contains("sign (exact")).collect();
    // 0 of 3 above: p = 1. 10 of 11: p = 12/2048 = 0.005859375, halfway between two roundings.
    assert!(sign[0].ends_with(" 1             no"), "{}", sign[0]);
    assert!(sign[1].contains(" 0.0058593") && sign[1].ends_with(" yes"), "{}", sign[1]);
    assert!(text.contains("Form 1 (HA: mean > Cs)"));
    assert!(run(&["test1", &input, "--cs", "3.5", "--lower"]).1.contains("Form 2 (HA: mean < Cs)"));
    let test1 = |options: &[&str]| run(&[&["test1", input.as_str(), "--cs", "3.5"][..], options].concat());
    assert!(test1(&["--difference", "1"]).1.contains("Form 2 with S (HA: mean < Cs + S)"));
    assert!(test1(&["--two-sided", "--p0", "0.5"]).1.contains("Two-sided (HA: P <> P0)"));
    for wrong in [["--two-sided", "--lower"], ["--p0", "1"], ["--difference", "0"]] {
        assert_eq!(test1(&wrong).0, 3, "{wrong:?}");
    }
    assert_eq!(test1(&["--difference", "1", "--p0", "0.5"]).0, 3);
}

#[test]
fn the_technical_guide_example_gives_the_published_ucls() {
    let (code, text, errors) =
        run(&["ucl", concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/x-example-packed.csv")]);
    assert_eq!(code, 0, "{errors}");
    let ucl = |method: &str| {
        let row = text.lines().find_map(|l| l.trim_start_matches([' ', '>']).strip_prefix(method)).unwrap();
        row.split_whitespace().next().unwrap().to_string()
    };
    // TG Example 2-2.
    assert_eq!(ucl("Student's t "), "61.657");
    assert_eq!(ucl("gamma adjusted "), "74.2685");
}

/// Audit S5, 10: without --nd-flag-col the detection limits counted as detected values.
#[test]
fn a_status_column_marks_the_nondetects_of_its_variable_by_itself() {
    let folder = Folder::new("status");
    let input = folder.file("data.csv", "Zn;d_Zn;Cu;D_Cu;Pb;D_Pb\n1;1;4;1;7;1\n2;0;5;0;8;1\n3;1;6;1;9;1\n");
    let summary = |args: &[&str]| {
        let (code, text, errors) = run(&[&["summary", &input], args].concat());
        assert_eq!(code, 0);
        let nondetects = |name: &str| {
            let row = text
                .lines()
                .map(|l| l.split_whitespace().collect::<Vec<_>>())
                .find(|r| r.get(1) == Some(&name));
            row.map(|r| r[3].to_string())
        };
        let warned =
            ["d_Zn", "D_Cu", "D_Pb"].map(|c| errors.contains(&format!("column {c} marks nondetects")));
        (["Zn", "Cu", "Pb", "d_Zn"].map(nondetects), warned)
    };
    let nd = |v: [&str; 4]| v.map(|n| (!n.is_empty()).then(|| n.to_string()));
    // The status columns are not variables.
    assert_eq!(summary(&["--long"]), (nd(["1", "1", "0", ""]), [false; 3]));
    assert_eq!(summary(&["--value-col", "Zn"]), (nd(["1", "", "", ""]), [false; 3]));
    assert_eq!(summary(&["--value-col", "Zn", "--nd-flag-col", "D_ZN"]), (nd(["1", "", "", ""]), [false; 3]));
    let ignored = summary(&["--value-col", "Zn", "--nd-flag-col", "none"]);
    assert_eq!(ignored, (nd(["0", "", "", ""]), [true, false, false]));
    // The flags of one variable say nothing about another.
    let (_, warned) = summary(&["--value-col", "Cu", "--nd-flag-col", "d_Zn"]);
    assert_eq!(warned, [false, true, false]);
}

/// Audit S5, 13 and 14.
#[test]
fn counts_are_numbers_in_the_workbook_and_earlier_sheets_are_reported() {
    let folder = Folder::new("earlier");
    let out = folder.0.join("out").display().to_string();
    let a = folder.file("a.csv", "Zn;Cu\n1;4\n2;5\n3;7\n5;9\n");
    let two = ["test2", &a, "--value-col", "Zn", "--value-col", "Cu", "--workbook", "-o", &out];
    assert_eq!(run(&two).0, 0);
    let sheet =
        openucl_data::Table::read(&folder.0.join("out/a_test2_results.xlsx"), &Default::default()).unwrap();
    let row = |first: &str| (0..sheet.rows.len()).find(|r| sheet.text(*r, 0) == first).unwrap();
    let column =
        |name: &str| (0..sheet.columns.len()).find(|c| sheet.text(row("result"), *c) == name).unwrap();
    for name in ["n1", "n2"] {
        assert_eq!(sheet.rows[row("result") + 1][column(name)], openucl_data::Cell::Number(4.0), "{name}");
    }

    let ucl = |columns: &[&str]| run(&[&["ucl", &a, "-o", &out], columns].concat()).2;
    assert!(!ucl(&["--value-col", "Zn", "--value-col", "Cu"]).contains("not of this run"));
    assert!(ucl(&["--value-col", "Zn"]).contains("also holds 1 earlier sheet, not of this run"));
}

#[test]
fn values_left_out_are_reported_on_the_terminal_the_sheet_and_the_summary() {
    let folder = Folder::new("leftout");
    let long = folder.file(
        "long.csv",
        "Zn;D_Zn;D_Cu\n12.5;1;0\n<0.5;;\nND;;\n3.2 J;1;\n8;1;\n1E31;1;\n0.8;;\n1;0;\n6;1;\n7;1;\n",
    );
    let out = folder.0.join("out").display().to_string();
    let args = ["ucl", &long, "--value-col", "Zn", "--nd-flag-col", "D_Zn", "-o", &out];
    let (code, _, errors) = run(&args);
    assert_eq!(code, 0, "{errors}");
    for expected in [
        "warning: D_Cu marks no nondetects: there is no column Cu.",
        "warning: Zn: 2 cells are not numbers and are left out: \"ND\" (row 3), \"3.2 J\" (row 4)",
        "warning: 1 value of Zn is 1E31 or more and counts as missing, as in ProUCL (row 6)",
        "warning: 1 blank in D_Zn beside a value of Zn marks a nondetect, as in ProUCL (row 7)",
    ] {
        assert!(errors.contains(expected), "{expected}\n{errors}");
    }
    assert!(folder.read("out/ucl/Zn.txt").contains("4 detected, 3 ND (42.86%); 3 left out"));
    assert!(folder.read("out/long_ucl_summary.csv").contains("3 values left out"));

    let packed = folder.file("packed.csv", "p;x;v\nA;Zn;\"1;2;NA;1E31;4\"\n");
    let (_, text, errors) = run(&["summary", &packed]);
    assert!(errors.contains("warning: A / Zn: 2 values left out"), "{errors}");
    assert!(!text.contains("E+3") && !text.contains("e30"), "{text}");
}

#[test]
fn a_detection_limit_of_zero_is_reported() {
    let folder = Folder::new("zerolimit");
    let long = folder.file("long.csv", "Zn;Cu;D_Cu\n1;0;0\n<0;2;1\n3;-1;0\n4;4;1\n<0;5;1\n");
    let (_, _, errors) = run(&["summary", &long, "--long"]);
    assert!(
        errors.contains("warning: 2 nondetects of Zn have a detection limit of 0: check them (rows 2, 5)"),
        "{errors}"
    );
    assert!(
        errors.contains("warning: 1 nondetect of Cu has a detection limit of 0: check it (row 1)"),
        "{errors}"
    );
    let packed = folder.file("packed.csv", "p;x;v\nA;Zn;\"1;2;<0;4\"\n");
    let (_, _, errors) = run(&["summary", &packed]);
    assert!(errors.contains("warning: A / Zn: 1 nondetect has a detection limit of 0: check it"), "{errors}");
}

#[test]
fn a_very_small_p_is_not_written_as_equal_to_less_than() {
    let folder = Folder::new("smallp");
    let rows = (1..=20).map(|i| format!("A;{i}\nB;{}\n", 100 * i * i));
    let file = folder.file("p.csv", &format!("G;Zn\nA;900000\n{}", rows.collect::<String>()));
    let by_group = folder.file(
        "g.csv",
        &format!("G;Zn\n{}", (1..=20).map(|i| format!("A;{i}\nB;{}\n", 500 + i)).collect::<String>()),
    );
    for args in [
        vec!["test1", &file, "--value-col", "Zn", "--cs", "1e6", "--lower"],
        vec!["test1", &by_group, "--value-col", "Zn", "--cs", "1e6", "--two-sided"],
        vec!["anova", &by_group, "--value-col", "Zn", "--group-col", "G"],
        vec!["ucl", &file, "--value-col", "Zn"],
    ] {
        let (_, text, errors) = run(&args);
        assert!(text.contains("p < 0.0001") && !text.contains("= <"), "{args:?}\n{errors}{text}");
    }
}

#[test]
fn a_worksheet_is_chosen_by_name() {
    let book =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../openucl-data/tests/data/two-sheets-typed-numbers.xlsx");
    let (_, first, errors) = run(&["dump", book]);
    assert!(first.contains("Aluminum"));
    assert!(errors.contains("has 2 worksheets (Alluminio, Trend): only the first is read"), "{errors}");
    let (code, text, errors) = run(&["trend", book, "--sheet", "Trend", "--value-col", "Value"]);
    assert_eq!((code, errors.as_str()), (0, ""));
    assert!(text.contains("worksheet Trend"));
    let folder = Folder::new("sheet");
    assert_eq!(run(&["ucl", book, "--sheet", "Zinc"]).0, 3);
    assert_eq!(run(&["ucl", &folder.file("wells.csv", PACKED), "--sheet", "1"]).0, 3);
}

#[test]
fn every_command_explains_itself() {
    let (code, general, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(!general.contains('{'), "{general}");
    let commands = general.split("commands:\n").nth(1).unwrap().split("\n\n").next().unwrap();
    let names: Vec<&str> = commands
        .lines()
        .filter(|l| !l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert_eq!(names.len(), 11, "{names:?}");
    for name in names {
        let (code, help, errors) = run(&[name, "--help"]);
        assert_eq!((code, errors.as_str()), (0, ""), "{name}");
        assert!(help.starts_with(&format!("openucl {name} <file>")), "{help}");
        assert!(help.contains(&format!("examples:\n  openucl {name} ")), "{help}");
        assert_eq!(run(&["help", name]).1, help);
        assert_eq!(run(&[name, "wells.csv", "-h"]).1, help);
    }
    let ucl = run(&["ucl", "--help"]).1;
    assert!(ucl.contains("--boot <n>") && !ucl.contains("--coverage"), "{ucl}");
    assert_eq!(run(&["help"]).1, general);
    assert_eq!(run(&[]).1, general);
    assert_eq!(run(&["help", "nope"]).0, 2);
    assert_eq!(run(&["nope", "--help"]).0, 2);
}

#[test]
fn no_result_at_all_has_its_exit_code() {
    let folder = Folder::new("nothing");
    let constant = folder.file("constant.csv", "p;x;v\nA;Zn;\"4;4;4;4\"\nB;Zn;\"1;2\"\n");
    let censored = folder.file("censored.csv", "p;x;v\nA;Zn;\"<1;<2;<3\"\n");
    let mixed = folder.file("mixed.csv", "p;x;v\nA;Zn;\"4;4;4;4\"\nB;Zn;\"1;2;4;7\"\n");
    let out = folder.0.join("out").display().to_string();
    let (code, text, errors) = run(&["ucl", &constant, "-o", &out]);
    assert_eq!(code, 1, "{errors}");
    assert!(text.contains("(0 processed, 2 skipped"), "{text}");
    assert!(errors.contains("skipped: all 4 values are identical"), "{errors}");
    assert!(errors.ends_with("error: no series gave a result\n"), "{errors}");
    // The reasons stay in the summary.
    assert!(folder.read("out/constant_ucl_summary.csv").contains("fewer than 3 detects"));
    assert_eq!(run(&["summary", &censored]).0, 1);
    assert_eq!(run(&["gof", &censored]).0, 1);
    assert_eq!(run(&["gof", &censored, "--gamma"]).0, 1);
    // One result is enough.
    for command in ["ucl", "gof", "summary"] {
        assert_eq!(run(&[command, &mixed]).0, 0, "{command}");
    }
}

#[test]
fn errors_have_their_exit_code() {
    let folder = Folder::new("errors");
    let input = folder.file("wells.csv", PACKED);
    let broken = folder.file("broken.csv", "point;parameter;values\nA;x;\"1;two;3\"\n");
    assert_eq!(run(&["--version"]).0, 0);
    assert_eq!(run(&["nope", &input]).0, 2);
    for args in [
        &["ucl"][..],
        &["ucl", "missing.csv"],
        &["ucl", &broken],
        &["ucl", &input, "--alpha", "0.6"],
        &["ucl", &input, "--alpha"],
        &["ucl", &input, "--cs", "3"],
        &["ucl", &input, "--bundle"],
        &["ucl", &input, "--workbook"],
        &["summary", &input, "--workbook"],
        &["ucl", &input, "--nd-flag-value", "0"],
        &["test1", &input],
        &["test2", &input],
        &["anova", &folder.file("one.csv", "p;x;v\nA;x;\"1;2;3\"\n")],
    ] {
        let (code, output, errors) = run(args);
        assert_eq!((code, output.as_str()), (3, ""), "{args:?}");
        assert!(errors.starts_with("error: "), "{args:?}");
    }
}
