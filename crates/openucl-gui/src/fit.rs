//! The goodness of fit in the window: one document for every entry of ProUCL's menu. For each
//! series, how the three distributions fit under every treatment of the nondetects; a cell shows
//! its Q-Q plot and its tests.

use eframe::egui::*;
use openucl_core::gof::Conclusion;
use openucl_data::Series;
use openucl_report::Focus;
use openucl_report::gof::{self, DISTRIBUTIONS};
use openucl_report::graph::Nondetects;
use openucl_report::sheet::Section;

use crate::document::Results;
use crate::graphs::{Action, Entry, Graphs, background, export, graph, group};
use crate::results::{facts, head, summary, table};
use crate::{amber, blue, green, pale_blue, red};

#[derive(Clone)]
pub struct Fit {
    /// The Q-Q plots, with the distribution and the treatment of the nondetects chosen.
    pub graphs: Graphs,
    alpha: f64,
    /// Some of the series have nondetects.
    pub nondetects: bool,
    /// What is under the plot, and what it was computed from.
    computed: Option<(Key, Computed)>,
}

type Key = (usize, Nondetects, Focus, bool);

#[derive(Clone)]
struct Computed {
    /// For a single series, its treatments; empty for several groups together.
    matrix: Vec<(Nondetects, Result<[Cell; 3], String>)>,
    tests: Vec<Tests>,
}

/// The conclusion and the R of the plot, when they are defined.
type Cell = (Option<Conclusion>, Option<f64>);

/// The tests of the chosen cell on one series.
#[derive(Clone)]
struct Tests {
    heading: String,
    section: Result<Section, String>,
    /// On the censored plot.
    note: Option<String>,
}

impl Fit {
    /// `graphs`: the Q-Q plots of the same series as the results, in the same order.
    pub fn new(mut graphs: Graphs, alpha: f64, focus: Focus, nondetects: Nondetects, censored: bool) -> Self {
        let look = &mut graphs.look;
        look.distribution = if focus == Focus::All { Focus::Normal } else { focus };
        (look.nondetects, look.censored, look.tests) = (nondetects, censored, Some(alpha));
        let all = graphs.variables.iter().flat_map(|(_, groups)| groups);
        let nondetects = all.flat_map(|s| &s.observations).any(|o| o.nondetect);
        Self { graphs, alpha, nondetects, computed: None }
    }

    /// The results of an entry of the index: one series, or the groups of a variable.
    fn items(&self, entry: &Entry) -> std::ops::Range<usize> {
        let variable = entry.variable.unwrap_or(0);
        let first: usize = self.graphs.variables[..variable].iter().map(|(_, groups)| groups.len()).sum();
        match entry.group {
            Some(group) => first + group..first + group + 1,
            None => first..first + self.graphs.variables[variable].1.len(),
        }
    }

    /// Opens the entry with that result alone.
    fn open(&mut self, item: usize) {
        let own = |entry: &Entry| entry.variable.is_some() && self.items(entry) == (item..item + 1);
        if let Some(entry) = self.graphs.entries.iter().position(own) {
            self.graphs.shown = entry;
        }
    }

