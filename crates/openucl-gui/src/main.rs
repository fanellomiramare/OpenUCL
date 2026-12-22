//! OpenUCL window: the open documents on the left, the selected one as a grid or as
//! results, the event log at the bottom. The statistics come from openucl-core and
//! openucl-report.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod document;
mod results;

use std::path::{Path, PathBuf};

use eframe::egui::*;
use egui_extras::{Column, TableBuilder};
use openucl_data::{Cell, Table, TableOptions};

use analysis::{Analysis, Answer, DataCheck, Job, Mark, ModuleDialog};
use document::{Content, Document, base_name, display, unique_name};
use openucl_core::Alternative;
use openucl_core::btv::BtvOptions;
use openucl_report::ucl::UclOptions;
use openucl_report::{Focus, Pick, Source};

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
/// The suggested result, everywhere: window and workbook.
fn blue(ui: &Ui) -> Color32 {
    shade(ui, [0x0b, 0x57, 0xd0], [0x8a, 0xb4, 0xf8])
}
fn pale_blue(ui: &Ui) -> Color32 {
    shade(ui, [0xe8, 0xf0, 0xfe], [0x1f, 0x2a, 0x44])
}
fn pale_red(ui: &Ui) -> Color32 {
    shade(ui, [0xfc, 0xe8, 0xe6], [0x44, 0x1f, 0x1f])
}
/// What ProUCL 5.2 would give instead (plan 1.2).
fn amber(ui: &Ui) -> Color32 {
    shade(ui, [0x8a, 0x5a, 0x00], [0xf2, 0xc0, 0x5c])
}
fn pale_amber(ui: &Ui) -> Color32 {
    shade(ui, [0xfe, 0xf3, 0xd9], [0x3d, 0x2f, 0x12])
}
fn pale_green(ui: &Ui) -> Color32 {
    shade(ui, [0xe6, 0xf4, 0xea], [0x1b, 0x36, 0x2a])
}
/// "1 result", "4 results".
fn count(n: usize) -> String {
    format!("{n} result{}", if n == 1 { "" } else { "s" })
}

