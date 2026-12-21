//! The UCL module: the variables of a table, the dialog that chooses them, and the
//! computation, which runs beside the window so that the window stays usable.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::*;
use openucl_core::ucl::Bootstrap;
use openucl_data::{Selection, Series, Table};
use openucl_report::Source;
use openucl_report::ucl::{self, UclOptions};

use crate::document::{Item, Results};

pub const MODULE: &str = "UCLs and EPCs · all methods";

pub struct Variable {
    pub name: String,
    /// Cells with a number.
    pub values: usize,
    /// ProUCL's status column of the variable and the nondetects it marks.
    pub nondetects: Option<(String, usize)>,
}

/// The numeric columns, without the "D_" columns that flag another column.
pub fn variables(table: &Table) -> Vec<Variable> {
    let flags = flag_columns(table);
    let columns = table.numeric_columns(&[]).into_iter().filter(|c| !flags.contains(c));
    columns
        .map(|name| {
            let column = table.column_index(&name).expect("listed by the table");
            let numbers = (0..table.rows.len()).filter(|&row| table.number(row, column).is_some());
            let values = numbers.clone().count();
            let nondetects = table.status_column(&name).map(|status| {
                let flag = table.column_index(status).expect("listed by the table");
                (status.to_string(), numbers.filter(|&row| table.text(row, flag) == "0").count())
            });
            Variable { name, values, nondetects }
        })
        .collect()
}

/// "D_Zn" when "Zn" is a column too.
fn flag_columns(table: &Table) -> Vec<String> {
    let flagged = |c: &String| {
        let rest =
            c.trim().get(2..).filter(|_| c.trim().get(..2).is_some_and(|p| p.eq_ignore_ascii_case("D_")));
        rest.is_some_and(|rest| table.column_index(rest).is_ok())
    };
    table.columns.iter().filter(|c| flagged(c)).cloned().collect()
}

/// A column that can split the data, and what it would give.
pub struct GroupColumn {
    pub name: String,
    pub groups: usize,
    pub description: String,
    /// Numbers, such as a variable: listed apart, after the columns of names.
    pub numeric: bool,
}

fn group_columns(table: &Table) -> Vec<GroupColumn> {
    let flags = flag_columns(table);
    let numeric = table.numeric_columns(&[]);
    let columns = (0..table.columns.len()).filter(|&c| !flags.contains(&table.columns[c]));
    let mut found: Vec<GroupColumn> = columns
        .map(|column| {
            let mut groups: Vec<String> = Vec::new();
            for row in 0..table.rows.len() {
                let text = table.text(row, column);
                let text = if text.is_empty() { "(missing group)".into() } else { text.into_owned() };
                if !groups.contains(&text) {
                    groups.push(text);
                }
            }
            let name = table.columns[column].trim().to_string();
            let shown = groups.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            let more = groups.len().saturating_sub(3);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            let description = format!("{name}: {} groups, {shown}{more}", groups.len());
            let numeric = numeric.contains(&table.columns[column]);
            GroupColumn { name, groups: groups.len(), description, numeric }
        })
        .collect();
    found.sort_by_key(|g| g.numeric);
    found
}

/// What the user chose; checked, so the computation can start.
pub struct Choices {
    pub variables: Vec<String>,
    pub group: Option<String>,
    pub use_nondetects: bool,
    pub options: UclOptions,
}

/// The "Select variables" dialog of the UCL module, with its options in the same window.
pub struct UclDialog {
    /// The data document it reads.
    pub document: usize,
    file: String,
    rows: usize,
    variables: Vec<Variable>,
    chosen: Vec<bool>,
    search: String,
    groups: Vec<GroupColumn>,
    group: Option<usize>,
    use_nondetects: bool,
    confidence: String,
    runs: String,
    seed: String,
    problems: Problems,
}

#[derive(Default)]
struct Problems {
    variables: Option<&'static str>,
    confidence: Option<&'static str>,
    runs: Option<&'static str>,
    seed: Option<&'static str>,
}