    fn compute(&mut self) {
        let look = &self.graphs.look;
        let (treatment, focus) = (look.nondetects, look.distribution);
        let key = (self.graphs.shown, treatment, focus, look.censored);
        if self.computed.as_ref().is_some_and(|(of, _)| *of == key) {
            return;
        }
        openucl_report::set_digits(self.graphs.digits);
        let entry = &self.graphs.entries[self.graphs.shown];
        let (variable, groups) = &self.graphs.variables[entry.variable.unwrap_or(0)];
        let shown: Vec<&Series> = match entry.group {
            Some(group) => vec![&groups[group]],
            None => groups.iter().collect(),
        };
        let matrix = match shown[..] {
            [s] => gof::treatments(s)
                .iter()
                .map(|&t| {
                    let cell = |c: gof::Cell| (c.conclusion, c.plot.map(|p| p.r));
                    (t, gof::cells(s, t, self.alpha).map(|cells| cells.map(cell)))
                })
                .collect(),
            _ => Vec::new(),
        };
        let tests = |s: &&Series| {
            let name =
                if s.point.is_empty() { variable.clone() } else { format!("{variable} · {}", s.point) };
            let values = treatment.values(&s.observations).unwrap_or_default();
            let values: Vec<f64> = values.into_iter().flatten().collect();
            let conclusion = gof::phrase(gof::conclusion(&values, self.alpha, focus));
            let heading = match self.nondetects {
                true => {
                    format!("{name} · {} · {}: {conclusion}", focus.label(), gof::label(treatment).0)
                }
                false => format!("{name} · {}: {conclusion}", focus.label()),
            };
            let counted = look.censored && treatment == Nondetects::Hidden;
            let note = if counted { gof::censored_note(s, focus) } else { None };
            let mut section = gof::tests(s, treatment, focus, self.alpha);
            for row in section.iter_mut().flat_map(|section| &mut section.rows) {
                // The heading says of which distribution.
                if let Some(test) = row.cells[0].strip_prefix("lognormal ") {
                    row.cells[0] = test.to_string();
                }
            }
            Tests { heading, section, note }
        };
        // More are too many for one plot as well, which says so.
        let tests = match shown.len() <= openucl_report::graph::most_series(self.graphs.kind) {
            true => shown.iter().map(tests).collect(),
            false => Vec::new(),
        };
        openucl_report::set_digits(6);
        // The headings have the conclusions; how to read the rows is written once.
        let mut tests: Vec<Tests> = tests;
        let last = tests.len().saturating_sub(1);
        for (i, tests) in tests.iter_mut().enumerate().filter(|_| last > 0) {
            if let Ok(section) = &mut tests.section {
                section.notes.drain(..if i < last { section.notes.len() } else { 1 });
            }
        }
        self.computed = Some((key, Computed { matrix, tests }));
    }
}

pub fn show(ui: &mut Ui, name: &str, saved: Option<&str>, results: &mut Results) -> Option<Action> {
    head(ui, name, saved, results);
    let Results { items, header, shown, view, fit, .. } = results;
    let fit = fit.as_mut()?;
    Panel::left("fit index").resizable(true).default_size(150.0).show(ui, |ui| {
        ui.weak("Results");
        if items.len() > 1 && ui.add(Button::selectable(shown.is_none(), "Summary")).clicked() {
            *shown = None;
        }
        // Without the graph of every variable together: they are different quantities.
        let entries = &fit.graphs.entries;
        let first = entries.iter().take_while(|e| e.variable.is_none()).count();
        let height = ui.spacing().interact_size.y;
        let rows = entries.len() - first;
        ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, height, rows, |ui, visible| {
            for i in visible.map(|i| i + first) {
                let entry = &fit.graphs.entries[i];
                let (variable, groups) = &fit.graphs.variables[entry.variable.unwrap_or(0)];
                let text = match entry.group {
                    Some(group) => format!("      {}", groups[group].point),
                    None if groups.len() > 1 => format!("{variable} · all groups"),
                    None => entry.title.clone(),
                };
                let failed = entry.group.is_some() || groups.len() == 1;
                let failed = failed && items.get(fit.items(entry).start).is_some_and(|i| i.outcome.is_err());
                let text = if failed { RichText::new(text).color(red(ui)) } else { RichText::new(text) };
                let chosen = shown.is_some() && fit.graphs.shown == i;
                let button = ui.add(Button::selectable(chosen, text).truncate());
                if button.on_hover_text(&entry.title).clicked() {
                    (fit.graphs.shown, *shown) = (i, Some(0));
                }
            }
        });
    });
    let mut action = None;
    if shown.is_some() || fit.nondetects {
        Panel::right("fit options").resizable(false).exact_size(230.0).show(ui, |ui| {
            if shown.is_some() {
                let frame = Frame::new().inner_margin(Margin { top: 6, ..Margin::ZERO });
                let bottom = Panel::bottom("fit export").show_separator_line(false).frame(frame);
                bottom.show(ui, |ui| action = export(ui));
            }
            // One column: a title and its choices are always together, one under the other.
            ui.spacing_mut().scroll = style::ScrollStyle::solid();
            let area = ScrollArea::vertical().auto_shrink([false, false]);
            area.show(ui, |ui| options(ui, fit, shown.is_some()));
        });
    }
    CentralPanel::default().show(ui, |ui| {
        if shown.is_none() {
            let first = gof::first_column(fit.graphs.look.nondetects);
            *shown = summary(ui, name, items, header, view, Some(first..first + 3));
            if let Some(item) = *shown {
                fit.open(item);
            }
            return;
        }
        fit.compute();
        let id = ("fit", name, fit.graphs.shown);
        ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            let entry = &fit.graphs.entries[fit.graphs.shown];
            ui.label(RichText::new(&entry.title).strong().size(16.0));
            let of = fit.items(entry);
            let alone = of.len() == 1;
            for item in items.get(of).into_iter().flatten() {
                match &item.outcome {
                    Err(problem) => {
                        let who = if alone { String::new() } else { format!("{}: ", item.name) };
                        ui.colored_label(red(ui), format!("{who}No result: {problem}"));
                        if alone {
                            return;
                        }
                    }
                    Ok(report) if alone => facts(ui, &report.sheet.key),
                    Ok(_) => {}
                }
            }
            let Some((_, computed)) = &fit.computed else { return };
            let look = &mut fit.graphs.look;
            if !computed.matrix.is_empty() {
                ui.add_space(4.0);
                if let Some(chosen) =
                    matrix(ui, &computed.matrix, (look.nondetects, look.distribution), fit.nondetects)
                {
                    (look.nondetects, look.distribution) = chosen;
                }
                ui.add_space(8.0);
            }
            let caution =
                gof::caution(look.nondetects).filter(|_| fit.nondetects && computed.matrix.len() != 1);
            graph(ui, &mut fit.graphs);
            for (i, tests) in computed.tests.iter().enumerate() {
                ui.strong(&tests.heading);
                match &tests.section {
                    Ok(section) => table(ui, section, (id, i)),
                    Err(problem) => {
                        ui.colored_label(red(ui), problem);
                    }
                }
                if let Some(note) = &tests.note {
                    ui.add(Label::new(note).wrap());
                }
                ui.add_space(6.0);
            }
            if let Some(caution) = caution {
                ui.add(Label::new(RichText::new(caution).color(amber(ui))).wrap());
            }
        });
    });
    action
}

