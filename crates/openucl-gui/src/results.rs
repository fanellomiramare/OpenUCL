//! A module's results in the window: the index of the results on the left, the chosen one on
//! the right, in the order the workbook uses (trace, key results, why, sections).

use eframe::egui::*;
use egui_extras::{Column, TableBuilder};
use openucl_report::sheet::{Fact, Section, Sheet, Tone};

use crate::document::{Item, Results};
use crate::{amber, blue, green, pale_amber, pale_blue, pale_green, pale_red, red, title};

/// Width of a key result card.
const CARD: f32 = 180.0;

/// How the summary is looked at; the results themselves do not change.
#[derive(Clone, Default)]
pub struct View {
    filter: String,
    only: Only,
    /// Column of the summary, and whether from the largest.
    sort: Option<(usize, bool)>,
    /// The items to show, in order; None after a change.
    rows: Option<Vec<usize>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Only {
    #[default]
    All,
    Warnings,
    Failed,
}

impl Only {
    fn takes(self, item: &Item) -> bool {
        match self {
            Only::All => true,
            Only::Warnings => item.outcome.is_ok() && !note(item).is_empty(),
            Only::Failed => item.outcome.is_err(),
        }
    }
}

/// The names of a result, and what is looked at first; the warnings come next, in sight, then
/// the other columns in the order of the workbook.
const FIRST: [&str; 5] = ["point", "parameter", "comparison", "recommended_ucl", "recommended_method"];

/// A cell of the summary; a result that failed has only its names and counts.
fn cell(item: &Item, column: usize) -> &str {
    let cells = item.outcome.as_ref().map_or(&item.identification, |report| &report.cells);
    cells.get(column).map_or("", String::as_str)
}

/// The warnings of a result, or why there is none.
fn note(item: &Item) -> String {
    match &item.outcome {
        Ok(report) => {
            let all = report.sheet.warning.iter().chain(&report.warnings);
            all.map(String::as_str).collect::<Vec<_>>().join("; ")
        }
        Err(problem) => format!("no result: {problem}"),
    }
}

impl View {
    /// The items that pass the filter, sorted: numbers by value, before the texts; blanks last.
    fn rows(&mut self, items: &[Item]) -> &[usize] {
        let (filter, only, sort) = (self.filter.trim().to_lowercase(), self.only, self.sort);
        self.rows.get_or_insert_with(|| {
            let mut rows: Vec<usize> = (0..items.len())
                .filter(|&i| only.takes(&items[i]) && items[i].name.to_lowercase().contains(&filter))
                .collect();
            if let Some((column, descending)) = sort {
                let number = |text: &str| text.trim_start_matches('<').parse::<f64>().ok();
                rows.sort_by(|a, b| {
                    let (a, b) = (cell(&items[*a], column), cell(&items[*b], column));
                    let order = match (number(a), number(b)) {
                        _ if a.is_empty() || b.is_empty() => return a.is_empty().cmp(&b.is_empty()),
                        (Some(x), Some(y)) => x.total_cmp(&y),
                        (x, y) => y.is_some().cmp(&x.is_some()).then_with(|| a.cmp(b)),
                    };
                    if descending { order.reverse() } else { order }
                });
            }
            rows
        })
    }
}

/// The name of the document, what it was computed from and where it is saved.
pub fn head(ui: &mut Ui, name: &str, saved: Option<&str>, results: &Results) {
    title(ui, name);
    let trace: Vec<String> = results.info.iter().map(|(key, value)| format!("{key}: {value}")).collect();
    ui.weak(trace.join("   ·   "));
    ui.weak(saved.unwrap_or("Not saved yet: File → Save As writes .xlsx or .txt"));
    ui.add_space(4.0);
}

pub fn show(ui: &mut Ui, name: &str, saved: Option<&str>, results: &mut Results) {
    head(ui, name, saved, results);
    let Results { items, header, shown, view, .. } = results;
    Panel::left("results index").resizable(true).default_size(190.0).show(ui, |ui| {
        ui.weak("Results");
        if items.len() > 1 && ui.add(Button::selectable(shown.is_none(), "Summary")).clicked() {
            *shown = None;
        }
        let rows = view.rows(items);
        let height = ui.spacing().interact_size.y;
        ScrollArea::vertical().id_salt("index").auto_shrink([false, false]).show_rows(
            ui,
            height,
            rows.len(),
            |ui, visible| {
                for &i in &rows[visible] {
                    let item = &items[i];
                    let text = match &item.outcome {
                        Ok(_) => RichText::new(&item.name),
                        Err(_) => RichText::new(&item.name).color(red(ui)),
                    };
                    let label = ui.add(Button::selectable(*shown == Some(i), text).truncate());
                    let label = match &item.outcome {
                        Ok(_) => label.on_hover_text(&item.name),
                        Err(problem) => label.on_hover_text(format!("{}: no result: {problem}", item.name)),
                    };
                    if label.clicked() {
                        *shown = Some(i);
                    }
                }
            },
        );
    });
    CentralPanel::default().show(ui, |ui| {
        let Some(shown) = *shown else {
            *shown = summary(ui, name, items, header, view, None);
            return;
        };
        ScrollArea::vertical().id_salt(("result", name, shown)).auto_shrink([false, false]).show(ui, |ui| {
            let Some(item) = items.get(shown) else { return };
            ui.label(RichText::new(&item.name).strong().size(16.0));
            match &item.outcome {
                Err(problem) => {
                    ui.colored_label(red(ui), format!("No result: {problem}"));
                }
                Ok(report) => {
                    sheet(ui, &report.sheet, (name, shown));
                    for warning in &report.warnings {
                        ui.colored_label(red(ui), format!("Warning: {warning}"));
                    }
                }
            }
        });
    });
}

/// Draws the small graph of an item.
pub type Draw<'a> = dyn Fn(&mut Ui, usize) + 'a;

/// What the summary shows after the names: these columns, before the counts, and a small graph
/// with its title.
pub struct Extra<'a> {
    /// With a title of their own, or the one of the workbook.
    pub columns: Vec<(usize, Option<&'a str>)>,
    pub graph: Option<(&'a str, &'a Draw<'a>)>,
}

#[derive(Clone, Copy)]
enum Shown<'a> {
    Cell(usize),
    Graph(&'a str, &'a Draw<'a>),
    Notes,
}

/// One row per result, to filter and sort; gives the one to open. `extra`: None for all the columns.
pub fn summary(
    ui: &mut Ui,
    name: &str,
    items: &[Item],
    header: &[&str],
    view: &mut View,
    extra: Option<Extra>,
) -> Option<usize> {
    let mut open = None;
    let before = (view.filter.clone(), view.only, view.sort);
    ui.horizontal(|ui| {
        ui.add(TextEdit::singleline(&mut view.filter).hint_text("Filter by name").desired_width(220.0));
        for (only, text) in
            [(Only::All, "All"), (Only::Warnings, "With warnings"), (Only::Failed, "No result")]
        {
            let count = items.iter().filter(|item| only.takes(item)).count();
            if ui.add(Button::selectable(view.only == only, format!("{text} {count}"))).clicked() {
                view.only = only;
            }
        }
    });
    ui.weak("Click a row to open its sheet, or the head of a column to sort by it.");
    ui.add_space(4.0);
    // None: the warnings, in sight beside the main columns, when there are any.
    let notes = items.iter().any(|item| !note(item).is_empty()).then_some(Shown::Notes);
    let first = FIRST.iter().filter_map(|f| header.iter().position(|h| h == f));
    // After the chosen ones the counts, which every header has in the same place.
    let (only, graph, all) =
        extra.map_or((vec![], None, 0..header.len()), |extra| (extra.columns, extra.graph, 2..5));
    let heading = |column: usize| match only.iter().find(|(c, _)| *c == column) {
        Some((_, Some(title))) => title.to_string(),
        _ => header[column].replace('_', " "),
    };
    let others = all.filter(|c| !FIRST.contains(&header[*c]) && !only.iter().any(|(own, _)| own == c));
    let graph = graph.map(|(title, draw)| Shown::Graph(title, draw));
    let columns: Vec<Shown> = (first.map(Shown::Cell).chain(graph))
        .chain(only.iter().map(|(c, _)| Shown::Cell(*c)))
        .chain(notes)
        .chain(others.map(Shown::Cell))
        .collect();
    let rows = view.rows(items).to_vec();
    let mut sort = view.sort;
    ScrollArea::horizontal().id_salt(("summary", name)).show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .id_salt(("summary rows", name))
            .striped(true)
            .resizable(true)
            .sense(Sense::click());
        for column in &columns {
            let column = match *column {
                Shown::Cell(column) => column,
                other => {
                    let width = if let Shown::Notes = other { 220.0 } else { 120.0 };
                    builder = builder.column(Column::initial(width).at_least(80.0).clip(true));
                    continue;
                }
            };
            let cells = items.iter().take(100).map(|item| cell(item, column).chars().count());
            let chars = cells.chain([heading(column).chars().count() + 2]).max().unwrap_or(0);
            let width = (chars as f32 * 7.5 + 16.0).clamp(44.0, 260.0);
            builder = builder.column(Column::initial(width).at_least(36.0).clip(true));
        }
        builder
            .header(24.0, |mut head| {
                for column in &columns {
                    let column = match *column {
                        Shown::Cell(column) => column,
                        other => {
                            let text = if let Shown::Graph(title, _) = other {
                                title
                            } else {
                                "warnings or problem"
                            };
                            head.col(|ui| drop(ui.strong(text)));
                            continue;
                        }
                    };
                    let mut text = heading(column);
                    match sort {
                        Some((c, false)) if c == column => text += " ↑",
                        Some((c, true)) if c == column => text += " ↓",
                        _ => {}
                    }
                    let (_, response) = head.col(|ui| {
                        ui.add(Label::new(RichText::new(text).strong()).truncate().selectable(false));
                    });
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        // First from the smallest, then from the largest, then as computed.
                        sort = match sort {
                            Some((c, false)) if c == column => Some((column, true)),
                            Some((c, true)) if c == column => None,
                            _ => Some((column, false)),
                        };
                    }
                }
            })
            .body(|body| {
                body.rows(22.0, rows.len(), |mut row| {
                    let index = rows[row.index()];
                    let item = &items[index];
                    for column in &columns {
                        if let Shown::Graph(_, draw) = *column {
                            row.col(|ui| draw(ui, index));
                            continue;
                        }
                        let Shown::Cell(column) = *column else {
                            row.col(|ui| {
                                let color = if item.outcome.is_err() { red(ui) } else { amber(ui) };
                                let note = note(item);
                                let text = RichText::new(&note).color(color);
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    let label = ui.add(Label::new(text).truncate().selectable(false));
                                    label.on_hover_text(note);
                                });
                            });
                            continue;
                        };
                        row.col(|ui| {
                            let shown = cell(item, column);
                            let mut text = RichText::new(shown);
                            if header[column] == "recommended_ucl" {
                                text = text.color(blue(ui)).strong();
                            }
                            text = match shown {
                                crate::analysis::NO_SUGGESTION => text.color(amber(ui)),
                                "increasing" => RichText::new("▲ increasing").color(red(ui)),
                                "decreasing" => RichText::new("▼ decreasing").color(green(ui)),
                                "fits" => text.color(green(ui)),
                                "approximately" => text.color(amber(ui)),
                                "does not fit" => text.color(red(ui)),
                                _ => text,
                            };
                            // Names stay on the left even when they look like numbers.
                            let name = ["point", "parameter", "comparison"].contains(&header[column]);
                            let align = match shown.parse::<f64>() {
                                Ok(_) if !name => Align::Max,
                                _ => Align::Min,
                            };
                            let layout = Layout::left_to_right(Align::Center)
                                .with_main_align(align)
                                .with_main_justify(true);
                            ui.with_layout(layout, |ui| {
                                ui.add(Label::new(text).truncate().selectable(false))
                            });
                        });
                    }
                    if row.response().on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        open = Some(index);
                    }
                });
            });
    });
    if rows.is_empty() {
        ui.weak("No result matches the filter.");
    }
    view.sort = sort;
    if (view.filter.clone(), view.only, view.sort) != before {
        view.rows = None;
    }
    open
}

