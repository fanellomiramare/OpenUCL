//! OpenUCL window: the open documents on the left, the selected one as a grid, the event
//! log at the bottom. Statistics come in later stages, from openucl-core and openucl-report.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;

use std::path::{Path, PathBuf};

use eframe::egui::*;
use egui_extras::{Column, TableBuilder};
use openucl_data::{Cell, Table, TableOptions};

use document::{Document, base_name, display, unique_name};

/// The light shade or the dark one, after the theme in use.
fn shade(ui: &Ui, light: [u8; 3], dark: [u8; 3]) -> Color32 {
    let [r, g, b] = if ui.visuals().dark_mode { dark } else { light };
    Color32::from_rgb(r, g, b)
}
fn green(ui: &Ui) -> Color32 {
    shade(ui, [0x1b, 0x6e, 0x53], [0x5c, 0xcf, 0x9f])
}
fn red(ui: &Ui) -> Color32 {
    shade(ui, [0xb0, 0x20, 0x20], [0xff, 0x70, 0x70])
}
/// Menus that are always there; their commands arrive in the next stages.
const LATER_MENUS: [&str; 5] =
    ["Stats/Sample Sizes", "Graphs", "Statistical Tests", "Upper Limits/BTVs", "UCLs/EPCs"];

struct Entry {
    time: String,
    error: bool,
    text: String,
}

/// A question that waits for the user before anything else happens.
enum Dialog {
    /// The worksheets with data, and which ones to open.
    Sheets {
        path: PathBuf,
        sheets: Vec<(String, Table)>,
        chosen: Vec<bool>,
    },
    Rename {
        index: usize,
        name: String,
    },
    Unsaved {
        indices: Vec<usize>,
        exit: bool,
    },
    Error {
        title: String,
        text: String,
    },
    About,
}

#[derive(Default)]
struct App {
    documents: Vec<Document>,
    selected: Option<usize>,
    log: Vec<Entry>,
    dialog: Option<Dialog>,
    /// Files waiting to be opened, one at a time, so that each can ask its question.
    queue: std::collections::VecDeque<PathBuf>,
    /// Set once the user agreed to exit with unsaved documents.
    exiting: bool,
}

impl App {
    fn log(&mut self, error: bool, text: impl Into<String>) {
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        self.log.push(Entry { time, error, text: text.into() });
    }

    fn fail(&mut self, title: &str, text: String) {
        self.log(true, format!("{title}: {}", text.replace("\n\n", " ")));
        self.dialog = Some(Dialog::Error { title: title.into(), text });
    }

    fn choose_and_open(&mut self) {
        let files = rfd::FileDialog::new()
            .add_filter("Data files", &["xls", "xlsx", "xlsm", "csv", "txt"])
            .add_filter("All files", &["*"])
            .pick_files();
        self.queue.extend(files.unwrap_or_default());
    }

    /// A workbook with several worksheets with data asks which ones to open; empty ones are
    /// left out.
    fn open(&mut self, path: PathBuf) {
        let names = match Table::sheet_names(&path) {
            Ok(names) => names,
            // Such as ProUCL's grid XML saved with an .xlsx extension.
            Err(e) => {
                let text =
                    format!("It is not a valid Excel workbook, whatever its extension says.\n\n{}", e.0);
                return self.fail("Cannot open the file", text);
            }
        };
        if names.is_empty() {
            return match Table::read(&path, &TableOptions::default()) {
                Ok(table) => self.add(&path, None, table),
                Err(e) => self.fail("Cannot open the file", e.0),
            };
        }
        // shortcut: the workbook is opened once per sheet; fine for the sizes ProUCL handles.
        let mut sheets = Vec::new();
        for (index, name) in names.into_iter().enumerate() {
            match Table::read_sheet(&path, index) {
                Ok(table) if table.columns.is_empty() => {}
                Ok(table) => sheets.push((name, table)),
                Err(e) => self.log(true, format!("Worksheet {name} not read: {e}")),
            }
        }
        match sheets.len() {
            0 => self.fail("No data", format!("{} has no worksheet with data.", base_name(&path, None))),
            1 => {
                let (_, table) = sheets.remove(0);
                self.add(&path, None, table);
            }
            n => self.dialog = Some(Dialog::Sheets { path, sheets, chosen: vec![true; n] }),
        }
    }