pub enum Answer {
    Compute(Choices),
    Cancel,
}

/// Accepts a decimal comma as well as a point.
fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

fn whole(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok()
}

impl UclDialog {
    /// `use_nondetects`: from the menu, "With NDs" or "Full (w/o NDs)".
    pub fn new(
        document: usize,
        file: &str,
        table: &Table,
        use_nondetects: bool,
        options: UclOptions,
    ) -> Self {
        let variables = variables(table);
        Self {
            document,
            file: file.to_string(),
            rows: table.rows.len(),
            chosen: vec![false; variables.len()],
            variables,
            search: String::new(),
            groups: group_columns(table),
            group: None,
            use_nondetects,
            confidence: options.cc.to_string(),
            runs: options.bootstrap.runs.to_string(),
            seed: options.bootstrap.seed.to_string(),
            problems: Problems::default(),
        }
    }

    pub fn has_variables(&self) -> bool {
        !self.variables.is_empty()
    }

    fn any_nondetects(&self) -> bool {
        self.variables.iter().any(|v| v.nondetects.is_some())
    }

    fn selected(&self) -> Vec<&str> {
        self.variables.iter().zip(&self.chosen).filter(|(_, on)| **on).map(|(v, _)| v.name.as_str()).collect()
    }

    /// What Compute will produce, in words.
    fn plan(&self) -> String {
        let names = self.selected();
        if names.is_empty() {
            return "Tick at least one variable.".into();
        }
        let n = names.len();
        let results = match self.group.map(|g| self.groups[g].groups) {
            None => format!("{n} result{}, one per variable", plural(n)),
            Some(g) => format!("{n} variable{} × {g} groups = {} results", plural(n), n * g),
        };
        format!(
            "Computes {results}, in one new document: \"{}\". The data stay as they are.",
            self.document_name()
        )
    }

    /// "UCL · Zn, Cu by Zone · data.xls"
    pub fn document_name(&self) -> String {
        let names = self.selected();
        let shown = if names.len() > 3 {
            format!("{} and {} more", names[..3].join(", "), names.len() - 3)
        } else {
            names.join(", ")
        };
        let by = self.group.map(|g| format!(" by {}", self.groups[g].name)).unwrap_or_default();
        format!("UCL · {shown}{by} · {}", self.file)
    }