/// `item`: the document and the result, so that each section keeps its own open state.
fn sheet(ui: &mut Ui, sheet: &Sheet, item: (&str, usize)) {
    for (key, value) in sheet.header.iter().filter(|(key, _)| *key != "input") {
        ui.weak(format!("{key}: {value}"));
    }
    ui.add_space(6.0);
    facts(ui, &sheet.key);
    if let Some(warning) = &sheet.warning {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(warning).color(red(ui))).wrap());
    }
    if let Some(notice) = &sheet.notice {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(notice).color(amber(ui))).wrap());
    }
    if let Some(why) = &sheet.why {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.weak("Why:");
            ui.label(why);
        });
    }
    ui.add_space(6.0);
    sections(ui, &sheet.sections, item, |name| {
        name.starts_with("goodness of fit") || name.ends_with("-sample tests")
    });
}

/// The tables, closed but for the ones that `open` names.
pub fn sections(
    ui: &mut Ui,
    all: &[Section],
    item: impl std::hash::Hash + std::fmt::Debug + Copy,
    open: impl Fn(&str) -> bool,
) {
    for (i, section) in all.iter().enumerate() {
        let name = capitalized(&section.name);
        let open = open(&section.name);
        CollapsingHeader::new(RichText::new(name).strong().color(green(ui)))
            .id_salt((item, i))
            .default_open(open)
            .show(ui, |ui| table(ui, section, (item, i)));
    }
}