    fn add(&mut self, path: &Path, sheet: Option<String>, table: Table) {
        if let Some(index) = self.documents.iter().position(|d| d.is_source(path, sheet.as_deref())) {
            self.selected = Some(index);
            self.log(false, format!("{} is already open", self.documents[index].name));
            return;
        }
        let taken = self.documents.iter().map(|d| d.name.as_str());
        let name = unique_name(&base_name(path, sheet.as_deref()), taken);
        if table.rows.is_empty() {
            self.fail("No data", format!("{name} has no rows of data under the header."));
        }
        self.log(false, format!("{name} opened: {}, from {}", size(&table), path.display()));
        self.documents.push(Document { name, path: Some(path.to_path_buf()), sheet, table, modified: false });
        self.selected = Some(self.documents.len() - 1);
    }

    fn save(&mut self, index: usize) {
        let document = &self.documents[index];
        match &document.path {
            Some(path) if document.can_save_in_place() => {
                let path = path.clone();
                self.write(index, path);
            }
            _ => self.save_as(index),
        }
    }

    fn save_as(&mut self, index: usize) {
        let document = &self.documents[index];
        let stem = document.name.split(" [").next().unwrap_or(&document.name);
        let stem =
            Path::new(stem).file_stem().map_or_else(|| stem.to_string(), |s| s.to_string_lossy().into());
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Excel workbook (.xlsx)", &["xlsx"])
            .add_filter("CSV, comma-separated (.csv)", &["csv"])
            .set_file_name(format!("{stem}.xlsx"));
        if let Some(folder) = document.path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(path) = dialog.save_file() {
            self.write(index, path);
        }
    }

    fn write(&mut self, index: usize, path: PathBuf) {
        let document = &self.documents[index];
        if let Err(e) = document::save(&document.table, document.sheet.as_deref(), &path) {
            return self.fail("Not saved", e);
        }
        let others = self.documents.iter().enumerate().filter(|(i, _)| *i != index);
        let name = unique_name(&base_name(&path, None), others.map(|(_, d)| d.name.as_str()));
        let document = &mut self.documents[index];
        document.name = name;
        document.path = Some(path.clone());
        document.sheet = None;
        document.modified = false;
        self.log(false, format!("Saved {}", path.display()));
    }

    fn duplicate(&mut self, index: usize) {
        let source = &self.documents[index];
        let wanted = format!("{} copy", source.name);
        let name = unique_name(&wanted, self.documents.iter().map(|d| d.name.as_str()));
        let table = source.table.clone();
        let sheet = source.sheet.clone();
        self.log(false, format!("{name} created (not saved yet)"));
        self.documents.push(Document { name, path: None, sheet, table, modified: true });
        self.selected = Some(self.documents.len() - 1);
    }

    /// Closes at once what is saved; asks about the rest.
    fn close(&mut self, indices: Vec<usize>) {
        let unsaved: Vec<usize> = indices.iter().copied().filter(|&i| self.documents[i].modified).collect();
        if unsaved.is_empty() {
            self.discard(indices);
        } else {
            self.dialog = Some(Dialog::Unsaved { indices, exit: false });
        }
    }

    fn discard(&mut self, mut indices: Vec<usize>) {
        indices.sort_unstable();
        for &i in indices.iter().rev() {
            let document = self.documents.remove(i);
            self.log(false, format!("{} closed", document.name));
        }
        self.selected = if self.documents.is_empty() {
            None
        } else {
            Some(self.selected.unwrap_or(0).min(self.documents.len() - 1))
        };
    }

