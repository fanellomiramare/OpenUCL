//! The `openucl` command. Exit codes: 0 done, 1 no series gave a result, 2 unknown command,
//! 3 input or option error.

use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

use openucl_core::Alternative;
use openucl_core::btv::BtvOptions;
use openucl_core::ucl::Bootstrap;
use openucl_data::{Cell, Series};
use openucl_report::batch::Batch;
use openucl_report::hypothesis::{self, Sample, TestOptions};
use openucl_report::listing::{self, Line};
use openucl_report::parallel::in_parallel;
use openucl_report::sheet::{Row, Sheet};
use openucl_report::ucl::{UclOptions, gamma_level};
use openucl_report::{
    Focus, Pick, Report, Source, btv, identification, num, outliers, series_name, trend, ucl,
};

mod help;
mod options;

use options::{Options, left_out};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let mut out = io::stdout().lock();
    match run(&mut out).and_then(|code| Ok(out.flush().map(|()| code)?)) {
        Ok(code) => code,
        // The reader of our output went away, as with `openucl ... | head`.
        Err(e) if e.downcast_ref().is_some_and(|e: &io::Error| e.kind() == ErrorKind::BrokenPipe) => {
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(3)
        }
    }
}

fn run(out: &mut dyn Write) -> Result<ExitCode> {
    let args = std::env::args_os().skip(1).map(|a| a.into_string());
    let args: Vec<String> =
        args.collect::<std::result::Result<_, _>>().map_err(|a| format!("unreadable argument {a:?}"))?;
    let asks_help = |arg: &String| arg == "-h" || arg == "--help";
    let (name, rest) = match args.as_slice() {
        [] => ("help", &[][..]),
        [help, ..] if asks_help(help) => ("help", &[][..]),
        [name, rest @ ..] => (name.as_str(), rest),
    };
    let (name, wants_help) = match (name, rest) {
        ("--version", _) => {
            writeln!(out, "openucl {}", openucl_report::VERSION)?;
            return Ok(ExitCode::SUCCESS);
        }
        ("help", []) => {
            write!(out, "{}", help::general())?;
            return Ok(ExitCode::SUCCESS);
        }
        ("help", [name, ..]) => (name.as_str(), true),
        _ => (name, rest.iter().any(asks_help)),
    };
    let Some(command) = help::command(name) else {
        eprintln!("error: unknown command '{name}' (see openucl --help)");
        return Ok(ExitCode::from(2));
    };
    if wants_help {
        write!(out, "{}", command.help())?;
        return Ok(ExitCode::SUCCESS);
    }
    let options = Options::parse(rest, command)?;
    let mut job = Job { out, arguments: rest.join(" ") };
    let run = match command.name {
        "summary" => Job::summary,
        "gof" => Job::gof,
        "ndstats" => Job::nondetect_estimates,
        "ucl" => Job::ucl,
        "btv" => Job::btv,
        "outlier" => Job::outliers,
        "test1" => Job::one_sample,
        "test2" => Job::two_sample,
        "anova" => Job::anova,
        "trend" => Job::trend,
        "dump" => Job::dump,
        other => unreachable!("{other} has no function"),
    };
    let done = run(&mut job, &options)?;
    if done == 0 {
        eprintln!("error: no series gave a result");
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// The result of one series or comparison, with the names of its sheet.
struct Item {
    point: String,
    parameter: String,
    /// Cells of the summary when there is no report.
    identification: Vec<String>,
    report: std::result::Result<Report, String>,
    /// Values of the series that are not blank but missing.
    left_out: usize,
}

/// Every command returns how many results it gave.
struct Job<'a> {
    out: &'a mut dyn Write,
    /// As typed, for the summaries.
    arguments: String,
}

impl Job<'_> {
    fn summary(&mut self, o: &Options) -> Result<usize> {
        let title = "DESCRIPTIVE STATISTICS (detected values)";
        self.listing(o, "summary", title, &listing::SUMMARY_HEADER, &[], listing::summary)
    }

    fn gof(&mut self, o: &Options) -> Result<usize> {
        let alpha = level(o)?;
        match (o.has("--lognormal"), o.has("--gamma")) {
            (true, true) => Err("--gamma and --lognormal are mutually exclusive".into()),
            (_, true) => {
                let tabulated = gamma_level(alpha);
                let title = format!("GOODNESS OF FIT, GAMMA (alpha = {})", num(tabulated));
                let mut notes = vec![
                    "critical values: Singh, Singh and Iaci (2002); OpenUCL Technical Guide, section A.3."
                        .to_string(),
                ];
                if tabulated != alpha {
                    let used = num(tabulated);
                    notes.push(format!(
                        "critical values exist for alpha 0.10, 0.05 and 0.01: {used} is used."
                    ));
                }
                let header = &listing::GAMMA_GOF_HEADER;
                self.listing(o, "gof", &title, header, &notes, |s| listing::gamma_gof(s, tabulated))
            }
            (lognormal, _) => {
                let distribution = if lognormal { "LOGNORMAL" } else { "NORMAL" };
                let title = format!("GOODNESS OF FIT, {distribution} (alpha = {})", num(alpha));
                let mut notes = vec![
                    "Shapiro-Wilk by AS R94 (Royston 1995), up to n = 2000; Lilliefors critical \
                     values by Abdi and Molin (2007)."
                        .to_string(),
                ];
                let tabulated = openucl_core::gof::tabulated_alpha(alpha);
                if (tabulated - alpha).abs() > 1e-9 {
                    notes.push(format!(
                        "Lilliefors critical values at the tabulated level {}.",
                        num(tabulated)
                    ));
                }
                let header = &listing::GOF_HEADER;
                self.listing(o, "gof", &title, header, &notes, |s| listing::gof(s, alpha, lognormal))
            }
        }
    }

    fn nondetect_estimates(&mut self, o: &Options) -> Result<usize> {
        let title = "ESTIMATES WITH NONDETECTS";
        let notes = ["KM = Kaplan-Meier (eq. 4.2-4.4 of the OpenUCL Technical Guide); LROS, GROS = robust ROS (sections 4.3.3, 4.3.4).".into()];
        self.listing(o, "ndstats", title, &listing::NONDETECT_HEADER, &notes, listing::nondetect_estimates)
    }

    fn ucl(&mut self, o: &Options) -> Result<usize> {
        let default = Bootstrap::default();
        let options = UclOptions {
            cc: 1.0 - level(o)?,
            bootstrap: Bootstrap {
                runs: o.number("--boot", 100.., "a whole number from 100 up")?.unwrap_or(default.runs),
                seed: o.number("--seed", .., "a whole number")?.unwrap_or(default.seed),
            },
        };
        self.reports(o, "ucl", &ucl::HEADER, |s, source| ucl::report(s, source, options, Focus::All))
    }

    fn btv(&mut self, o: &Options) -> Result<usize> {
        let default = BtvOptions::default();
        let above_zero = f64::MIN_POSITIVE;
        let options = BtvOptions {
            cc: 1.0 - level(o)?,
            coverage: o.number("--coverage", above_zero..1.0, "between 0 and 1")?.unwrap_or(default.coverage),
            future_k: o.number("--k", 1.., "a whole number from 1 up")?.unwrap_or(default.future_k),
        };
        self.reports(o, "btv", &btv::HEADER, |s, source| btv::report(s, source, options, Focus::All))
    }

    fn outliers(&mut self, o: &Options) -> Result<usize> {
        let max = o.number("--max-outliers", 1..=10, "a whole number from 1 to 10")?.unwrap_or(1);
        self.reports(o, "outlier", &outliers::HEADER, |s, source| outliers::report(s, source, max, false))
    }

    fn one_sample(&mut self, o: &Options) -> Result<usize> {
        let cs = o.number("--cs", f64::MIN..=f64::MAX, "a number")?;
        let cs = cs.ok_or("--cs <value>, the comparison value, is required")?;
        let p0 = o.number("--p0", 0.0..=1.0, "between 0 and 1")?;
        if p0.is_some_and(|p| p <= 0.0 || p >= 1.0) {
            return Err("--p0 must be above 0 and below 1".into());
        }
        let options = TestOptions { p0, ..test_options(o)? };
        if p0.is_some() && options.difference > 0.0 {
            return Err("--difference does not apply to the proportion test: leave out --p0".into());
        }
        let header = &hypothesis::ONE_SAMPLE_HEADER;
        self.reports(o, "test1", header, |s, source| {
            hypothesis::one_sample(s, source, cs, options, Pick::All)
        })
    }

    fn two_sample(&mut self, o: &Options) -> Result<usize> {
        let options = test_options(o)?;
        let groups = (o.text("--group-a"), o.text("--group-b"));
        let columns = o.all("--value-col");
        let mut headers = Vec::new();
        for file in &o.files {
            headers.push(("input", o.source(file)?.to_string()));
        }
        let [first, second] = match (o.files.as_slice(), groups) {
            ([a, b], (None, None)) => {
                let sample = |file: &Path| pooled(file.display().to_string(), &o.series(file)?);
                [sample(a)?, sample(b)?]
            }
            ([file], (Some(a), Some(b))) => {
                let series = o.series(file)?;
                let sample = |group: &str| {
                    let same = |s: &&Series| s.point.to_lowercase() == group.trim().to_lowercase();
                    let series: Vec<Series> = series.iter().filter(same).cloned().collect();
                    if series.is_empty() {
                        return Err(format!("group '{group}' not found in {}", file.display()).into());
                    }
                    pooled(format!("{group} / {}", series[0].parameter), &series)
                };
                [sample(&a)?, sample(&b)?]
            }
            ([file], (None, None)) if columns.len() == 2 && !o.has("--group-col") => {
                let mut series = o.series(file)?.into_iter();
                let mut sample = || {
                    let s = series.next().ok_or("the file has no rows")?;
                    Ok::<_, Box<dyn std::error::Error>>(Sample {
                        name: s.parameter,
                        observations: s.observations,
                    })
                };
                [sample()?, sample()?]
            }
            _ => {
                return Err("test2 takes two files, or one file with --group-a and --group-b, or one file \
                            with exactly two --value-col"
                    .into());
            }
        };
        let report = hypothesis::two_sample(&first, &second, headers, options, Pick::All)?;
        let item = Item {
            point: String::new(),
            parameter: format!("{} vs {}", first.name, second.name),
            identification: vec![],
            report: Ok(report),
            left_out: 0,
        };
        self.write(o, "test2", &hypothesis::TWO_SAMPLE_HEADER, [item].into_iter())
    }

    fn anova(&mut self, o: &Options) -> Result<usize> {
        let alpha = level(o)?;
        let file = o.file()?;
        let source = o.source(file)?;
        let series = o.series(file)?;
        let mut parameters: Vec<&str> = Vec::new();
        for s in &series {
            if !parameters.contains(&s.parameter.as_str()) {
                parameters.push(&s.parameter);
            }
        }
        let items: Vec<Item> = parameters
            .into_iter()
            .map(|parameter| {
                let groups: Vec<&Series> = series.iter().filter(|s| s.parameter == parameter).collect();
                Item {
                    point: "anova".into(),
                    parameter: parameter.into(),
                    identification: vec![parameter.into()],
                    report: hypothesis::anova(&groups, &source, alpha, Pick::All),
                    left_out: groups.iter().map(|s| s.left_out).sum(),
                }
            })
            .collect();
        if items.iter().all(|i| i.report.is_err()) {
            return Err(
                "ANOVA requires at least 2 groups with 2 or more observations each (--group-col)".into()
            );
        }
        self.write(o, "anova", &hypothesis::ANOVA_HEADER, items.into_iter())
    }

    fn trend(&mut self, o: &Options) -> Result<usize> {
        let alpha = level(o)?;
        self.reports(o, "trend", &trend::HEADER, |s, source| trend::report(s, source, alpha, false))
    }

    fn dump(&mut self, o: &Options) -> Result<usize> {
        let table = o.table(o.file()?)?;
        writeln!(self.out, "columns ({}): {}", table.columns.len(), table.columns.join(" | "))?;
        writeln!(self.out, "rows: {}", table.rows.len())?;
        for (i, row) in (1..).zip(&table.rows) {
            let show = |c: &Cell| match c {
                Cell::Empty => "''".to_string(),
                Cell::Number(v) => num(*v),
                Cell::Text(s) | Cell::Written(_, s) => format!("'{s}'"),
            };
            let cells: Vec<String> = row.iter().map(show).collect();
            writeln!(self.out, "{i:>4}: {}", cells.join(" | "))?;
        }
        Ok(1)
    }

    /// One sheet per series.
    fn reports(
        &mut self,
        o: &Options,
        command: &'static str,
        header: &[&'static str],
        report: impl Fn(&Series, &Source) -> std::result::Result<Report, String> + Send + Sync,
    ) -> Result<usize> {
        let file = o.file()?;
        let source = o.source(file)?;
        let series = o.series(file)?;
        let item = |s: &Series| Item {
            point: s.point.clone(),
            parameter: s.parameter.clone(),
            identification: identification(s),
            report: report(s, &source),
            left_out: s.left_out,
        };
        std::thread::scope(|scope| self.write(o, command, header, in_parallel(scope, &series, item)))
    }

    /// Prints the sheets, or writes them with the summary in the --out folder. A series
    /// without a report does not stop the others.
    fn write(
        &mut self,
        o: &Options,
        command: &'static str,
        header: &[&'static str],
        items: impl Iterator<Item = Item>,
    ) -> Result<usize> {
        let mut batch = self.batch(o, command, header)?;
        let mut kept: Vec<(String, std::result::Result<Report, String>)> = Vec::new();
        let (mut done, mut skipped) = (0, 0);
        for item in items {
            let workbook = o.has("--workbook").then(|| item.report.clone());
            let (cells, mut warnings) = match item.report {
                Ok(report) => {
                    match &mut batch {
                        Some(b) => b.write_sheet(&item.point, &item.parameter, &report.sheet)?,
                        None => write!(self.out, "{}", report.sheet.render_text())?,
                    }
                    done += 1;
                    (report.cells, report.warnings)
                }
                Err(reason) => {
                    skipped += 1;
                    (item.identification, vec![format!("skipped: {reason}")])
                }
            };
            warn(&item.point, &item.parameter, &warnings);
            if let Some(b) = &mut batch {
                // Already on the terminal, from the reading of the file.
                warnings.extend((item.left_out > 0).then(|| left_out(item.left_out)));
                b.row(cells, &warnings);
            }
            if let Some(mut report) = workbook {
                if let Ok(report) = &mut report {
                    report.warnings = warnings;
                }
                // As the window names them: the parameter first.
                let single = item.point.is_empty() || item.point == command;
                let name =
                    if single { item.parameter } else { format!("{} · {}", item.parameter, item.point) };
                kept.push((name, report));
            }
        }
        let skipped = if skipped > 0 { format!(", {skipped} skipped") } else { String::new() };
        let files = match batch {
            Some(b) => {
                let sheets = b.sheets_dir().display().to_string();
                let earlier = b.earlier_sheets();
                if earlier > 0 {
                    eprintln!(
                        "warning: {sheets} also holds {earlier} earlier sheet{}, not of this run",
                        if earlier == 1 { "" } else { "s" }
                    );
                }
                let mut workbook = String::new();
                if o.has("--workbook") {
                    let path = b.write_workbook(&self.arguments, header, &kept)?;
                    workbook = format!("; workbook: {}", path.display());
                }
                let summary = b.finish(&self.arguments, done)?;
                format!("; sheets: {sheets}; summary: {}{workbook}", summary.display())
            }
            None => String::new(),
        };
        writeln!(self.out, "({done} processed{skipped}{files})")?;
        Ok(done)
    }

    /// One table with a row per series.
    fn listing(
        &mut self,
        o: &Options,
        command: &'static str,
        title: &str,
        header: &[&'static str],
        notes: &[String],
        line: impl Fn(&Series) -> Line,
    ) -> Result<usize> {
        let file = o.file()?;
        let mut sheet = Sheet::new(title, vec![("input", o.source(file)?.to_string())]);
        let series = o.series(file)?;
        let mut batch = self.batch(o, command, header)?;
        let section = sheet.section(format!("{} series", series.len()), header);
        let mut done = 0;
        for s in &series {
            let (mut cells, mut warnings) = line(s);
            done += usize::from(cells.len() > identification(s).len());
            warn(&s.point, &s.parameter, &warnings);
            if let Some(b) = &mut batch {
                warnings.extend((s.left_out > 0).then(|| left_out(s.left_out)));
                b.row(cells.clone(), &warnings);
            }
            cells.resize(header.len(), String::new());
            let cells = cells.into_iter().map(|c| if c.is_empty() { "-".into() } else { c }).collect();
            section.rows.push(Row { cells, highlighted: false });
        }
        section.notes.extend_from_slice(notes);
        write!(self.out, "{}", sheet.render_text())?;
        if let Some(b) = batch {
            writeln!(self.out, "(summary: {})", b.finish(&self.arguments, series.len())?.display())?;
        }
        Ok(done)
    }

    fn batch(&self, o: &Options, command: &'static str, header: &[&'static str]) -> Result<Option<Batch>> {
        let Some(dir) = o.text("--out") else { return Ok(None) };
        Ok(Some(Batch::new(Path::new(&dir), command, &o.files[0], o.has("--bundle"), header)?))
    }
}

fn warn(point: &str, parameter: &str, warnings: &[String]) {
    for warning in warnings {
        eprintln!("warning: {}: {warning}", series_name(point, parameter));
    }
}

/// --alpha, in the range where every method is defined.
fn level(o: &Options) -> Result<f64> {
    Ok(o.number("--alpha", 0.005..=0.495, "between 0.005 and 0.495")?.unwrap_or(0.05))
}

fn test_options(o: &Options) -> Result<TestOptions> {
    let difference = o.number("--difference", f64::MIN_POSITIVE..=f64::MAX, "a number above 0")?;
    let alternative = match (o.has("--two-sided"), o.has("--lower") || difference.is_some()) {
        (true, true) => return Err("--two-sided goes without --lower and --difference".into()),
        (true, false) => Alternative::TwoSided,
        (false, true) => Alternative::Less,
        (false, false) => Alternative::Greater,
    };
    Ok(TestOptions { alpha: level(o)?, alternative, difference: difference.unwrap_or(0.0), p0: None })
}

/// The observations of all the series, which must be of one parameter.
fn pooled(name: String, series: &[Series]) -> Result<Sample> {
    let Some(first) = series.first() else { return Err(format!("{name}: no data").into()) };
    if let Some(other) = series.iter().find(|s| s.parameter != first.parameter) {
        let (a, b) = (&first.parameter, &other.parameter);
        return Err(format!(
            "{name}: holds several parameters ({a}, {b}...), which cannot be one sample: select one with \
             --value-col, or split the file"
        )
        .into());
    }
    Ok(Sample { name, observations: series.iter().flat_map(|s| s.observations.clone()).collect() })
}