/// The key results, as cards.
pub fn facts(ui: &mut Ui, key: &[Fact]) {
    // As many cards per row as fit: a row wider than the panel would also widen the text below.
    let fit = |card: f32| ((ui.available_width() + 8.0) / (card + 28.0)).floor().max(1.0) as usize;
    // Three stay together, a little narrower, rather than one alone under two.
    let card = if key.len() == 3 && fit(CARD) == 2 && fit(145.0) >= 3 {
        ((ui.available_width() + 8.0) / 3.0 - 28.5).floor()
    } else {
        CARD
    };
    let per_row = fit(card);
    // Four in two rows of two, rather than one alone under three.
    let per_row = if (per_row, key.len()) == (3, 4) { 2 } else { per_row };
    for row in key.chunks(per_row) {
        ui.horizontal(|ui| {
            for fact in row {
                let (fill, color) = match fact.tone {
                    Tone::Suggested => (pale_blue(ui), Some(blue(ui))),
                    Tone::Failed => (pale_red(ui), Some(red(ui))),
                    Tone::Passed => (pale_green(ui), Some(green(ui))),
                    Tone::Notice => (pale_amber(ui), Some(amber(ui))),
                    Tone::Plain => (ui.visuals().faint_bg_color, None),
                };
                Frame::new().fill(fill).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
                    ui.set_width(card);
                    ui.vertical(|ui| {
                        let paint = |text: RichText| match color {
                            Some(c) => text.color(c),
                            None => text,
                        };
                        ui.label(paint(RichText::new(&fact.label).small()));
                        ui.label(paint(RichText::new(&fact.value).strong().size(17.0)));
                        ui.label(paint(RichText::new(&fact.detail).small()));
                    });
                });
            }
        });
    }
}