    fn show_in_folder(&mut self, path: &Path) {
        let shown = if cfg!(windows) {
            std::process::Command::new("explorer").arg("/select,").arg(path).spawn()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg("-R").arg(path).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn()
        };
        if let Err(e) = shown {
            self.fail("Cannot show the folder", e.to_string());
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        let pressed =
            |modifiers, key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)));
        let open = pressed(Modifiers::COMMAND, Key::O);
        // Before Ctrl+S, which would take it.
        let save_as = pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save = pressed(Modifiers::COMMAND, Key::S);
        let close = pressed(Modifiers::COMMAND, Key::W);
        if open {
            self.choose_and_open();
        }
        if let Some(i) = self.selected {
            if save_as {
                self.save_as(i);
            } else if save {
                self.save(i);
            } else if close {
                self.close(vec![i]);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        self.queue.extend(dropped);
    }

    fn menus(&mut self, ui: &mut Ui) {
        let selected = self.selected;
        MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.add(Button::new("Open…").shortcut_text("Ctrl+O")).clicked() {
                    self.choose_and_open();
                }
                ui.separator();
                if ui.add_enabled(selected.is_some(), Button::new("Save").shortcut_text("Ctrl+S")).clicked() {
                    self.save(selected.unwrap_or_default());
                }
                let save_as = Button::new("Save As…").shortcut_text("Ctrl+Shift+S");
                if ui.add_enabled(selected.is_some(), save_as).clicked() {
                    self.save_as(selected.unwrap_or_default());
                }
                ui.separator();
                if ui.add_enabled(selected.is_some(), Button::new("Close").shortcut_text("Ctrl+W")).clicked()
                {
                    self.close(vec![selected.unwrap_or_default()]);
                }
                if ui.add_enabled(!self.documents.is_empty(), Button::new("Close All")).clicked() {
                    self.close((0..self.documents.len()).collect());
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                ui.add_enabled(false, Button::new("Editing the grid comes in stage G5"));
                ui.separator();
                ui.menu_button("Configure Display", |ui| {
                    ui.weak("Theme");
                    let mut theme = ui.ctx().options(|o| o.theme_preference);
                    let before = theme;
                    ui.radio_value(&mut theme, ThemePreference::System, "Same as the system");
                    ui.radio_value(&mut theme, ThemePreference::Light, "Light");
                    ui.radio_value(&mut theme, ThemePreference::Dark, "Dark");
                    if theme != before {
                        ui.ctx().set_theme(theme);
                    }
                });
            });
            for title in LATER_MENUS {
                ui.menu_button(title, |ui| {
                    ui.add_enabled(false, Button::new("Coming in the next stages (G2, G3)"));
                });
            }
            ui.menu_button("Windows", |ui| {
                if self.documents.is_empty() {
                    ui.add_enabled(false, Button::new("No open documents"));
                }
                for (i, document) in self.documents.iter().enumerate() {
                    if ui.radio(self.selected == Some(i), &document.name).clicked() {
                        self.selected = Some(i);
                    }
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About OpenUCL").clicked() {
                    self.dialog = Some(Dialog::About);
                }
            });
        });
    }

    fn documents_panel(&mut self, ui: &mut Ui) {
        title(ui, "Documents");
        if self.documents.is_empty() {
            ui.weak("Open a file from the File menu, or drop files here.");
        }
        let mut action = None;
        let count = self.documents.len();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, document) in self.documents.iter().enumerate() {
                ui.horizontal(|ui| {
                    let close = ui
                        .add(Button::new(RichText::new("×").size(15.0)).frame(false))
                        .on_hover_text("Close");
                    if close.clicked() {
                        action = Some(Action::Close(vec![i]));
                    }
                    if document.modified {
                        ui.label(RichText::new("●").color(green(ui))).on_hover_text("Changes not saved");
                    }
                    let label = ui.selectable_label(self.selected == Some(i), &document.name);
                    let label = match &document.path {
                        Some(path) => label.on_hover_text(path.display().to_string()),
                        None => label.on_hover_text("Not saved yet"),
                    };
                    if label.clicked() {
                        self.selected = Some(i);
                    }
                    label.context_menu(|ui| {
                        let mut item = |ui: &mut Ui, enabled: bool, text: &str, chosen: Action| {
                            if ui.add_enabled(enabled, Button::new(text)).clicked() {
                                action = Some(chosen);
                            }
                        };
                        item(ui, true, "Save", Action::Save(i));
                        item(ui, true, "Save As…", Action::SaveAs(i));
                        ui.add_enabled(false, Button::new("Export…"))
                            .on_disabled_hover_text("For sheets and graphs, from stage G2");
                        ui.separator();
                        item(ui, true, "Rename…", Action::Rename(i));
                        item(ui, true, "Duplicate", Action::Duplicate(i));
                        item(ui, document.path.is_some(), "Show in Folder", Action::ShowInFolder(i));
                        ui.separator();
                        item(ui, true, "Close", Action::Close(vec![i]));
                        item(
                            ui,
                            count > 1,
                            "Close Others",
                            Action::Close((0..count).filter(|&j| j != i).collect()),
                        );
                        item(ui, true, "Close All", Action::Close((0..count).collect()));
                    });
                });
            }
        });
        match action {
            Some(Action::Save(i)) => self.save(i),
            Some(Action::SaveAs(i)) => self.save_as(i),
            Some(Action::Rename(i)) => {
                self.dialog = Some(Dialog::Rename { index: i, name: self.documents[i].name.clone() })
            }
            Some(Action::Duplicate(i)) => self.duplicate(i),
            Some(Action::ShowInFolder(i)) => {
                if let Some(path) = self.documents[i].path.clone() {
                    self.show_in_folder(&path);
                }
            }
            Some(Action::Close(indices)) => self.close(indices),
            None => {}
        }
    }

    fn log_panel(&self, ui: &mut Ui) {
        title(ui, "Log");
        ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for entry in &self.log {
                let color = if entry.error { red(ui) } else { green(ui) };
                ui.label(RichText::new(format!("{}  {}", entry.time, entry.text)).color(color).size(12.5));
            }
        });
    }

    fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut keep = true;
        let modal = Modal::new(Id::unique("dialog")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            match &mut dialog {
                Dialog::Sheets { path, sheets, chosen } => {
                    ui.heading("Open worksheets");
                    let file = base_name(path, None);
                    ui.label(format!("{file} has {} worksheets with data. Each one opens as a document.", sheets.len()));
                    for ((name, table), on) in sheets.iter().zip(chosen.iter_mut()) {
                        ui.checkbox(on, format!("{name}   ({})", size(table)));
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(chosen.contains(&true), Button::new("Open")).clicked() {
                            keep = false;
                            let path = path.clone();
                            for ((name, table), on) in std::mem::take(sheets).into_iter().zip(chosen.iter()) {
                                if *on {
                                    self.add(&path, Some(name), table);
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Rename { index, name } => {
                    ui.heading("Rename document");
                    let edit = ui.text_edit_singleline(name);
                    edit.request_focus();
                    let others: Vec<&str> =
                        self.documents.iter().enumerate().filter(|(i, _)| i != index).map(|(_, d)| d.name.as_str()).collect();
                    let trimmed = name.trim();
                    let problem = if trimmed.is_empty() {
                        Some("The name cannot be empty.")
                    } else if others.contains(&trimmed) {
                        Some("Another open document has this name.")
                    } else {
                        None
                    };
                    if let Some(problem) = problem {
                        ui.colored_label(red(ui), problem);
                    }
                    ui.label("The file on disk keeps its name.");
                    ui.horizontal(|ui| {
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        if ui.add_enabled(problem.is_none(), Button::new("OK")).clicked() || (enter && problem.is_none()) {
                            keep = false;
                            let old = std::mem::replace(&mut self.documents[*index].name, trimmed.to_string());
                            self.log(false, format!("{old} renamed {trimmed}"));
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Unsaved { indices, exit } => {
                    let unsaved: Vec<String> =
                        indices.iter().filter(|&&i| self.documents[i].modified).map(|&i| self.documents[i].name.clone()).collect();
                    ui.heading("Changes not saved");
                    ui.label(if unsaved.len() == 1 { "This document has changes not saved:" } else { "These documents have changes not saved:" });
                    for name in &unsaved {
                        ui.label(RichText::new(format!("● {name}")).color(green(ui)));
                    }
                    ui.horizontal(|ui| {
                        if unsaved.len() == 1 && ui.button("Save…").clicked() {
                            keep = false;
                            let i = indices.iter().copied().find(|&i| self.documents[i].modified).unwrap_or_default();
                            self.save(i);
                            // A cancelled Save As leaves it modified: nothing closes.
                            if !self.documents[i].modified {
                                if *exit {
                                    self.exiting = true;
                                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                                } else {
                                    self.discard(indices.clone());
                                }
                            }
                        }
                        let discard = if *exit { "Exit without saving" } else { "Close without saving" };
                        if ui.button(discard).clicked() {
                            keep = false;
                            if *exit {
                                self.exiting = true;
                                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                            } else {
                                self.discard(indices.clone());
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Error { title, text } => {
                    ui.heading(RichText::new(title.as_str()).color(red(ui)));
                    ui.label(text.as_str());
                    if ui.button("OK").clicked() {
                        keep = false;
                    }
                }
                Dialog::About => {
                    ui.heading(format!("OpenUCL {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Statistics for environmental data with and without nondetects, as in EPA ProUCL 5.2.");
                    ui.label("Apache License 2.0");
                    ui.hyperlink("https://github.com/fanellomiramare/OpenUCL");
                    ui.hyperlink_to(
                        "Where OpenUCL differs from ProUCL",
                        "https://github.com/fanellomiramare/OpenUCL/blob/main/docs/differences-from-proucl.md",
                    );
                    if ui.button("OK").clicked() {
                        keep = false;
                    }
                }
            }
        });
        // Escape or a click outside closes everything but a question that needs an answer.
        if modal.should_close() && !matches!(dialog, Dialog::Unsaved { .. }) {
            keep = false;
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
}

enum Action {
    Save(usize),
    SaveAs(usize),
    Rename(usize),
    Duplicate(usize),
    ShowInFolder(usize),
    Close(Vec<usize>),
}

fn title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).strong().color(green(ui)));
    ui.separator();
}

/// "8 rows × 1 column".
fn size(table: &Table) -> String {
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    format!("{} × {}", plural(table.rows.len(), "row"), plural(table.columns.len(), "column"))
}

/// Background and border of a grid cell.
fn cell_frame(ui: &mut Ui, head: bool) {
    let rect = ui.max_rect().expand2(vec2(4.0, 2.0));
    let fill = if head {
        shade(ui, [0xee, 0xf2, 0xf0], [0x2c, 0x33, 0x30])
    } else {
        shade(ui, [0xff; 3], [0x1e, 0x22, 0x20])
    };
    let line = shade(ui, [0xdd, 0xe3, 0xe0], [0x3c, 0x44, 0x41]);
    ui.painter().rect(rect, 0.0, fill, Stroke::new(1.0, line), StrokeKind::Middle);
}

fn grid(ui: &mut Ui, document: &Document) {
    let table = &document.table;
    let source =
        document.path.as_ref().map_or_else(|| "not saved yet".to_string(), |p| p.display().to_string());
    title(ui, &document.name);
    ui.weak(format!("{}   ·   {source}", size(table)));
    ui.add_space(4.0);
    // Wide enough for the whole header; a narrower column shows it on hover.
    // Wide enough for the header and the first rows; truncated text shows whole on hover.
    let width = |column: usize| {
        let cells =
            table.rows.iter().take(100).filter_map(|row| row.get(column)).map(|c| display(c).chars().count());
        let chars = cells.chain([table.columns[column].chars().count()]).max().unwrap_or(0);
        (chars as f32 * 7.5 + 24.0).clamp(60.0, 360.0)
    };
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    ScrollArea::horizontal().show(ui, |ui| {
        let mut builder = TableBuilder::new(ui).striped(false).resizable(true).column(Column::exact(48.0));
        for column in 0..table.columns.len() {
            builder = builder.column(Column::initial(width(column)).at_least(40.0).clip(true));
        }
        builder
            .header(24.0, |mut header| {
                header.col(|ui| cell_frame(ui, true));
                for name in &table.columns {
                    header.col(|ui| {
                        cell_frame(ui, true);
                        ui.add(Label::new(RichText::new(name).strong()).truncate());
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, table.rows.len(), |mut row| {
                    let index = row.index();
                    let cells = &table.rows[index];
                    row.col(|ui| {
                        cell_frame(ui, true);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.weak((index + 1).to_string());
                        });
                    });
                    for column in 0..table.columns.len() {
                        let cell = cells.get(column).unwrap_or(&Cell::Empty);
                        row.col(|ui| {
                            cell_frame(ui, false);
                            let align = if matches!(cell, Cell::Number(_)) { Align::Max } else { Align::Min };
                            ui.with_layout(
                                Layout::left_to_right(Align::Center)
                                    .with_main_align(align)
                                    .with_main_justify(true),
                                |ui| {
                                    ui.add(Label::new(display(cell)).truncate());
                                },
                            );
                        });
                    }
                });
            });
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            let unsaved: Vec<usize> =
                (0..self.documents.len()).filter(|&i| self.documents[i].modified).collect();
            if !unsaved.is_empty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved { indices: unsaved, exit: true });
            }
        }
        if self.dialog.is_none() {
            self.shortcuts(&ctx);
            if let Some(path) = self.queue.pop_front() {
                self.open(path);
                ctx.request_repaint();
            }
        }
        Panel::top("menu").show(ui, |ui| self.menus(ui));
        Panel::bottom("log").resizable(true).default_size(110.0).show(ui, |ui| self.log_panel(ui));
        Panel::left("documents").resizable(true).default_size(220.0).show(ui, |ui| self.documents_panel(ui));
        CentralPanel::default().show(ui, |ui| match self.selected.and_then(|i| self.documents.get(i)) {
            Some(document) => grid(ui, document),
            None => {
                ui.centered_and_justified(|ui| ui.weak("No document open."));
            }
        });
        self.dialogs(&ctx);
    }
}

/// Segoe UI where Windows has it; egui's own fonts elsewhere.
fn fonts(ctx: &Context) {
    let Ok(bytes) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") else { return };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("ui".into(), std::sync::Arc::new(FontData::from_owned(bytes)));
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "ui".into());
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        // The same settings folder (theme, window size) for every version.
        viewport: ViewportBuilder::default()
            .with_app_id("OpenUCL")
            .with_inner_size([1200.0, 780.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        &format!("OpenUCL {}", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|cc| {
            // The theme is the system's, or the one chosen in Edit → Configure Display last time.
            fonts(&cc.egui_ctx);
            cc.egui_ctx.all_styles_mut(|style| {
                for text in style.text_styles.values_mut() {
                    text.size = 13.5;
                }
            });
            cc.egui_ctx.style_mut_of(Theme::Light, |style| {
                style.visuals.panel_fill = Color32::from_rgb(0xfa, 0xfb, 0xfa);
                style.visuals.selection.bg_fill = Color32::from_rgb(0xd3, 0xec, 0xe2);
                style.visuals.selection.stroke.color = Color32::from_rgb(0x1b, 0x6e, 0x53);
            });
            cc.egui_ctx.style_mut_of(Theme::Dark, |style| {
                style.visuals.selection.bg_fill = Color32::from_rgb(0x1f, 0x4a, 0x3b);
                style.visuals.selection.stroke.color = Color32::from_rgb(0x5c, 0xcf, 0x9f);
            });
            let mut app = App::default();
            app.log(false, format!("OpenUCL {} started", env!("CARGO_PKG_VERSION")));
            // Files given on the command line or dropped on the program's icon.
            app.queue.extend(std::env::args_os().skip(1).map(PathBuf::from));
            Ok(Box::new(app))
        }),
    )
}