/// How each distribution fits under each treatment; gives the cell clicked.
fn matrix(
    ui: &mut Ui,
    rows: &[(Nondetects, Result<[Cell; 3], String>)],
    chosen: (Nondetects, Focus),
    nondetects: bool,
) -> Option<(Nondetects, Focus)> {
    let mut clicked = None;
    let room = ui.available_width().clamp(openucl_report::graph::NARROWEST as f32, 900.0);
    let gap = 6.0;
    let first = (room * 0.25).clamp(158.0, 180.0);
    let cell = vec2((room - first - 3.0 * gap) / 3.0, 26.0);
    ui.spacing_mut().item_spacing = vec2(gap, 4.0);
    let place = |ui: &mut Ui, width: f32, content: &mut dyn FnMut(&mut Ui)| {
        let layout = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(vec2(width, cell.y), layout, |ui| {
            ui.set_min_size(vec2(width, cell.y));
            content(ui);
        });
    };
    ui.strong("Click a cell for its plot and tests");
    ui.horizontal(|ui| {
        let head = if nondetects { "Nondetects" } else { "" };
        place(ui, first, &mut |ui| drop(ui.weak(head)));
        for focus in DISTRIBUTIONS {
            place(ui, cell.x, &mut |ui| drop(ui.weak(focus.label())));
        }
    });
    for (treatment, cells) in rows {
        ui.horizontal(|ui| {
            let (name, what) = gof::label(*treatment);
            place(ui, first, &mut |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if nondetects {
                    ui.label(name);
                    ui.label(RichText::new(what).small().weak());
                } else {
                    ui.label("All values");
                }
            });
            for (i, focus) in DISTRIBUTIONS.into_iter().enumerate() {
                let (conclusion, r) = cells.as_ref().map_or((None, None), |cells| cells[i]);
                // The sign, drawn here: not every font has it.
                const CHECK: [[f32; 2]; 3] = [[0.0, 4.5], [3.0, 8.0], [9.0, 0.5]];
                const CROSS: [[[f32; 2]; 2]; 2] = [[[1.0, 1.0], [8.0, 8.0]], [[8.0, 1.0], [1.0, 8.0]]];
                let sign: &[&[[f32; 2]]] = match conclusion {
                    Some(Conclusion::Pass) => &[&CHECK],
                    Some(Conclusion::Fail) => &[&CROSS[0], &CROSS[1]],
                    _ => &[],
                };
                let (text, color) = match conclusion {
                    Some(Conclusion::Pass) => ("     Fits", green(ui)),
                    Some(Conclusion::Approximate) => ("≈ Approximately", amber(ui)),
                    Some(Conclusion::Fail) => ("     Does not fit", red(ui)),
                    None => ("not defined", ui.visuals().weak_text_color()),
                };
                let r = r.map(|r| format!("R {r:.3}"));
                let mut button = Button::new(RichText::new(text).color(color)).min_size(cell);
                if let Some(r) = r.as_ref().filter(|_| cell.x > 165.0) {
                    button = button.right_text(RichText::new(r).weak());
                } else {
                    button = button.right_text("");
                }
                // Without nondetects every treatment is the same.
                button = match chosen.1 == focus && (rows.len() == 1 || chosen.0 == *treatment) {
                    true => button.fill(pale_blue(ui)).stroke(Stroke::new(1.5, blue(ui))),
                    false => button
                        .fill(ui.visuals().panel_fill)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke),
                };
                let response = ui.add_enabled(conclusion.is_some(), button);
                let corner = response.rect.left_center() + vec2(ui.spacing().button_padding.x + 1.0, -4.5);
                for line in sign {
                    let points = line.iter().map(|[x, y]| corner + vec2(*x, *y)).collect();
                    ui.painter().line(points, Stroke::new(1.6, color));
                }
                let why = match cells {
                    Err(problem) => problem.as_str(),
                    Ok(_) => "This distribution needs positive values: some of these are 0 or below.",
                };
                let response = response.on_disabled_hover_text(why);
                let hover = format!("{} · {name}, {}", focus.label(), r.unwrap_or_default());
                if response.on_hover_text(hover).clicked() {
                    clicked = Some((*treatment, focus));
                }
            }
        });
    }
    ui.reset_style();
    clicked
}