/// More rows would slow the window down.
const MOST_ROWS: usize = 500;

pub fn table(ui: &mut Ui, section: &Section, id: impl std::hash::Hash + std::fmt::Debug) {
    if !section.columns.is_empty() {
        Grid::new(id).striped(true).spacing([20.0, 4.0]).show(ui, |ui| {
            for column in &section.columns {
                ui.label(RichText::new(*column).strong());
            }
            ui.end_row();
            for row in section.rows.iter().take(MOST_ROWS) {
                for (i, cell) in row.cells.iter().enumerate() {
                    let mut text = RichText::new(cell);
                    if row.highlighted {
                        text = text.color(blue(ui)).strong().background_color(pale_blue(ui));
                    } else if cell == "pass" {
                        text = text.color(green(ui));
                    } else if cell == "fail" {
                        text = text.color(red(ui));
                    }
                    // Numbers line up on the right, the names of the rows on the left.
                    if i > 0 && cell.parse::<f64>().is_ok() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(text));
                    } else {
                        ui.label(text);
                    }
                }
                ui.end_row();
            }
        });
    }
    if section.rows.len() > MOST_ROWS {
        ui.label(format!(
            "The first {MOST_ROWS} of {} rows: the saved file has them all.",
            section.rows.len()
        ));
    }
    for note in &section.notes {
        ui.label(RichText::new(format!("Note: {note}")).weak().italics());
    }
    ui.add_space(4.0);
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