    fn check(&mut self) -> Option<Choices> {
        let confidence = number(&self.confidence).filter(|c| (0.5..1.0).contains(c));
        let runs = whole(&self.runs).filter(|r| *r >= 100);
        let seed = whole(&self.seed);
        self.problems = Problems {
            variables: self.selected().is_empty().then_some("Tick at least one variable."),
            confidence: confidence.is_none().then_some("Write a number from 0.5 to 0.999, such as 0.95."),
            runs: runs.is_none().then_some("Write a whole number from 100 up, such as 2000."),
            seed: seed.is_none().then_some("Write a whole number, such as 381."),
        };
        let p = &self.problems;
        if p.variables.or(p.confidence).or(p.runs).or(p.seed).is_some() {
            return None;
        }
        Some(Choices {
            variables: self.selected().into_iter().map(String::from).collect(),
            group: self.group.map(|g| self.groups[g].name.clone()),
            use_nondetects: self.use_nondetects && self.any_nondetects(),
            options: UclOptions {
                cc: confidence?,
                bootstrap: Bootstrap { runs: usize::try_from(runs?).ok()?, seed: seed? },
            },
        })
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Answer> {
        let mut answer = None;
        ui.set_width(600.0);
        ui.heading(MODULE);
        ui.weak(format!("Data: {} · {} rows", self.file, self.rows));
        ui.separator();

        step(ui, "1 · Variables");
        ui.horizontal(|ui| {
            let search =
                TextEdit::singleline(&mut self.search).hint_text("Search variables").desired_width(540.0);
            ui.add(search);
            if !self.search.is_empty() && ui.button("×").on_hover_text("Clear the search").clicked() {
                self.search.clear();
            }
        });
        let query = self.search.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.variables.len())
            .filter(|&i| self.variables[i].name.to_lowercase().contains(&query))
            .collect();
        let on = shown.iter().filter(|&&i| self.chosen[i]).count();
        ScrollArea::vertical().max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
            Grid::new("variables").num_columns(3).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                let mut all = !shown.is_empty() && on == shown.len();
                let label = if query.is_empty() {
                    "Select all".to_string()
                } else {
                    format!("Select all {} shown", shown.len())
                };
                let select_all = Checkbox::new(&mut all, RichText::new(label).strong())
                    .indeterminate(on > 0 && on < shown.len());
                if ui.add_enabled(!shown.is_empty(), select_all).changed() {
                    let every = on == shown.len();
                    for &i in &shown {
                        self.chosen[i] = !every;
                    }
                    self.problems.variables = None;
                }
                ui.label(RichText::new("Values").strong());
                ui.label(RichText::new("Nondetects").strong());
                ui.end_row();
                for &i in &shown {
                    let variable = &self.variables[i];
                    if ui.checkbox(&mut self.chosen[i], &variable.name).changed() {
                        self.problems.variables = None;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(variable.values.to_string())
                    });
                    match &variable.nondetects {
                        Some((column, count)) => ui.label(format!("{count}, from column {column}")),
                        None => ui.weak("none"),
                    };
                    ui.end_row();
                }
            });
        });
        if shown.is_empty() && !self.variables.is_empty() {
            ui.horizontal(|ui| {
                ui.weak(format!("No variable matches \"{}\".", self.search.trim()));
                if ui.link("Clear the search").clicked() {
                    self.search.clear();
                }
            });
        }
        let selected = self.chosen.iter().filter(|c| **c).count();
        let hidden = selected - on;
        let mut count = if query.is_empty() {
            format!("{} variables · {selected} selected", self.variables.len())
        } else {
            format!("{} of {} shown · {selected} selected", shown.len(), self.variables.len())
        };
        if hidden > 0 {
            count += &format!(" ({hidden} not shown by the search, still selected)");
        }
        ui.weak(count);
        if self.any_nondetects() {
            ui.weak("D_ columns mark nondetects (0 = nondetect), so they are not listed as variables.");
        } else {
            ui.weak(format!("{} has no D_ columns: every value counts as detected.", self.file));
        }
        problem(ui, self.problems.variables);

        let chosen: Vec<String> = self.selected().into_iter().map(String::from).collect();
        let chosen: Vec<&str> = chosen.iter().map(String::as_str).collect();
        if self.group.is_some_and(|g| chosen.contains(&self.groups[g].name.as_str())) {
            self.group = None;
        }
        ui.add_space(6.0);
        step(ui, "2 · Groups and nondetects");
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.weak("Split by group");
                let text =
                    self.group.map_or("No groups: one result per variable", |g| &self.groups[g].description);
                ComboBox::from_id_salt("group").width(280.0).selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.group, None, "No groups: one result per variable");
                    let mut numbers_shown = false;
                    for (i, group) in self.groups.iter().enumerate() {
                        // A variable being computed cannot split itself.
                        if chosen.contains(&group.name.as_str()) {
                            continue;
                        }
                        if group.numeric && !numbers_shown {
                            numbers_shown = true;
                            ui.separator();
                            ui.weak("Columns of numbers");
                        }
                        ui.selectable_value(&mut self.group, Some(i), &group.description);
                    }
                });
            });
            if self.any_nondetects() {
                ui.vertical(|ui| {
                    ui.weak("Nondetects");
                    let text = |on: bool| {
                        if on { "Use the D_ columns" } else { "Ignore them: every value is detected" }
                    };
                    ComboBox::from_id_salt("nondetects")
                        .width(280.0)
                        .selected_text(text(self.use_nondetects))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.use_nondetects, true, text(true));
                            ui.selectable_value(&mut self.use_nondetects, false, text(false));
                        });
                });
            }
        });

        ui.add_space(6.0);
        step(ui, "3 · Options");
        ui.columns(3, |columns| {
            field(
                &mut columns[0],
                "Confidence level",
                &mut self.confidence,
                "0.5 to 0.999; ProUCL uses 0.95",
                &mut self.problems.confidence,
            );
            field(
                &mut columns[1],
                "Bootstrap runs",
                &mut self.runs,
                "100 or more; ProUCL uses 2000",
                &mut self.problems.runs,
            );
            field(
                &mut columns[2],
                "Random seed",
                &mut self.seed,
                "Same seed, same results",
                &mut self.problems.seed,
            );
        });

        ui.add_space(8.0);
        Frame::new().fill(crate::pale_blue(ui)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(self.plan()).color(crate::blue(ui)));
        });
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let compute =
                Button::new(RichText::new("Compute").strong()).fill(crate::blue(ui).gamma_multiply(0.25));
            if ui.add(compute).clicked()
                && let Some(choices) = self.check()
            {
                answer = Some(Answer::Compute(choices));
            }
            if ui.button("Cancel").clicked() {
                answer = Some(Answer::Cancel);
            }
        });
        answer
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn step(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).strong());
}

