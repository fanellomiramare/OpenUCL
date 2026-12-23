//! Every number of every sheet for the cases of `validation/cases.tsv`, at full precision, for the
//! comparison with R (`validation/README.md`):
//! `cargo run --release -p openucl-report --example validation -- <folder of the ProUCL files> <results.tsv>`

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;

use openucl_core::Alternative;
use openucl_core::btv::BtvOptions;
use openucl_core::rng::SeededRng;
use openucl_core::sample_size::{Plan, Test};
use openucl_core::ucl::Bootstrap;
use openucl_data::{Selection, Series, Table, TableOptions};
use openucl_report::hypothesis::{Sample, TestOptions, anova, one_sample, two_sample};
use openucl_report::sample_sizes::{GOALS, Goal, SIDES};
use openucl_report::ucl::UclOptions;
use openucl_report::{
    Focus, Pick, Report, Source, btv, gof, listing, outliers, set_digits, stats, trend, ucl,
};

/// Enough runs for the bootstrap limits to be told from those of another program.
const RUNS: usize = 20_000;

/// The random choices of the bootstrap methods for each size of sample, in `<results>.draws/<n>.bin`
/// as u16: with the same resamples R has to find the same limits. One half more than the runs,
/// because the Kaplan-Meier methods draw again a resample without detects.
fn write_draws(folder: &Path, sizes: &BTreeSet<usize>) {
    std::fs::create_dir_all(folder).unwrap();
    std::thread::scope(|scope| {
        for &n in sizes {
            scope.spawn(move || {
                let mut rng = SeededRng::new(Bootstrap::default().seed);
                let draws = (0..n * RUNS * 3 / 2).map(|_| u16::try_from(rng.next_index(n)).unwrap());
                let bytes: Vec<u8> = draws.flat_map(u16::to_le_bytes).collect();
                std::fs::write(folder.join(format!("{n}.bin")), bytes).unwrap();
            });
        }
    });
}

struct Dump {
    file: String,
    lines: Vec<String>,
}

impl Dump {
    fn line(&mut self, [module, case, options]: [&str; 3], [section, row, column]: [&str; 3], text: &str) {
        let fields = [module, &self.file, case, options, section, row, column, text];
        self.lines.push(fields.map(|f| f.replace(['\t', '\n'], " ")).join("\t"));
    }

    fn sheet(&mut self, at: [&str; 3], report: Result<Report, String>) {
        let sheet = match report {
            Ok(report) => report.sheet,
            Err(reason) => return self.line(at, ["", "no result", ""], &reason),
        };
        for fact in &sheet.key {
            self.line(at, ["key results", &fact.label, "value"], &fact.value);
            self.line(at, ["key results", &fact.label, "detail"], &fact.detail);
        }
        for section in &sheet.sections {
            let mut seen: HashMap<String, usize> = HashMap::new();
            for row in &section.rows {
                // The Q-Q plots are named by their first two cells.
                let names = if section.columns.get(1) == Some(&"distribution") { 2 } else { 1 };
                let mut name = row.cells[..names].join(", ");
                let times = seen.entry(name.clone()).or_default();
                *times += 1;
                if *times > 1 {
                    name += &format!(" #{times}");
                }
                for (column, text) in section.columns.iter().zip(&row.cells).skip(names) {
                    self.line(at, [&section.name, &name, column], text);
                }
            }
        }
    }
}

fn name(s: &Series) -> String {
    format!("{}|{}", s.parameter, s.point)
}

fn sample(s: &Series) -> Sample {
    Sample { name: name(s), observations: s.observations.clone() }
}