/// `plot`: with the choices of the plot, not only of the summary.
fn options(ui: &mut Ui, fit: &mut Fit, plot: bool) {
    let look = &mut fit.graphs.look;
    if plot {
        group(ui, "Distribution", |ui| {
            for focus in DISTRIBUTIONS {
                ui.radio_value(&mut look.distribution, focus, focus.label());
            }
        });
    }
    if fit.nondetects {
        group(ui, "Nondetects", |ui| {
            for treatment in gof::TREATMENTS {
                let (name, what) = gof::label(treatment);
                let text = match treatment {
                    Nondetects::Hidden => format!("{name} ({what})"),
                    _ => name.to_string(),
                };
                ui.radio_value(&mut look.nondetects, treatment, text);
            }
        });
    }
    if !plot {
        return;
    }
    let detects = look.nondetects == Nondetects::Hidden;
    let counted = look.censored && detects && fit.nondetects;
    if fit.nondetects {
        group(ui, "Quantiles", |ui| {
            if ui.radio(!counted, "Among the values shown").clicked() {
                look.censored = false;
            }
            let count = RadioButton::new(counted, "Counting the nondetects");
            if ui.add_enabled(detects, count).clicked() {
                look.censored = true;
            }
            let text = match detects {
                true => "The second is ProUCL's \"Using Censored Plot\".",
                false => "Only for the detects: here the nondetects are already in the plot.",
            };
            ui.add(Label::new(RichText::new(text).small().weak()).wrap());
        });
    }
    group(ui, "Show", |ui| {
        ui.checkbox(&mut look.line, "Best fit line");
        ui.add_enabled(!counted, Checkbox::new(&mut look.band, "95% band"));
    });
    background(ui, &mut fit.graphs.dark);
}