fn problem(ui: &mut Ui, text: Option<&str>) {
    if let Some(text) = text {
        ui.colored_label(crate::red(ui), text);
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, problem_text: &mut Option<&'static str>) {
    ui.weak(label);
    if ui.add(TextEdit::singleline(text).desired_width(f32::INFINITY)).changed() {
        *problem_text = None;
    }
    ui.small(hint);
    problem(ui, *problem_text);
}

/// The series to compute, in the order of the index: variable by variable, then group.
pub fn series(table: &Table, choices: &Choices) -> Result<Vec<(String, Series)>, String> {
    let mut out = Vec::new();
    for variable in &choices.variables {
        let status = choices.use_nondetects.then(|| table.status_column(variable)).flatten();
        let selection = Selection {
            value_columns: vec![variable.clone()],
            group_column: choices.group.clone(),
            nd_flag_columns: status.into_iter().map(String::from).collect(),
            ..Selection::default()
        };
        for s in table.series(&selection).map_err(|e| e.0)? {
            let name = if s.point.is_empty() {
                s.parameter.clone()
            } else {
                format!("{} · {}", s.parameter, s.point)
            };
            out.push((name, s));
        }
    }
    Ok(out)
}

/// A computation in progress.
pub struct Job {
    pub name: String,
    pub done: Arc<AtomicUsize>,
    pub total: usize,
    pub cancel: Arc<AtomicBool>,
    pub finished: Receiver<Option<Results>>,
}

/// Starts computing; the window gets the results, or None when cancelled.
pub fn start(
    name: String,
    series: Vec<(String, Series)>,
    source: Source,
    choices: &Choices,
    ctx: Context,
) -> Job {
    let (sender, finished) = channel();
    let done = Arc::new(AtomicUsize::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let options = choices.options;
    let nondetects = if choices.use_nondetects {
        "from the D_ columns"
    } else {
        "ignored: every value counted as detected"
    };
    let info = vec![
        ("input", source.to_string()),
        ("confidence", format!("{}%", options.cc * 100.0)),
        ("bootstrap", format!("{} runs, seed {}", options.bootstrap.runs, options.bootstrap.seed)),
        ("nondetects", nondetects.to_string()),
        ("generated", openucl_report::utc_now()),
    ];
    let total = series.len();
    let (progress, stop) = (done.clone(), cancel.clone());
    std::thread::spawn(move || {
        let mut items = Vec::new();
        for (name, s) in series {
            if stop.load(Ordering::Relaxed) {
                let _ = sender.send(None);
                ctx.request_repaint();
                return;
            }
            // A fault in one series is reported there; the others still get their result.
            let outcome = catch_unwind(AssertUnwindSafe(|| ucl::report(&s, &source, options)))
                .unwrap_or_else(|_| Err("internal error while computing: please report it".into()));
            items.push(Item { name, outcome });
            progress.fetch_add(1, Ordering::Relaxed);
            ctx.request_repaint();
        }
        let results = Results { module: MODULE.into(), info, header: &ucl::HEADER, items, shown: 0 };
        let _ = sender.send(Some(results));
        ctx.request_repaint();
    });
    Job { name, done, total, cancel, finished }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openucl_data::Cell;

    fn table() -> Table {
        let row = |zn: f64, d: f64, zone: &str| {
            vec![Cell::Number(zn), Cell::Number(d), Cell::Text(zone.into()), Cell::Number(zn * 2.0)]
        };
        let mut rows: Vec<Vec<Cell>> = (0..12)
            .map(|i| {
                row(f64::from(i) + 1.0, if i % 4 == 0 { 0.0 } else { 1.0 }, if i < 6 { "A" } else { "B" })
            })
            .collect();
        rows[11][0] = Cell::Empty;
        Table { columns: vec!["Zn".into(), "D_Zn".into(), "Zone".into(), "Cu".into()], rows }
    }

    #[test]
    fn flag_columns_are_not_variables_and_their_nondetects_are_counted() {
        let found = variables(&table());
        let names: Vec<&str> = found.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Zn", "Cu"]);
        assert_eq!(found[0].values, 11);
        assert_eq!(found[0].nondetects, Some(("D_Zn".to_string(), 3)));
        assert_eq!(found[1].nondetects, None);
    }

    #[test]
    fn the_index_goes_variable_by_variable_then_group() {
        let choices = Choices {
            variables: vec!["Zn".into(), "Cu".into()],
            group: Some("Zone".into()),
            use_nondetects: true,
            options: UclOptions::default(),
        };
        let series = series(&table(), &choices).unwrap();
        let names: Vec<&str> = series.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Zn · A", "Zn · B", "Cu · A", "Cu · B"]);
        assert_eq!(series[0].1.observations.iter().filter(|o| o.nondetect).count(), 2);
        assert_eq!(series[2].1.observations.iter().filter(|o| o.nondetect).count(), 0);
    }

    #[test]
    fn the_background_job_returns_one_item_per_series_and_counts_them() {
        let choices = Choices {
            variables: vec!["Zn".into(), "Cu".into()],
            group: Some("Zone".into()),
            use_nondetects: true,
            options: UclOptions::default(),
        };
        let series = series(&table(), &choices).unwrap();
        let source = Source::of_bytes("test".into(), b"test");
        let job = start("UCL · test".into(), series, source, &choices, Context::default());
        let results = job.finished.recv().unwrap().expect("not cancelled");
        assert_eq!(results.items.len(), 4);
        assert_eq!(job.done.load(Ordering::Relaxed), job.total);
        assert_eq!(results.info[0], ("input", "test (sha256 9f86d081...)".to_string()));
    }

    #[test]
    fn options_accept_a_decimal_comma_and_refuse_nonsense() {
        let mut dialog = UclDialog::new(0, "t.xls", &table(), true, UclOptions::default());
        assert!(dialog.check().is_none(), "no variable ticked");
        dialog.chosen[0] = true;
        dialog.confidence = "0,9".into();
        assert_eq!(dialog.check().map(|c| c.options.cc), Some(0.9));
        for wrong in ["1", "0.3", "abc", ""] {
            dialog.confidence = wrong.into();
            assert!(dialog.check().is_none(), "{wrong}");
        }
        dialog.confidence = "0.95".into();
        dialog.runs = "50".into();
        assert!(dialog.check().is_none());
    }
}
