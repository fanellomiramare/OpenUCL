//! A module's results in the window: the index of the results on the left, the chosen one on
//! the right, in the order the workbook uses (trace, key results, why, sections).

use eframe::egui::*;
use openucl_report::sheet::{Section, Sheet, Tone};

use crate::document::Results;
use crate::{amber, blue, green, pale_amber, pale_blue, pale_green, pale_red, red, title};

/// Width of a key result card.
const CARD: f32 = 180.0;

pub fn show(ui: &mut Ui, name: &str, saved: Option<&str>, results: &mut Results) {
    title(ui, name);
    let trace: Vec<String> = results.info.iter().map(|(key, value)| format!("{key}: {value}")).collect();
    ui.weak(trace.join("   ·   "));
    ui.weak(saved.unwrap_or("Not saved yet: File → Save As writes .xlsx or .txt"));
    ui.add_space(4.0);
    Panel::left("results index").resizable(true).default_size(190.0).show(ui, |ui| {
        ui.weak("Results");
        ScrollArea::vertical().id_salt("index").auto_shrink([false, false]).show(ui, |ui| {
            for (i, item) in results.items.iter().enumerate() {
                let text = match &item.outcome {
                    Ok(_) => RichText::new(&item.name),
                    Err(_) => RichText::new(&item.name).color(red(ui)),
                };
                let label = ui.add(Button::selectable(results.shown == i, text).truncate());
                let label = match &item.outcome {
                    Ok(_) => label.on_hover_text(&item.name),
                    Err(problem) => label.on_hover_text(format!("{}: no result: {problem}", item.name)),
                };
                if label.clicked() {
                    results.shown = i;
                }
            }
        });
    });
    CentralPanel::default().show(ui, |ui| {
        ScrollArea::vertical().id_salt(("result", name, results.shown)).auto_shrink([false, false]).show(
            ui,
            |ui| {
                let Some(item) = results.items.get(results.shown) else { return };
                ui.label(RichText::new(&item.name).strong().size(16.0));
                match &item.outcome {
                    Err(problem) => {
                        ui.colored_label(red(ui), format!("No result: {problem}"));
                    }
                    Ok(report) => {
                        sheet(ui, &report.sheet, (name, results.shown));
                        for warning in &report.warnings {
                            ui.colored_label(red(ui), format!("Warning: {warning}"));
                        }
                    }
                }
            },
        );
    });
}

/// `item`: the document and the result, so that each section keeps its own open state.
fn sheet(ui: &mut Ui, sheet: &Sheet, item: (&str, usize)) {
    for (key, value) in sheet.header.iter().filter(|(key, _)| *key != "input") {
        ui.weak(format!("{key}: {value}"));
    }
    ui.add_space(6.0);
    // As many cards per row as fit: a row wider than the panel would also widen the text below.
    let per_row = ((ui.available_width() + 8.0) / (CARD + 28.0)).floor().max(1.0) as usize;
    for row in sheet.key.chunks(per_row) {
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
                    ui.set_width(CARD);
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
    for (i, section) in sheet.sections.iter().enumerate() {
        let name = capitalized(&section.name);
        let open = section.name.starts_with("goodness of fit");
        CollapsingHeader::new(RichText::new(name).strong().color(green(ui)))
            .id_salt((item, i))
            .default_open(open)
            .show(ui, |ui| table(ui, section, (item, i)));
    }
}

fn table(ui: &mut Ui, section: &Section, id: impl std::hash::Hash + std::fmt::Debug) {
    if !section.columns.is_empty() {
        Grid::new(id).striped(true).spacing([20.0, 4.0]).show(ui, |ui| {
            for column in &section.columns {
                ui.label(RichText::new(*column).strong());
            }
            ui.end_row();
            for row in &section.rows {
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
    for note in &section.notes {
        ui.label(RichText::new(format!("Note: {note}")).weak().italics());
    }
    ui.add_space(4.0);
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