/// A command of a later version: shown, but not active.
fn later(ui: &mut Ui, name: &str) {
    ui.add_enabled(false, Button::new(name)).on_disabled_hover_text("Coming in a later version");
}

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
    Module(Box<ModuleDialog>),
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
    /// The computation in progress.
    job: Option<Job>,
    /// The options of the last UCL computation, offered again.
    ucl_options: UclOptions,
    /// The same for the BTVs.
    btv_options: BtvOptions,
    /// The same for the goodness of fit (alpha) and the outlier tests (Rosner's suspects).
    gof_alpha: Option<f64>,
    outlier_max: Option<usize>,
    /// The last test of each kind, whose form, confidence and action level are offered again.
    one_sample: Option<Analysis>,
    two_sample: Option<Analysis>,
    trend: Option<Analysis>,
    /// Edit → Configure Display: 10 significant digits instead of 6 in new results.
    full_precision: bool,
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
        let content = Content::Data(table);
        let document = Document::new(name, Some(path.to_path_buf()), sheet, content, false);
        if !document.check.notes.is_empty() {
            let text = format!("{}: {}, listed above the data", document.name, document.check.title());
            self.log(true, text);
        }
        self.documents.push(document);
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
        let stem = match &document.content {
            Content::Data(_) => {
                let stem = document.name.split(" [").next().unwrap_or(&document.name);
                Path::new(stem).file_stem().map_or_else(|| stem.to_string(), |s| s.to_string_lossy().into())
            }
            // "UCL · Zn · data.xls" → "UCL - Zn - data"
            Content::Results(_) => {
                let name = document.name.replace(" · ", " - ");
                let name =
                    name.strip_suffix(".xls").or(name.strip_suffix(".xlsx")).unwrap_or(&name).to_string();
                name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
            }
        };
        let other = match &document.content {
            Content::Data(_) => ("CSV, comma-separated (.csv)", "csv"),
            Content::Results(_) => ("Text, as the command line writes it (.txt)", "txt"),
        };
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Excel workbook (.xlsx)", &["xlsx"])
            .add_filter(other.0, &[other.1])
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
        if let Err(e) = document::save(&document.content, document.sheet.as_deref(), &path) {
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
        let content = source.content.clone();
        let sheet = source.sheet.clone();
        self.log(false, format!("{name} created (not saved yet)"));
        self.documents.push(Document::new(name, None, sheet, content, true));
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

    /// The options offered by each module: the last ones used, or ProUCL's defaults.
    fn ucl(&self) -> Analysis {
        Analysis::Ucl(self.ucl_options)
    }

    fn btv(&self) -> Analysis {
        Analysis::Btv(self.btv_options)
    }

    fn gof(&self) -> Analysis {
        Analysis::Gof { alpha: self.gof_alpha.unwrap_or(0.05) }
    }

    /// One suspected outlier, as ProUCL (decision #110).
    fn outliers(&self, half_dl: bool) -> Analysis {
        Analysis::Outliers { max: self.outlier_max.unwrap_or(1), half_dl }
    }

    /// Form 1 and 95%, as ProUCL; the action level has no default.
    fn test1(&self, test: Pick) -> Analysis {
        match self.one_sample {
            Some(Analysis::OneSample { alternative, alpha, cs, .. }) => {
                Analysis::OneSample { test, alternative, alpha, cs }
            }
            _ => Analysis::OneSample { test, alternative: Alternative::Greater, alpha: 0.05, cs: None },
        }
    }

    fn test2(&self, test: Pick) -> Analysis {
        match self.two_sample {
            Some(Analysis::TwoSample { alternative, alpha, .. }) => {
                Analysis::TwoSample { test, alternative, alpha }
            }
            _ => Analysis::TwoSample { test, alternative: Alternative::Greater, alpha: 0.05 },
        }
    }

    fn trend(&self, test: Pick) -> Analysis {
        match self.trend {
            Some(Analysis::Trend { alpha, .. }) => Analysis::Trend { test, alpha },
            _ => Analysis::Trend { test, alpha: 0.05 },
        }
    }

    /// The dialog of a module on the selected data document.
    fn ask(&mut self, analysis: Analysis, focus: Focus, nondetects: bool) {
        let data = self.selected.and_then(|i| self.documents[i].table().map(|t| (i, t)));
        let Some((index, table)) = data else {
            let text = match self.selected {
                Some(i) => format!(
                    "{} holds results, not data. Select a data document in the panel on the left.",
                    self.documents[i].name
                ),
                None => "Open a data file first (File → Open).".to_string(),
            };
            return self.fail("No data selected", text);
        };
        let name = &self.documents[index].name;
        let dialog = ModuleDialog::new(index, name, table, nondetects, analysis, focus);
        if !dialog.has_variables() {
            let text = format!("{} has no column of numbers to compute.", self.documents[index].name);
            return self.fail("No variables", text);
        }
        self.dialog = Some(Dialog::Module(Box::new(dialog)));
    }

    fn compute(&mut self, dialog: &ModuleDialog, choices: analysis::Choices, ctx: &Context) {
        if self.job.is_some() {
            let text = "Another computation is running: wait for it, or cancel it, then compute again.";
            return self.fail("Busy", text.into());
        }
        let document = &self.documents[dialog.document];
        let Some(table) = document.table() else { return };
        let series = match analysis::series(table, &choices) {
            Ok(series) => series,
            Err(e) => return self.fail("Cannot compute", e),
        };
        // The file's own hash when the data are the file; otherwise the hash of the table.
        let file = document.path.as_ref().filter(|_| !document.modified);
        let label = match &document.sheet {
            Some(sheet) => format!(
                "{} [{sheet}]",
                document.path.as_ref().map_or(document.name.clone(), |p| p.display().to_string())
            ),
            None => document
                .path
                .as_ref()
                .map_or_else(|| format!("{} (not saved)", document.name), |p| p.display().to_string()),
        };
        let source = file
            .and_then(|path| Source::new(path).ok())
            .filter(|_| document.sheet.is_none())
            .unwrap_or_else(|| Source::of_bytes(label, document::csv(table).as_bytes()));
        match choices.analysis {
            Analysis::Ucl(o) => self.ucl_options = o,
            Analysis::Btv(o) => self.btv_options = o,
            Analysis::Gof { alpha } => self.gof_alpha = Some(alpha),
            Analysis::Outliers { max, .. } => self.outlier_max = Some(max),
            Analysis::OneSample { .. } => self.one_sample = Some(choices.analysis),
            Analysis::TwoSample { .. } => self.two_sample = Some(choices.analysis),
            Analysis::Trend { .. } => self.trend = Some(choices.analysis),
            Analysis::Stats { .. } | Analysis::Anova { .. } => {}
        }
        let name = dialog.document_name();
        self.log(false, format!("Computing {name}: {}", count(series.len())));
        let digits = if self.full_precision { openucl_report::FULL_PRECISION } else { 6 };
        self.job = Some(analysis::start(name, series, source, &choices, digits, ctx.clone()));
    }

    /// Takes the results of a finished computation.
    fn collect(&mut self) {
        let Some(job) = &self.job else { return };
        let Ok(finished) = job.finished.try_recv() else { return };
        let job = self.job.take().expect("checked above");
        let Some(results) = finished else {
            return self.log(false, format!("{} cancelled", job.name));
        };
        let failed = results.items.iter().filter(|i| i.outcome.is_err()).count();
        let name = unique_name(&job.name, self.documents.iter().map(|d| d.name.as_str()));
        let mut text = format!("{name} computed: {}", count(results.items.len()));
        if failed > 0 {
            text += &format!(", {failed} without result (see the index)");
        }
        self.log(failed > 0, text);
        let content = Content::Results(results);
        self.documents.push(Document::new(name, None, None, content, true));
        self.selected = Some(self.documents.len() - 1);
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some(job) = &self.job else { return };
        let done = job.done.load(std::sync::atomic::Ordering::Relaxed);
        let mut cancel = false;
        Frame::new().fill(pale_blue(ui)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Computing {}: {} of {}",
                        job.name,
                        (done + 1).min(job.total),
                        job.total
                    ))
                    .color(blue(ui)),
                );
                ui.add(ProgressBar::new(done as f32 / job.total.max(1) as f32).desired_width(160.0));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        ui.add_space(4.0);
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
                    ui.separator();
                    ui.weak("Numbers in new results");
                    ui.radio_value(&mut self.full_precision, false, "6 significant digits");
                    let full =
                        format!("Full precision: {} significant digits", openucl_report::FULL_PRECISION);
                    ui.radio_value(&mut self.full_precision, true, full);
                    ui.small("Results already open keep theirs. Remembered at the next start.");
                });
            });
            let both = [("Full (w/o NDs)", false), ("With NDs", true)];
            ui.menu_button("Stats/Sample Sizes", |ui| {
                ui.menu_button("General Statistics", |ui| {
                    for (title, nondetects) in both {
                        ui.menu_button(title, |ui| {
                            for (name, log) in [("Raw Statistics…", false), ("Log-Transformed…", true)] {
                                if ui.button(name).clicked() {
                                    self.ask(Analysis::Stats { log }, Focus::All, nondetects);
                                }
                            }
                        });
                    }
                });
                later(ui, "Imputed NDs using ROS Methods");
                later(ui, "DQOs");
            });
            ui.menu_button("Graphs", |ui| {
                for name in ["Box Plot", "Histogram", "Q-Q Plots"] {
                    later(ui, name);
                }
            });
            ui.menu_button("Statistical Tests", |ui| {
                ui.menu_button("Outlier Tests", |ui| {
                    ui.menu_button("Full (w/o NDs)", |ui| {
                        if ui.button("Compute…").clicked() {
                            self.ask(self.outliers(false), Focus::All, false);
                        }
                    });
                    ui.menu_button("With NDs", |ui| {
                        for (name, half_dl) in [("Exclude NDs…", false), ("DL/2 Estimates…", true)] {
                            if ui.button(name).clicked() {
                                self.ask(self.outliers(half_dl), Focus::All, true);
                            }
                        }
                    });
                });
                ui.menu_button("Goodness-of-Fit Tests", |ui| {
                    let distributions = [Focus::Normal, Focus::Gamma, Focus::Lognormal];
                    ui.menu_button("Full (w/o NDs)", |ui| {
                        for focus in distributions {
                            if ui.button(format!("{}…", focus.label())).clicked() {
                                self.ask(self.gof(), focus, false);
                            }
                        }
                        ui.separator();
                        if ui.button("GOF Statistics…").clicked() {
                            self.ask(self.gof(), Focus::All, false);
                        }
                    });
                    ui.menu_button("With NDs", |ui| {
                        ui.menu_button("Exclude NDs", |ui| {
                            for focus in distributions {
                                if ui.button(format!("{}…", focus.label())).clicked() {
                                    self.ask(self.gof(), focus, true);
                                }
                            }
                        });
                        for name in
                            ["Normal-ROS", "Gamma-ROS", "Log-ROS", "DL/2 Estimates", "Using Censored Plot"]
                        {
                            later(ui, name);
                        }
                        ui.separator();
                        later(ui, "GOF Statistics");
                    });
                });
                ui.menu_button("Single Sample Hypothesis", |ui| {
                    ui.menu_button("Full (w/o NDs)", |ui| {
                        for (name, test) in [
                            ("t-Test…", Pick::T),
                            ("Sign Test…", Pick::Sign),
                            ("Wilcoxon Signed Rank…", Pick::SignedRank),
                        ] {
                            if ui.button(name).clicked() {
                                self.ask(self.test1(test), Focus::All, false);
                            }
                        }
                        later(ui, "Proportion");
                    });
                    ui.menu_button("With NDs", |ui| {
                        for (name, test) in
                            [("Sign Test…", Pick::Sign), ("Wilcoxon Signed Rank…", Pick::SignedRank)]
                        {
                            if ui.button(name).clicked() {
                                self.ask(self.test1(test), Focus::All, true);
                            }
                        }
                        later(ui, "Proportion");
                    });
                });
                ui.menu_button("Two Sample Hypothesis", |ui| {
                    ui.menu_button("Full (w/o NDs)", |ui| {
                        for (name, test) in [("t Test…", Pick::T), ("Wilcoxon-Mann-Whitney…", Pick::Wmw)]
                        {
                            if ui.button(name).clicked() {
                                self.ask(self.test2(test), Focus::All, false);
                            }
                        }
                    });
                    ui.menu_button("With NDs", |ui| {
                        for (name, test) in [
                            ("Wilcoxon-Mann-Whitney…", Pick::Wmw),
                            ("Gehan…", Pick::Gehan),
                            ("Tarone-Ware…", Pick::TaroneWare),
                        ] {
                            if ui.button(name).clicked() {
                                self.ask(self.test2(test), Focus::All, true);
                            }
                        }
                    });
                });
                ui.menu_button("Oneway ANOVA", |ui| {
                    for (name, test) in [
                        ("Classical…", Pick::Anova),
                        ("Nonparametric (Kruskal-Wallis)…", Pick::KruskalWallis),
                    ] {
                        if ui.button(name).clicked() {
                            // ProUCL's ANOVA ignores the D_ columns (run Q9).
                            self.ask(Analysis::Anova { test }, Focus::All, false);
                        }
                    }
                });
                ui.menu_button("Trend Analysis", |ui| {
                    for (name, test) in [("Mann-Kendall…", Pick::MannKendall), ("Theil-Sen…", Pick::TheilSen)]
                    {
                        if ui.button(name).clicked() {
                            self.ask(self.trend(test), Focus::All, false);
                        }
                    }
                    later(ui, "Time Series Plot");
                    later(ui, "OLS Regression");
                });
            });
            for (menu, btv) in [("Upper Limits/BTVs", true), ("UCLs/EPCs", false)] {
                ui.menu_button(menu, |ui| {
                    for (title, nondetects) in both {
                        ui.menu_button(title, |ui| {
                            for focus in Focus::MENU {
                                let name = match focus {
                                    Focus::All => "All…".to_string(),
                                    _ => format!("{}…", focus.label()),
                                };
                                if focus == Focus::All {
                                    ui.separator();
                                }
                                if ui.button(name).clicked() {
                                    let analysis = if btv { self.btv() } else { self.ucl() };
                                    self.ask(analysis, focus, nondetects);
                                }
                            }
                        });
                    }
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
                    // Long names are cut; the whole name shows on hover and in the title.
                    let label =
                        ui.add(Button::selectable(self.selected == Some(i), &document.name).truncate());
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
            if !matches!(dialog, Dialog::Module(_)) {
                ui.set_max_width(460.0);
            }
            match &mut dialog {
                Dialog::Module(module) => match module.show(ui) {
                    Some(Answer::Compute(choices)) => {
                        keep = false;
                        self.compute(module, *choices, ctx);
                    }
                    Some(Answer::Cancel) => keep = false,
                    None => {}
                },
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
fn cell_frame(ui: &mut Ui, head: bool, mark: Option<Color32>) {
    let rect = ui.max_rect().expand2(vec2(4.0, 2.0));
    let fill = if let Some(mark) = mark {
        mark
    } else if head {
        shade(ui, [0xee, 0xf2, 0xf0], [0x2c, 0x33, 0x30])
    } else {
        shade(ui, [0xff; 3], [0x1e, 0x22, 0x20])
    };
    let line = shade(ui, [0xdd, 0xe3, 0xe0], [0x3c, 0x44, 0x41]);
    ui.painter().rect(rect, 0.0, fill, Stroke::new(1.0, line), StrokeKind::Middle);
}

/// What the check of the data found, above the grid; nothing when the data are clean.
fn data_check(ui: &mut Ui, name: &str, check: &DataCheck) {
    if !check.notes.is_empty() {
        Frame::new().fill(pale_amber(ui)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            let title = RichText::new(check.title()).strong().color(amber(ui));
            CollapsingHeader::new(title).id_salt(("check", name)).default_open(true).show(ui, |ui| {
                ScrollArea::vertical().max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                    for note in &check.notes {
                        ui.add(Label::new(RichText::new(note).color(amber(ui))).wrap());
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
    if check.nondetects || check.left_out > 0 {
        ui.horizontal(|ui| {
            let shown = [
                (check.nondetects, pale_blue(ui), blue(ui), "nondetect"),
                (check.left_out > 0, pale_amber(ui), amber(ui), "left out"),
            ];
            for (_, fill, line, text) in shown.into_iter().filter(|s| s.0) {
                let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect(rect, 2.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
                ui.weak(text);
                ui.add_space(8.0);
            }
            ui.weak("·  the reason shows on hover");
        });
        ui.add_space(2.0);
    }
}

fn grid(ui: &mut Ui, name: &str, path: Option<&Path>, table: &Table, check: &DataCheck) {
    let source = path.map_or_else(|| "not saved yet".to_string(), |p| p.display().to_string());
    title(ui, name);
    ui.weak(format!("{}   ·   {source}", size(table)));
    ui.add_space(4.0);
    data_check(ui, name, check);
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
                header.col(|ui| cell_frame(ui, true, None));
                for name in &table.columns {
                    header.col(|ui| {
                        cell_frame(ui, true, None);
                        ui.add(Label::new(RichText::new(name).strong()).truncate());
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, table.rows.len(), |mut row| {
                    let index = row.index();
                    let cells = &table.rows[index];
                    row.col(|ui| {
                        cell_frame(ui, true, None);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.weak((index + 1).to_string());
                        });
                    });
                    for column in 0..table.columns.len() {
                        let cell = cells.get(column).unwrap_or(&Cell::Empty);
                        let mark = check.mark(table, index, column);
                        let (_, response) = row.col(|ui| {
                            let color = mark.as_ref().map(|(mark, _)| match mark {
                                Mark::Nondetect => (pale_blue(ui), blue(ui)),
                                Mark::LeftOut => (pale_amber(ui), amber(ui)),
                            });
                            cell_frame(ui, false, color.map(|(fill, _)| fill));
                            let mut text = RichText::new(display(cell));
                            if let Some((_, color)) = color {
                                text = text.color(color);
                            }
                            let align = if matches!(cell, Cell::Number(_)) { Align::Max } else { Align::Min };
                            ui.with_layout(
                                Layout::left_to_right(Align::Center)
                                    .with_main_align(align)
                                    .with_main_justify(true),
                                |ui| {
                                    ui.add(Label::new(text).truncate());
                                },
                            );
                        });
                        if let Some((_, reason)) = mark {
                            response.on_hover_text(reason);
                        }
                    }
                });
            });
    });
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(FULL_PRECISION_KEY, self.full_precision.to_string());
    }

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
        self.collect();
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
        CentralPanel::default().show(ui, |ui| {
            self.progress(ui);
            match self.selected.and_then(|i| self.documents.get_mut(i)) {
                Some(Document { content, name, path, check, .. }) => match content {
                    Content::Data(table) => grid(ui, name, path.as_deref(), table, check),
                    Content::Results(results) => {
                        let saved = path.as_ref().map(|p| format!("Saved as {}", p.display()));
                        results::show(ui, name, saved.as_deref(), results);
                    }
                },
                None => {
                    ui.centered_and_justified(|ui| ui.weak("No document open."));
                }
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

/// Where the Full Precision choice is kept between sessions.
const FULL_PRECISION_KEY: &str = "full_precision";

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
                for (kind, text) in &mut style.text_styles {
                    text.size = match kind {
                        TextStyle::Heading => 18.0,
                        TextStyle::Small => 11.5,
                        _ => 13.5,
                    };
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
            let full_precision =
                cc.storage.and_then(|s| s.get_string(FULL_PRECISION_KEY)).is_some_and(|v| v == "true");
            let mut app = App { full_precision, ..App::default() };
            app.log(false, format!("OpenUCL {} started", env!("CARGO_PKG_VERSION")));
            // Files given on the command line or dropped on the program's icon.
            app.queue.extend(std::env::args_os().skip(1).map(PathBuf::from));
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
#[test]
fn the_reason_of_a_mark_shows_on_hover() {
    let row = |text: &str| vec![Cell::Text(text.into())];
    let table = Table { columns: vec!["Zn".into()], rows: vec![row("1"), row("3.2 J")], short_rows: vec![] };
    let check = DataCheck::new(&table);
    let ctx = Context::default();
    let frame = |time: f64, events: Vec<Event>| {
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0)));
        let input = RawInput { screen_rect, time: Some(time), events, ..Default::default() };
        let output = ctx.run_ui(input, |ui| grid(ui, "a.csv", None, &table, &check));
        let texts = output.shapes.into_iter().filter_map(|s| match s.shape {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    frame(0.0, vec![]);
    let shown = frame(1.0, vec![]);
    let cell = shown.iter().find(|(text, _)| text == "3.2 J").expect("in the grid").1 + vec2(3.0, 3.0);
    frame(3.0, vec![Event::PointerMoved(cell)]);
    frame(4.0, vec![]);
    let shown = frame(5.0, vec![]);
    assert!(shown.iter().any(|(text, _)| text == "Left out: not a number"), "{shown:?}");
}
