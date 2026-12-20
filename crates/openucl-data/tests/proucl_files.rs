//! Reads the sample files installed with ProUCL 5.2 and compares every series with what
//! OpenUCL 0.16.2 (C#) read. Needs those files, so it runs on request:
//! `PROUCL_DATA=<folder> cargo test -p openucl-data -- --ignored`

use std::path::Path;

use openucl_data::{Selection, Table, TableOptions};

#[test]
#[ignore = "needs the ProUCL sample files (PROUCL_DATA)"]
fn every_proucl_file_gives_the_same_series() {
    let folder = std::env::var("PROUCL_DATA").expect("PROUCL_DATA is the folder of the sample files");
    let mut table = None;
    let mut series = 0;
    for line in include_str!("data/proucl-files.tsv").lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["T", file, rows, columns] => {
                let read = Table::read(&Path::new(&folder).join(file), &TableOptions::default()).unwrap();
                assert_eq!(
                    (read.rows.len().to_string(), read.columns.join("|")),
                    (rows.into(), columns.into())
                );
                table = Some(read);
            }
            ["S", file, column, flag, missing, tokens] => {
                let selection = Selection {
                    value_columns: vec![column.into()],
                    nd_flag_columns: if flag.is_empty() { vec![] } else { vec![flag.into()] },
                    ..Default::default()
                };
                let read = table.as_ref().unwrap().series(&selection).unwrap();
                let text: Vec<String> = read[0]
                    .observations
                    .iter()
                    .map(|o| format!("{}{}", if o.nondetect { "<" } else { "" }, o.value))
                    .collect();
                assert_eq!(
                    (read[0].missing.to_string(), text.join(";")),
                    (missing.into(), tokens.into()),
                    "{file} {column}"
                );
                series += 1;
            }
            _ => panic!("{line}"),
        }
    }
    assert_eq!(series, 80);
}