fn run(folder: &Path, case: &str, sizes: &Mutex<BTreeSet<usize>>) -> Vec<String> {
    set_digits(17);
    let mut fields = case.split('\t');
    let mut next = || fields.next().unwrap_or_default().to_string();
    let (kind, file) = (next(), next());
    let own = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../validation")).join(&file);
    let path = if own.exists() { own } else { folder.join(&file) };
    let source = Source::new(&path).unwrap();
    let table = Table::read(&path, &TableOptions::default()).unwrap();
    let read = |value: &str, flag: &str, group: &str, time: &str| {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let selection = Selection {
            value_columns: vec![value.into()],
            nd_flag_columns: some(flag).into_iter().collect(),
            group_column: some(group),
            time_column: some(time),
            ..Default::default()
        };
        table.series(&selection).unwrap()
    };
    let mut dump = Dump { file, lines: vec![] };
    let number = |text: String| text.parse::<f64>().unwrap_or_else(|_| panic!("{case}: {text}"));
    let tests = |difference: f64, p0: Option<f64>| {
        let sides = SIDES.map(|alternative| TestOptions { alpha: 0.05, alternative, difference: 0.0, p0 });
        let shifted = TestOptions { alpha: 0.05, alternative: Alternative::Less, difference, p0: None };
        sides.into_iter().chain([shifted])
    };
    let side = |o: &TestOptions| format!("{:?} S={}", o.alternative, o.difference);
    match kind.as_str() {
        "series" => {
            let (value, flag, group) = (next(), next(), next());
            for s in &read(&value, &flag, &group, "") {
                let id = name(s) + if flag.is_empty() { "" } else { "|ND" };
                let detects = s.observations.iter().filter(|o| !o.nondetect).count();
                sizes.lock().unwrap().extend([detects, s.observations.len()].into_iter().filter(|n| *n > 0));
                let bootstrap = Bootstrap { runs: RUNS, ..Default::default() };
                dump.sheet(["stats", &id, "raw"], stats::report(s, &source, false));
                dump.sheet(["stats", &id, "log"], stats::report(s, &source, true));
                dump.sheet(["gof", &id, ""], gof::report(s, &source, 0.05));
                let options = UclOptions { cc: 0.95, bootstrap };
                dump.sheet(["ucl", &id, ""], ucl::report(s, &source, options, Focus::All));
                for future_k in [1, 5] {
                    let options = BtvOptions { future_k, ..Default::default() };
                    let at = format!("k={future_k}");
                    dump.sheet(["btv", &id, &at], btv::report(s, &source, options, Focus::All));
                }
                for (half, at) in [(false, "detects"), (true, "DL/2")] {
                    dump.sheet(["outlier", &id, at], outliers::report(s, &source, 3, half));
                }
                let (cells, _) = listing::nondetect_estimates(s);
                for (column, text) in listing::NONDETECT_HEADER.iter().zip(&cells).skip(2) {
                    dump.line(["ndstats", &id, ""], ["estimates", column, "value"], text);
                }
            }
        }
        "one" => {
            let (value, flag, group) = (next(), next(), next());
            let [cs, p0, difference] = [next(), next(), next()].map(number);
            for s in &read(&value, &flag, &group, "") {
                for options in tests(difference, Some(p0)) {
                    let at = format!("{} cs={cs} p0={p0}", side(&options));
                    let id = name(s) + if flag.is_empty() { "" } else { "|ND" };
                    dump.sheet(["test1", &id, &at], one_sample(s, &source, cs, options, Pick::All));
                }
            }
        }
        "two" | "groups" => {
            let [first, second] = if kind == "two" {
                [(next(), next()), (next(), next())]
                    .map(|(value, flag)| read(&value, &flag, "", "").remove(0))
            } else {
                let all = read(&next(), &next(), &next(), "");
                [next(), next()].map(|group| all.iter().find(|s| s.point == group).unwrap().clone())
            };
            let id = format!("{} vs {}", name(&first), name(&second));
            for options in tests(number(next()), None) {
                let report = two_sample(&sample(&first), &sample(&second), vec![], options, Pick::All);
                dump.sheet(["test2", &id, &side(&options)], report);
            }
        }
        "anova" => {
            let (value, flag, group) = (next(), next(), next());
            let series = read(&value, &flag, &group, "");
            let groups: Vec<&Series> = series.iter().collect();
            let id = value + if flag.is_empty() { "" } else { "|ND" };
            dump.sheet(["anova", &id, &group], anova(&groups, &source, 0.05, Pick::All));
        }
        "trend" => {
            let (value, flag, group, time) = (next(), next(), next(), next());
            for s in &read(&value, &flag, &group, &time) {
                dump.sheet(["trend", &name(s), &time], trend::report(s, &source, 0.05, false));
            }
        }
        _ => panic!("{case}"),
    }
    dump.lines
}

/// The plans of the eight entries of ProUCL's menu: its own values, then a grid.
fn plans() -> Vec<String> {
    set_digits(17);
    let mut dump = Dump { file: "-".into(), lines: vec![] };
    let mut goals = GOALS.to_vec();
    for confidence in [0.9, 0.95, 0.99] {
        goals.extend([2.0, 25.0].map(|margin| Goal::Mean { confidence, sd: 10.0, margin }));
        for share in [0.01, 0.05, 0.1] {
            goals.extend([0, 1, 5].map(|allowed| Goal::Lot { confidence, share, allowed }));
        }
    }
    for goal in GOALS {
        let Goal::Test(Plan { test, .. }) = goal else { continue };
        for alternative in SIDES {
            for (alpha, beta) in [(0.025, 0.2), (0.05, 0.05), (0.1, 0.1)] {
                let deltas = if test == Test::Proportion { [0.05, 0.15] } else { [1.5, 4.0] };
                goals.extend(deltas.map(|delta| {
                    Goal::Test(Plan { test, alternative, alpha, beta, delta, sd: 4.0, p0: 0.3 })
                }));
            }
        }
    }
    for goal in goals {
        let at = format!("{goal:?}");
        dump.sheet(["size", goal.name(), &at], goal.answer(None).map(|a| a.report));
    }
    dump.lines
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, out] = arguments.as_slice() else { panic!("usage: validation <folder> <results.tsv>") };
    let cases = include_str!("../../../validation/cases.tsv");
    let mut lines = vec!["module\tfile\tcase\toptions\tsection\trow\tcolumn\ttext".to_string()];
    let sizes = Mutex::new(BTreeSet::new());
    std::thread::scope(|scope| {
        let (folder, sizes) = (Path::new(folder), &sizes);
        let work: Vec<_> = cases.lines().map(|case| scope.spawn(move || run(folder, case, sizes))).collect();
        lines.extend(work.into_iter().flat_map(|w| w.join().expect("a case failed")));
    });
    lines.extend(plans());
    write_draws(&Path::new(out).with_extension("draws"), &sizes.into_inner().unwrap());
    std::fs::write(out, lines.join("\n") + "\n").unwrap();
    println!("{} numbers and words", lines.len() - 1);
}
