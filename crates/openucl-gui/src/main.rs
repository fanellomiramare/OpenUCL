//! OpenUCL window: the open documents on the left, the selected one as a grid or as
//! results, the event log at the bottom. The statistics come from openucl-core and
//! openucl-report.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod document;
mod fit;
mod graphs;
mod grid;
mod question;
mod results;
mod sizes;
mod trend;

use std::path::{Path, PathBuf};

use eframe::egui::*;
use openucl_data::{Imputed, Model, Series, Table, packed};

use analysis::{Analysis, Answer, Job, ModuleDialog, Work};
use document::{Content, Document, Format, Plots, base_name, unique_name};
use fit::Fit;
use graphs::Graphs;
use openucl_core::Alternative;
use openucl_core::btv::BtvOptions;
use openucl_report::graph::{self, Kind, Nondetects};
use openucl_report::hypothesis::TestOptions;
use openucl_report::ucl::UclOptions;
use openucl_report::{Focus, Pick, Source};
use sizes::Sizes;
use trend::{First, Trends};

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
/// The name of the data on a figure.
fn data_name(document: &Document) -> String {
    let changed = if document.modified { " (changed in OpenUCL, not saved)" } else { "" };
    format!("{}{changed}", document.name)
}

/// "1 result", "4 results".
fn count(n: usize) -> String {
    format!("{n} result{}", if n == 1 { "" } else { "s" })
}

const FIRST_TEST: TestOptions =
    TestOptions { alpha: 0.05, alternative: Alternative::Greater, difference: 0.0, p0: Some(0.5) };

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
    /// The window had the focus in the last frame.
    focused: bool,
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
            return match packed::read_table(&path) {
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
        let opened = format!("{name} opened: {}, from {}", size(&table), path.display());
        let content = Content::Data(table);
        let document = Document::new(name, Some(path.to_path_buf()), sheet, content, false);
        let layout = document.check.packed.as_ref();
        self.log(
            false,
            opened + &layout.map_or(String::new(), |p| format!(", read as one series per row ({p})")),
        );
        if !document.check.notes.is_empty() {
            let text = format!("{}: {}, listed above the data", document.name, document.check.title());
            self.log(true, text);
        }
        self.documents.push(document);
        self.selected = Some(self.documents.len() - 1);
    }

    fn save(&mut self, index: usize) {
        self.settle(index);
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
        self.settle(index);
        let document = &self.documents[index];
        let stem = match &document.content {
            Content::Data(_) => {
                let stem = document.name.split(" [").next().unwrap_or(&document.name);
                let stem: String = Path::new(stem)
                    .file_stem()
                    .map_or_else(|| stem.to_string(), |s| s.to_string_lossy().into());
                // One sheet of a workbook: a name that does not replace the workbook.
                match &document.sheet {
                    Some(sheet) => format!("{stem} - {sheet}"),
                    None => stem,
                }
            }
            Content::Graphs(_) => return self.export(index, Format::Png),
            // "UCL · Zn · data.xls" → "UCL - Zn - data"
            Content::Results(_) | Content::Sizes(_) => {
                let name = document.name.replace(" · ", " - ");
                let name =
                    name.strip_suffix(".xls").or(name.strip_suffix(".xlsx")).unwrap_or(&name).to_string();
                file_name(&name)
            }
        };
        let other = match &document.content {
            Content::Data(_) => ("CSV, comma-separated (.csv)", "csv"),
            _ => ("Text, as the command line writes it (.txt)", "txt"),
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

    /// The graph shown, as a picture. The document holds other graphs, so it keeps its name.
    fn export(&mut self, index: usize, first: Format) {
        let Some(picture) = self.documents[index].picture() else { return };
        let mut filters = [("PNG picture, 300 dpi (.png)", "png"), ("SVG drawing (.svg)", "svg")];
        if first == Format::Svg {
            filters.reverse();
        }
        let name = format!("{}.{}", file_name(&picture.stem), filters[0].1);
        let mut dialog = rfd::FileDialog::new().set_file_name(name);
        for (text, extension) in filters {
            dialog = dialog.add_filter(text, &[extension]);
        }
        if let Some(path) = dialog.save_file() {
            match document::save_picture(&picture, &path) {
                Ok(()) => {
                    // The numbers of a goodness of fit are still to be saved.
                    if matches!(self.documents[index].content, Content::Graphs(_)) {
                        self.documents[index].modified = false;
                    }
                    self.log(false, format!("Saved {}", path.display()));
                }
                Err(e) => self.fail("Not saved", e),
            }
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
        document.saved(name, path.clone());
        self.log(false, format!("Saved {}", path.display()));
    }

    fn duplicate(&mut self, index: usize) {
        self.settle(index);
        let source = &self.documents[index];
        let wanted = format!("{} copy", source.name);
        let name = unique_name(&wanted, self.documents.iter().map(|d| d.name.as_str()));
        let content = source.content.clone();
        let sheet = source.sheet.clone();
        self.log(false, format!("{name} created (not saved yet)"));
        self.documents.push(Document::new(name, None, sheet, content, true));
        self.selected = Some(self.documents.len() - 1);
    }

    /// A document without data yet, to type or paste in.
    fn new_document(&mut self) {
        let name = unique_name("Untitled", self.documents.iter().map(|d| d.name.as_str()));
        self.log(false, format!("{name} created"));
        let table = Table { columns: vec![], rows: vec![], short_rows: vec![] };
        self.documents.push(Document::new(name, None, None, Content::Data(table), false));
        self.selected = Some(self.documents.len() - 1);
    }

    /// Keeps what is being typed in the grid before the data are used.
    fn settle(&mut self, index: usize) {
        if let Some(text) = self.documents[index].settle() {
            self.log(false, text);
        }
    }

    /// Closes at once what is saved; asks about the rest.
    fn close(&mut self, indices: Vec<usize>) {
        indices.iter().for_each(|&i| self.settle(i));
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

    fn gof(&self, nondetects: Nondetects, censored: bool) -> Analysis {
        Analysis::Gof { alpha: self.gof_alpha.unwrap_or(0.05), nondetects, censored }
    }

    /// One suspected outlier, as ProUCL (decision #110).
    fn outliers(&self, half_dl: bool) -> Analysis {
        Analysis::Outliers { max: self.outlier_max.unwrap_or(1), half_dl }
    }

    /// The options of the last test, if any, or Form 1, 95% and P0 = 0.5, as ProUCL; the action
    /// level has no default.
    fn test1(&self, test: Pick) -> Analysis {
        let (options, cs) = match self.one_sample {
            Some(Analysis::OneSample { options, cs, .. }) => (options, cs),
            _ => (FIRST_TEST, None),
        };
        Analysis::OneSample { test, options: question::suited(options, test, false), cs }
    }

    fn test2(&self, test: Pick) -> Analysis {
        let options = match self.two_sample {
            Some(Analysis::TwoSample { options, .. }) => options,
            _ => FIRST_TEST,
        };
        Analysis::TwoSample { test, options: question::suited(options, test, true) }
    }

    fn trend(&self, first: First) -> Analysis {
        match self.trend {
            Some(Analysis::Trend { alpha, .. }) => Analysis::Trend { first, alpha },
            _ => Analysis::Trend { first, alpha: 0.05 },
        }
    }

    /// The sample sizes, opened on one of their plans: one document for all of them.
    fn plan(&mut self, goal: usize) {
        let is_plan = |d: &Document| matches!(d.content, Content::Sizes(_));
        let index = self.selected.filter(|&i| is_plan(&self.documents[i]));
        let index = index.or_else(|| self.documents.iter().position(is_plan)).unwrap_or_else(|| {
            let name = unique_name("Sample sizes", self.documents.iter().map(|d| d.name.as_str()));
            self.log(false, format!("{name} opened"));
            // Not modified: the starting values are nothing to save.
            let content = Content::Sizes(Box::new(Sizes::new()));
            self.documents.push(Document::new(name, None, None, content, false));
            self.documents.len() - 1
        });
        if let Content::Sizes(sizes) = &mut self.documents[index].content {
            sizes.open(goal);
        }
        self.selected = Some(index);
    }

    /// The dialog of a module on the selected data document.
    fn ask(&mut self, analysis: Analysis, focus: Focus, nondetects: bool) {
        if let Some(i) = self.selected {
            self.settle(i);
        }
        let data = self.selected.and_then(|i| self.documents[i].table().map(|t| (i, t)));
        let Some((index, table)) = data else {
            let text = match self.selected {
                Some(i) => format!(
                    "{} does not hold data. Select a data document in the panel on the left.",
                    self.documents[i].name
                ),
                None => "Open a data file first (File → Open).".to_string(),
            };
            return self.fail("No data selected", text);
        };
        let name = &self.documents[index].name;
        let packed = self.documents[index].packed;
        if packed && matches!(analysis, Analysis::Ros(_)) {
            let text = format!(
                "{name} holds one series per row. Imputed nondetects are written beside each value, so they need \
                 a table with one observation per row."
            );
            return self.fail("Not for this layout", text);
        }
        let dialog = ModuleDialog::new(index, name, table, packed, nondetects, analysis, focus);
        if !dialog.has_variables() {
            let missing = match analysis {
                _ if packed => "has no series that can be read: see Data check above the data.",
                Analysis::Ros(_) => "has no nondetects to impute (no D_ columns, no values written with <).",
                _ => "has no column of numbers to compute.",
            };
            let text = format!("{} {missing}", self.documents[index].name);
            return self.fail("No variables", text);
        }
        self.dialog = Some(Dialog::Module(Box::new(dialog)));
    }

    fn compute(&mut self, dialog: &ModuleDialog, choices: analysis::Choices, ctx: &Context) {
        if let Analysis::Graph(kind) = choices.analysis {
            return self.draw_graphs(kind, dialog, &choices);
        }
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
        let mut label = document.path.as_ref().map_or(document.name.clone(), |p| p.display().to_string());
        if let Some(sheet) = &document.sheet {
            label += &format!(" [{sheet}]");
        }
        match (&document.path, document.modified) {
            (None, _) => label += " (not saved)",
            (Some(_), true) => label += " (changed in OpenUCL, not saved)",
            (Some(_), false) => {}
        }
        let source = file
            .and_then(|path| Source::new(path).ok())
            .filter(|_| document.sheet.is_none())
            .unwrap_or_else(|| Source::of_bytes(label, document::csv(table).as_bytes()));
        match choices.analysis {
            Analysis::Ucl(o) => self.ucl_options = o,
            Analysis::Btv(o) => self.btv_options = o,
            Analysis::Gof { alpha, .. } => self.gof_alpha = Some(alpha),
            Analysis::Outliers { max, .. } => self.outlier_max = Some(max),
            Analysis::OneSample { .. } => self.one_sample = Some(choices.analysis),
            Analysis::TwoSample { .. } => self.two_sample = Some(choices.analysis),
            Analysis::Trend { .. } => self.trend = Some(choices.analysis),
            Analysis::Stats { .. } | Analysis::Anova { .. } | Analysis::Ros(_) | Analysis::Graph(_) => {}
        }
        let name = dialog.document_name();
        let kind = match choices.analysis {
            Analysis::Gof { .. } => Some(Kind::QqPlot),
            Analysis::Trend { .. } => Some(Kind::Trend),
            _ => None,
        };
        let graphs = kind.map(|kind| {
            let mut variables: Vec<(String, Vec<Series>)> = Vec::new();
            for (_, work, _) in &series {
                let Work::One(s) = work else { continue };
                match variables.last_mut().filter(|(name, _)| *name == s.parameter) {
                    Some((_, groups)) => groups.push(s.clone()),
                    None => variables.push((s.parameter.clone(), vec![s.clone()])),
                }
            }
            let (by, ignored) = (choices.group.clone(), dialog.ignores_nondetects());
            let file = data_name(document);
            Graphs::new(kind, file, by, ignored, self.digits(), variables)
        });
        let plots = graphs.map(|mut graphs| match choices.analysis {
            Analysis::Gof { alpha, nondetects, censored } => {
                Plots::Fit(Fit::new(graphs, alpha, choices.focus, nondetects, censored))
            }
            Analysis::Trend { first, alpha } => {
                graphs.look.trend = first.look(choices.time.clone(), alpha);
                graphs.look.trend.panels = graphs.variables[0].1.len() > graph::MOST_LINES;
                Plots::Trend(Trends { graphs, first })
            }
            _ => unreachable!("only these have graphs"),
        });
        self.log(false, format!("Computing {name}: {}", count(series.len())));
        self.job = Some(analysis::start(
            name,
            series,
            source,
            &choices,
            self.digits(),
            plots.map(Box::new),
            ctx.clone(),
        ));
    }

    /// A new document with the graphs; they take no time, so nothing runs beside the window.
    fn draw_graphs(&mut self, kind: Kind, dialog: &ModuleDialog, choices: &analysis::Choices) {
        let document = &self.documents[dialog.document];
        let Some(table) = document.table() else { return };
        let series = match analysis::series(table, choices) {
            Ok(series) => series,
            Err(e) => return self.fail("Cannot draw", e),
        };
        let groups = |(name, work, _)| if let Work::Groups(all) = work { Some((name, all)) } else { None };
        let file = data_name(document);
        let variables = series.into_iter().filter_map(groups).collect();
        let (by, ignored) = (choices.group.clone(), dialog.ignores_nondetects());
        let graphs = Graphs::new(kind, file, by, ignored, self.digits(), variables);
        let name = unique_name(&dialog.document_name(), self.documents.iter().map(|d| d.name.as_str()));
        let n = graphs.count();
        self.log(false, format!("{name} drawn: {n} graph{}", if n == 1 { "" } else { "s" }));
        self.documents.push(Document::new(name, None, None, Content::Graphs(Box::new(graphs)), true));
        self.selected = Some(self.documents.len() - 1);
    }

    fn digits(&self) -> usize {
        if self.full_precision { openucl_report::FULL_PRECISION } else { 6 }
    }

    /// Adds the columns of imputed nondetects to the data they come from.
    fn add_columns(&mut self, index: usize, columns: Vec<(String, Imputed)>) {
        let document = &mut self.documents[index];
        let count = columns.len();
        let added = document.change(|table| {
            let add = |(name, imputed): (String, Imputed)| {
                let count = imputed.count;
                let name = table.add_column(&name, imputed.cells);
                format!("{name} added, with {count} imputed nondetect{}", if count == 1 { "" } else { "s" })
            };
            Ok(columns.into_iter().map(add).collect::<Vec<_>>())
        });
        document.select_last_columns(count);
        let name = document.name.clone();
        for text in added.unwrap_or_default() {
            self.log(false, format!("{name}: {text}"));
        }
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
        let new = pressed(Modifiers::COMMAND, Key::N);
        // Before Ctrl+S, which would take it.
        let save_as = pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save = pressed(Modifiers::COMMAND, Key::S);
        let close = pressed(Modifiers::COMMAND, Key::W);
        if open {
            self.choose_and_open();
        }
        if new {
            self.new_document();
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
                if ui.add(Button::new("New").shortcut_text("Ctrl+N")).clicked() {
                    self.new_document();
                }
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
                let data = selected.filter(|&i| self.documents[i].table().is_some());
                match data {
                    Some(i) => {
                        if let Some(command) = grid::menu(ui, &self.documents[i])
                            && let Some(text) = self.documents[i].run(command, ui.ctx())
                        {
                            self.log(false, text);
                        }
                    }
                    None => {
                        ui.weak("Select a data document to edit it.");
                    }
                }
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
                ui.menu_button("Imputed NDs using ROS Methods", |ui| {
                    for (name, model) in [
                        ("Normal ROS…", Model::Normal),
                        ("Gamma ROS…", Model::Gamma),
                        ("Lognormal ROS…", Model::Lognormal),
                    ] {
                        if ui.button(name).clicked() {
                            self.ask(Analysis::Ros(model), Focus::All, true);
                        }
                    }
                });
                ui.menu_button("DQOs Based Sample Sizes", |ui| {
                    // The places in sample_sizes::GOALS.
                    if ui.button("Estimate Mean").clicked() {
                        self.plan(0);
                    }
                    ui.menu_button("Hypothesis Tests", |ui| {
                        ui.menu_button("Single Sample Tests", |ui| {
                            let tests = ["t Test", "Proportion", "Sign Test", "Wilcoxon Signed Rank"];
                            for (i, name) in tests.into_iter().enumerate() {
                                if ui.button(name).clicked() {
                                    self.plan(1 + i);
                                }
                            }
                        });
                        ui.menu_button("Two Sample Tests", |ui| {
                            for (i, name) in ["t Test", "Wilcoxon-Mann-Whitney"].into_iter().enumerate() {
                                if ui.button(name).clicked() {
                                    self.plan(5 + i);
                                }
                            }
                        });
                    });
                    if ui.button("Acceptance Sampling").clicked() {
                        self.plan(7);
                    }
                });
            });
            ui.menu_button("Graphs", |ui| {
                let kinds = [
                    ("Box Plot", Kind::BoxPlot),
                    ("Histogram", Kind::Histogram),
                    ("Q-Q Plots", Kind::QqPlot),
                ];
                for (name, kind) in kinds {
                    ui.menu_button(name, |ui| {
                        for (title, nondetects) in both {
                            if ui.button(format!("{title}…")).clicked() {
                                self.ask(Analysis::Graph(kind), Focus::All, nondetects);
                            }
                        }
                    });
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
                                self.ask(self.gof(Nondetects::Hidden, false), focus, false);
                            }
                        }
                        ui.separator();
                        if ui.button("GOF Statistics…").clicked() {
                            self.ask(self.gof(Nondetects::Hidden, false), Focus::All, false);
                        }
                    });
                    ui.menu_button("With NDs", |ui| {
                        for (name, nondetects, censored) in [
                            ("Exclude NDs", Nondetects::Hidden, false),
                            ("Normal-ROS Estimates", Nondetects::NormalRos, false),
                            ("Gamma-ROS Estimates", Nondetects::GammaRos, false),
                            ("Log-ROS Estimates", Nondetects::LognormalRos, false),
                            ("DL/2 Estimates", Nondetects::HalfLimit, false),
                            ("Using Censored Plot", Nondetects::Hidden, true),
                        ] {
                            ui.menu_button(name, |ui| {
                                for focus in distributions {
                                    if ui.button(format!("{}…", focus.label())).clicked() {
                                        self.ask(self.gof(nondetects, censored), focus, true);
                                    }
                                }
                            });
                        }
                        ui.separator();
                        if ui.button("GOF Statistics…").clicked() {
                            self.ask(self.gof(Nondetects::Hidden, false), Focus::All, true);
                        }
                    });
                });
                ui.menu_button("Single Sample Hypothesis", |ui| {
                    ui.menu_button("Full (w/o NDs)", |ui| {
                        for (name, test) in [
                            ("t-Test…", Pick::T),
                            ("Proportion…", Pick::Proportion),
                            ("Sign Test…", Pick::Sign),
                            ("Wilcoxon Signed Rank…", Pick::SignedRank),
                        ] {
                            if ui.button(name).clicked() {
                                self.ask(self.test1(test), Focus::All, false);
                            }
                        }
                    });
                    ui.menu_button("With NDs", |ui| {
                        for (name, test) in [
                            ("Proportion…", Pick::Proportion),
                            ("Sign Test…", Pick::Sign),
                            ("Wilcoxon Signed Rank…", Pick::SignedRank),
                        ] {
                            if ui.button(name).clicked() {
                                self.ask(self.test1(test), Focus::All, true);
                            }
                        }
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
                if ui.button("OLS Regression…").clicked() {
                    self.ask(self.trend(First::Ols), Focus::All, false);
                }
                ui.menu_button("Trend Analysis", |ui| {
                    for (name, first) in [
                        ("Mann-Kendall…", First::MannKendall),
                        ("Theil-Sen…", First::TheilSen),
                        ("Time Series Plot…", First::TimeSeries),
                    ] {
                        if ui.button(name).clicked() {
                            self.ask(self.trend(first), Focus::All, false);
                        }
                    }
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
                    Some(Answer::AddColumns(columns)) => {
                        keep = false;
                        self.add_columns(module.document, columns);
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

/// Without the characters that a file name cannot have.
fn file_name(text: &str) -> String {
    text.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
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

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(FULL_PRECISION_KEY, self.full_precision.to_string());
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // winit gives the title bar back the system's theme when any Windows setting changes, and
        // does not say so: the chosen theme is set again when the window comes back to the front.
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            match ctx.options(|o| o.theme_preference) {
                ThemePreference::Light => {
                    ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Light))
                }
                ThemePreference::Dark => ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Dark)),
                ThemePreference::System => {}
            }
        }
        self.focused = focused;
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            (0..self.documents.len()).for_each(|i| self.settle(i));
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
            let active = self.dialog.is_none();
            let mut graph_action = None;
            match self.selected.and_then(|i| self.documents.get_mut(i)) {
                Some(Document { content: Content::Results(results), name, path, .. }) => {
                    let saved = path.as_ref().map(|p| format!("Saved as {}", p.display()));
                    let mut plots = results.plots.take();
                    match plots.as_deref_mut() {
                        Some(Plots::Fit(fit)) => {
                            graph_action = fit::show(ui, name, saved.as_deref(), results, fit);
                        }
                        Some(Plots::Trend(trends)) => {
                            graph_action = trend::show(ui, name, saved.as_deref(), results, trends);
                        }
                        None => results::show(ui, name, saved.as_deref(), results),
                    }
                    results.plots = plots;
                }
                Some(Document { content: Content::Graphs(graphs), name, .. }) => {
                    graph_action = graphs::show(ui, name, graphs);
                }
                Some(Document { content: Content::Sizes(sizes), name, path, modified, .. }) => {
                    let saved = path.as_ref().map(|p| format!("Saved as {}", p.display()));
                    graph_action = sizes::show(ui, name, saved.as_deref(), sizes, modified);
                }
                Some(document) => {
                    for text in grid::show(ui, document, active) {
                        self.log(false, text);
                    }
                }
                None => {
                    let text =
                        "No document open. File → Open reads a file; File → New starts an empty table.";
                    ui.centered_and_justified(|ui| ui.weak(text));
                }
            }
            match (graph_action, self.selected) {
                (Some(graphs::Action::Export(format)), Some(i)) => self.export(i, format),
                (Some(graphs::Action::Copy), Some(i)) => {
                    let Some(picture) = self.documents[i].picture() else { return };
                    match graphs::copy(ui.ctx(), picture) {
                        Ok(()) => self.log(false, "Graph copied: paste it in a report"),
                        Err(e) => self.fail("Not copied", e),
                    }
                }
                _ => {}
            }
        });
        self.dialogs(&ctx);
    }
}

/// Segoe UI where Windows has it; egui's own fonts elsewhere.
fn fonts(ctx: &Context) {
    ctx.set_fonts(font_definitions(graphs::font()));
}

fn font_definitions(ui: Option<Vec<u8>>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        // The arrows, which egui's proportional fonts do not have.
        family.push("Hack".into());
        if let Some(bytes) = ui {
            fonts.font_data.insert("ui".into(), std::sync::Arc::new(FontData::from_owned(bytes)));
            family.insert(0, "ui".into());
        }
    }
    fonts
}

/// The letters and the colours of the window.
fn style(ctx: &Context) {
    fonts(ctx);
    ctx.all_styles_mut(|style| {
        for (kind, text) in &mut style.text_styles {
            text.size = match kind {
                TextStyle::Heading => 18.0,
                TextStyle::Small => 11.5,
                _ => 13.5,
            };
        }
    });
    ctx.style_mut_of(Theme::Light, |style| {
        style.visuals.panel_fill = Color32::from_rgb(0xfa, 0xfb, 0xfa);
        style.visuals.selection.bg_fill = Color32::from_rgb(0xd3, 0xec, 0xe2);
        style.visuals.selection.stroke.color = Color32::from_rgb(0x1b, 0x6e, 0x53);
    });
    ctx.style_mut_of(Theme::Dark, |style| {
        style.visuals.selection.bg_fill = Color32::from_rgb(0x1f, 0x4a, 0x3b);
        style.visuals.selection.stroke.color = Color32::from_rgb(0x5c, 0xcf, 0x9f);
    });
}

/// Where the Full Precision choice is kept between sessions.
const FULL_PRECISION_KEY: &str = "full_precision";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        // The same settings folder (theme, window size) for every version.
        viewport: ViewportBuilder::default()
            .with_app_id("OpenUCL")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/openucl.png"))
                    .expect("the icon is a valid PNG"),
            )
            .with_inner_size([1200.0, 780.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        &format!("OpenUCL {}", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|cc| {
            // The theme is the system's, or the one chosen in Edit → Configure Display last time.
            style(&cc.egui_ctx);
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
mod tests {
    use super::*;
    use openucl_data::Cell;

    /// The whole program without a window.
    struct Screen {
        ctx: Context,
        time: f64,
        app: App,
        height: f32,
        letters: ColorImage,
    }

    impl Screen {
        fn new() -> Self {
            Self {
                ctx: Context::default(),
                time: 0.0,
                app: App::default(),
                height: 780.0,
                letters: ColorImage::default(),
            }
        }

        fn draw(&mut self, input: RawInput) -> FullOutput {
            let mut output = self.ctx.run_ui(input, |ui| self.app.draw(ui));
            graphs::keep_letters(&mut output.textures_delta, &mut self.letters);
            output
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
            self.time += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, self.height)));
            let input = RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
            let output = self.draw(input);
            let texts = output.shapes.into_iter().filter_map(|s| match s.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            });
            texts.collect()
        }

        /// Clicks the last text drawn that is, or at least starts, so: the one on top.
        fn click(&mut self, text: &str) {
            // A second apart, or two clicks would be a double click.
            self.time += 1.0;
            let shown = self.frame(vec![]);
            let exact = shown.iter().rev().find(|(t, _)| t == text);
            let found = exact.or_else(|| shown.iter().rev().find(|(t, _)| t.starts_with(text)));
            let pos = found.unwrap_or_else(|| panic!("no {text} in {shown:?}")).1 + vec2(4.0, 5.0);
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![event(true)]);
            self.frame(vec![event(false)]);
            self.frame(vec![]);
        }

        /// Types in the field under `label`, or beside it, in place of its text.
        fn write(&mut self, label: &str, text: &str) {
            let shown = self.frame(vec![]);
            let at = shown.iter().rev().find(|(t, _)| t == label).unwrap_or_else(|| panic!("no {label}")).1;
            let beside = if label.ends_with(" S") { vec2(200.0, 5.0) } else { vec2(20.0, 30.0) };
            self.time += 1.0;
            let click = |pressed| Event::PointerButton {
                pos: at + beside,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(at + beside)]);
            self.frame(vec![click(true)]);
            self.frame(vec![click(false)]);
            let all = Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            };
            self.frame(vec![all, Event::Text(text.into())]);
            self.frame(vec![]);
        }

        /// The window as a picture of the documents.
        fn save(&mut self, name: &str) {
            self.frame(vec![Event::PointerGone]);
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, self.height)));
            // Long after the last click: the animations are over.
            self.time += 5.0;
            let input = RawInput { screen_rect, time: Some(self.time), ..Default::default() };
            let output = self.draw(input);
            let background = self.ctx.global_style().visuals.panel_fill;
            let picture = graphs::raster(&self.ctx, output, &self.letters, background);
            std::fs::write(images().join(name), graphs::png(&picture).unwrap()).unwrap();
        }
    }

    /// Also where Segoe UI is missing.
    #[test]
    fn the_fonts_have_the_signs_of_the_window() {
        for own in [None, graphs::font()] {
            let ctx = Context::default();
            ctx.set_fonts(font_definitions(own));
            let _ = ctx.run_ui(RawInput::default(), |_| {});
            for sign in "▲▼→↑↓≈²·×●…–".chars() {
                assert!(ctx.fonts_mut(|f| f.has_glyph(&FontId::proportional(12.0), sign)), "{sign}");
            }
        }
    }

    #[test]
    fn the_title_bar_takes_the_chosen_theme_again_with_the_focus() {
        let mut screen = Screen::new();
        let mut sent = |theme: ThemePreference, focused: bool| {
            screen.ctx.set_theme(theme);
            let output = screen.draw(RawInput { focused, ..Default::default() });
            let commands = &output.viewport_output[&ViewportId::ROOT].commands;
            commands.iter().any(|c| matches!(c, ViewportCommand::SetTheme(SystemTheme::Light)))
        };
        sent(ThemePreference::Light, false);
        assert!(!sent(ThemePreference::Light, false));
        assert!(sent(ThemePreference::Light, true));
        assert!(!sent(ThemePreference::Light, true));
        sent(ThemePreference::System, false);
        assert!(!sent(ThemePreference::System, true));
    }

    #[test]
    fn from_the_menu_to_the_imputed_column_and_back() {
        let row = |zn: &str, zone: &str| vec![Cell::parse(zn), Cell::parse(zone)];
        let rows = ["<5", "8", "12", "20", "<3", "7", "9", "11"];
        let rows = rows.iter().enumerate().map(|(i, zn)| row(zn, if i < 4 { "A" } else { "B" })).collect();
        let table = Table { columns: vec!["Zn".into(), "Zone".into()], rows, short_rows: vec![] };
        let mut screen = Screen::new();
        let document = Document::new("a.csv".into(), None, None, Content::Data(table.clone()), false);
        screen.app.documents.push(document);
        screen.app.selected = Some(0);
        screen.frame(vec![]);
        for text in [
            "Stats/Sample Sizes",
            "Imputed NDs using ROS Methods",
            "Lognormal ROS",
            "Zn",
            "No groups",
            "Zone: 2",
        ] {
            screen.click(text);
        }
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(t, _)| t.starts_with("Adds 1 column to the data: LnROS_Zn (2 imputed)")));
        screen.click("Add column");
        assert!(screen.app.dialog.is_none());
        let added = screen.app.documents[0].table().unwrap();
        assert_eq!(added.columns, ["Zn", "Zone", "LnROS_Zn"]);
        assert_eq!((added.number(1, 2), added.number(7, 2)), (Some(8.0), Some(11.0)));
        assert!(added.number(0, 2).is_some_and(|v| v < 8.0));
        assert_eq!(screen.app.log.last().unwrap().text, "a.csv: LnROS_Zn added, with 2 imputed nondetects");
        screen.click("Undo");
        assert_eq!(screen.app.documents[0].table(), Some(&table));
        assert!(!screen.app.documents[0].modified);
    }

    /// The sample sizes: no data, one document for every plan, computed as the fields change.
    #[test]
    fn sample_sizes_follow_the_fields() {
        let mut screen = Screen::new();
        screen.height = 1400.0;
        screen.frame(vec![]);
        let has = |screen: &mut Screen, text: &str| {
            let shown = screen.frame(vec![]);
            assert!(shown.iter().any(|(t, _)| t.starts_with(text)), "no {text}: {shown:?}");
        };
        for text in
            ["Stats/Sample Sizes", "DQOs Based Sample Sizes", "Hypothesis Tests", "Single Sample Tests"]
        {
            screen.click(text);
        }
        screen.click("Proportion");
        has(&mut screen, "If the true share is 45%, 87 samples");
        has(&mut screen, "90% asked for: the exact test needs 98");
        assert!(!screen.app.documents[0].modified, "nothing typed yet");
        // The table has the same questions: closed, the only ones are those to choose from.
        screen.click("All three questions");
        screen.click("Is the share below P0?");
        has(&mut screen, "If the true share is 15%, 66 samples");
        assert!(screen.app.documents[0].modified);
        // A gray region that ends below 0%: said under its field, and no graph.
        screen.write("Gray region (Δ)", "0.4");
        has(&mut screen, "Not feasible: P0 − gray region is below 0.");
        has(&mut screen, "Not computed: Not feasible");
        assert!(screen.app.documents[0].picture().unwrap().file(Format::Svg).is_err());
        screen.write("Gray region (Δ)", "0,15");
        screen.write("Samples you have or can take", "50");
        has(&mut screen, "With your 50");
        let svg = screen.app.documents[0].picture().unwrap().file(Format::Svg).unwrap();
        assert!(String::from_utf8(svg).unwrap().contains("your 50"));

        // Each question of every plan keeps under its own title, in one column.
        screen.click("Wilcoxon-Mann-Whitney");
        has(&mut screen, "46 + 46");
        let shown = screen.frame(vec![]);
        let at = |text: &str| shown.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text}")).1;
        let order = ["Question", "What you expect", "Accepted risks", "Your number", "Background", "Export"];
        assert!(order.windows(2).all(|pair| at(pair[0]).y < at(pair[1]).y), "{shown:?}");
        assert!(order.iter().all(|title| (at(title).x - at("Question").x).abs() < 1.0));

        // The menu goes back to the same document, which kept its values.
        for text in ["Stats/Sample Sizes", "DQOs Based Sample Sizes", "Acceptance Sampling"] {
            screen.click(text);
        }
        assert_eq!(screen.app.documents.len(), 1);
        has(&mut screen, "Check 59 items.");
        let file = std::env::temp_dir().join(format!("openucl-{}-sizes", std::process::id()));
        for extension in ["txt", "xlsx"] {
            let file = file.with_extension(extension);
            document::save(&screen.app.documents[0].content, None, &file).unwrap();
            let bytes = std::fs::read(&file).unwrap();
            std::fs::remove_file(&file).unwrap();
            if extension == "txt" {
                let text = String::from_utf8(bytes).unwrap();
                assert_eq!(text.matches("KEY RESULTS").count(), 3, "the plans opened: {text}");
                assert!(text.contains("66") && text.contains("With your 50"), "{text}");
            }
        }
        assert!(document::save(&screen.app.documents[0].content, None, &file.with_extension("png")).is_err());
    }

    /// The titles of the options, each with its own choices under it.
    const GROUPS: [(&str, &[&str]); 9] = [
        ("Distribution", &["Normal", "Gamma", "Lognormal"]),
        ("Scale", &["Linear", "Logarithmic"]),
        ("Bins", &[]),
        ("Fitted curve", &["None", "Normal", "Gamma", "Lognormal"]),
        ("Show", &[]),
        ("Nondetects", &["At the detection limit", "At half of it (DL/2)", "Not shown"]),
        ("Reference lines", &["+ Add a line"]),
        ("Background", &["White", "Dark"]),
        ("Export", &["PNG…"]),
    ];

    /// From the menu to the graph and its options, which never leave their title: one column,
    /// every choice under its own title and before the next one.
    #[test]
    fn graphs_are_drawn_and_their_options_stay_together() {
        for (menu, expected) in [("Box Plot", 6), ("Histogram", 7), ("Q-Q Plots", 6)] {
            let mut screen = open_packed("graphs.csv");
            // Tall enough for every option; in a lower window they scroll.
            screen.height = 1000.0;
            for text in ["Graphs", menu, "With NDs…"] {
                screen.click(text);
            }
            let shown = screen.frame(vec![]);
            assert!(
                shown.iter().any(|(t, _)| t.starts_with("Draws 2 graphs, each with the 3 groups of point")),
                "{shown:?}"
            );
            assert!(!shown.iter().any(|(t, _)| t.starts_with("3 ·")), "the options are beside the graph");
            screen.click("Draw");
            assert!(screen.app.job.is_none() && screen.app.documents.len() == 2);
            screen.frame(vec![]);
            let shown = screen.frame(vec![]);
            assert!(shown.iter().any(|(t, _)| t == "TCE · all groups"), "{shown:?}");
            // The panel is on the right of everything else.
            let left = shown.iter().find(|(t, _)| t == "Show").expect("the options").1.x;
            let panel: Vec<&(String, Pos2)> = shown.iter().filter(|(_, p)| p.x >= left - 1.0).collect();
            let title = |t: &str| GROUPS.iter().find(|(name, _)| *name == t);
            let mut found = 0;
            for (i, (text, at)) in panel.iter().enumerate() {
                let Some((_, choices)) = title(text) else { continue };
                found += 1;
                assert!((at.x - left).abs() < 1.0, "{text} is not in the column");
                let own = panel[i + 1..].iter().take_while(|(t, _)| title(t).is_none());
                let own: Vec<&&(String, Pos2)> = own.collect();
                let mut above = at.y;
                for choice in *choices {
                    let (_, p) = own.iter().find(|(t, _)| t == choice).expect("under its own title");
                    assert!(p.y > above && p.x < left + 40.0, "{choice} of {text}");
                    above = p.y;
                }
            }
            assert_eq!(found, expected, "{menu}: {panel:?}");
        }
    }

    #[test]
    fn a_choice_changes_the_graph_at_once() {
        let mut screen = open_packed("look.csv");
        for text in ["Graphs", "Box Plot", "With NDs…", "Draw"] {
            screen.click(text);
        }
        let has = |screen: &mut Screen, text: &str| screen.frame(vec![]).iter().any(|(t, _)| t == text);
        assert!(has(&mut screen, "nondetects at their detection limit"));
        screen.click("Not shown");
        assert!(has(&mut screen, "nondetects not shown"));
        screen.click("Logarithmic");
        assert!(has(&mut screen, "TCE (log scale)"));
        screen.click("PCE · all groups");
        assert!(has(&mut screen, "PCE (log scale)"));
        screen.click("+ Add a line");
        screen.click("Value");
        screen.frame(vec![Event::Text("5".into())]);
        assert!(has(&mut screen, "Reference line"));
        let path = std::env::temp_dir().join(format!("openucl-{}.svg", std::process::id()));
        let file = |screen: &Screen| {
            document::save(&screen.app.documents[1].content, None, &path).unwrap();
            std::fs::read_to_string(&path).unwrap()
        };
        assert!(file(&screen).contains("PCE by point"));
        // The background is a choice of the graph: the theme of the window does not change it.
        let dark = "fill=\"#191919\"/>";
        screen.ctx.set_theme(Theme::Dark);
        screen.frame(vec![]);
        assert!(!file(&screen).contains(dark));
        screen.ctx.set_theme(Theme::Light);
        screen.click("Dark");
        assert!(file(&screen).contains(dark));
        std::fs::remove_file(&path).unwrap();
        assert!(document::save(&screen.app.documents[1].content, None, "a.xlsx".as_ref()).is_err());
    }

    /// Every entry of the menu opens the same document on its own cell; a cell, a group and the
    /// summary are one click away, and the numbers of the results do not change.
    #[test]
    fn the_goodness_of_fit_is_one_document() {
        let mut screen = open_packed("fit.csv");
        screen.height = 1500.0;
        let has = |screen: &mut Screen, text: &str| {
            screen.frame(vec![]);
            let shown = screen.frame(vec![]);
            let last = &shown[shown.len().saturating_sub(60)..];
            assert!(shown.iter().any(|(t, _)| t.starts_with(text)), "no {text} in {last:?}");
        };
        for text in ["Statistical Tests", "Goodness-of-Fit Tests", "With NDs", "Log-ROS Estimates", "Gamma…"]
        {
            screen.click(text);
        }
        has(&mut screen, "Goodness of fit · gamma · Log ROS");
        screen.click("Compute");
        wait(&mut screen, 2);
        // The groups together, on the cell asked for.
        has(&mut screen, "TCE by point: gamma Q-Q plot");
        has(&mut screen, "nondetects imputed with lognormal ROS");
        has(&mut screen, "TCE · 1.10 · Gamma · Log ROS: fits");
        has(&mut screen, "Imputed values follow");
        // Alone: its table, and the detects with the quantiles that count the nondetects.
        screen.click("      1.10");
        has(&mut screen, "PCE · 1.10: gamma Q-Q plot");
        screen.click("TCE · all groups");
        let Content::Results(results) = &mut screen.app.documents[1].content else { panic!("results") };
        let Some(Plots::Fit(fit)) = results.plots.as_deref_mut() else { panic!("goodness of fit") };
        fit.graphs.shown = fit.graphs.entries.iter().position(|e| e.title == "TCE · 1.10").unwrap();
        has(&mut screen, "Click a cell");
        for name in ["Detects only", "Normal ROS", "Gamma ROS", "Log ROS", "DL/2", "DL"] {
            has(&mut screen, name);
        }
        screen.click("Detects only (recommended)");
        screen.click("Counting the nondetects");
        has(&mut screen, "detects only, quantiles that count the nondetects");
        has(&mut screen, "The plot counts the nondetects in the quantiles");
        // The summary follows the choice of the nondetects.
        screen.click("Summary");
        has(&mut screen, "lognormal");
        screen.click("Normal ROS");
        has(&mut screen, "normal nros");
        has(&mut screen, "not defined");
        // The last row is the one that has too few values.
        screen.click("PCE");
        has(&mut screen, "PCE · W3");
        has(&mut screen, "No result: fewer than 3 detects");
        let file = std::env::temp_dir().join(format!("openucl-{}-fit.txt", std::process::id()));
        document::save(&screen.app.documents[1].content, None, &file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(
            text.contains("GOODNESS OF FIT BY TREATMENT") && text.contains("fewer than 3 detects"),
            "{text}"
        );
        assert!(screen.app.documents[1].picture().unwrap().file(Format::Svg).unwrap().starts_with(b"<svg"));

        // GOF Statistics opens on the summary; counted as detected, nothing on the nondetects.
        screen.click("openucl-");
        for text in
            ["Statistical Tests", "Goodness-of-Fit Tests", "Full (w/o NDs)", "GOF Statistics…", "Compute"]
        {
            screen.click(text);
        }
        wait(&mut screen, 3);
        has(&mut screen, "Click a row to open its sheet");
        let shown = screen.frame(vec![]);
        assert!(!shown.iter().any(|(t, _)| t.contains("ROS")), "{shown:?}");
    }

    /// Every entry opens the same document on its own view; the choices beside the graph change it,
    /// and the results do not change with them.
    #[test]
    fn the_trend_is_one_document() {
        let mut screen = open_packed("trend.csv");
        screen.height = 1500.0;
        let has = |screen: &mut Screen, text: &str| {
            screen.frame(vec![]);
            let shown = screen.frame(vec![]);
            let last = &shown[shown.len().saturating_sub(60)..];
            assert!(shown.iter().any(|(t, _)| t.starts_with(text)), "no {text} in {last:?}");
        };
        let hasnt = |screen: &mut Screen, text: &str| {
            screen.frame(vec![]);
            assert!(!screen.frame(vec![]).iter().any(|(t, _)| t.starts_with(text)), "{text}");
        };
        for text in ["Statistical Tests", "Trend Analysis", "Time Series Plot…"] {
            screen.click(text);
        }
        has(&mut screen, "Trend · time series plot");
        has(&mut screen, "Events numbered from");
        screen.click("Compute");
        wait(&mut screen, 2);
        has(&mut screen, "TCE by point");
        has(&mut screen, "point 1.10: ");
        has(&mut screen, "Choose a group on the left");
        hasnt(&mut screen, "S and p");
        screen.click("One panel each");
        screen.click("Least squares (OLS)");
        screen.click("OLS: confidence");
        has(&mut screen, "95% confidence of the line");
        // One series: its key results, the tables, the residuals.
        screen.click("      point 1.10");
        has(&mut screen, "Theil-Sen slope per event");
        has(&mut screen, "Mann-Kendall trend test");
        screen.click("Residuals of the OLS line");
        has(&mut screen, "Normal Q-Q · Shapiro-Wilk p = ");
        screen.click("Dark");
        let svg = screen.app.documents[1].picture().unwrap().file(Format::Svg).unwrap();
        assert!(String::from_utf8(svg).unwrap().contains("residuals of the OLS line"));
        screen.click("Summary");
        has(&mut screen, "values in time");
        // Two values: no trend, but still a graph that says why.
        screen.click("W3");
        has(&mut screen, "PCE · W3");
        has(&mut screen, "No graph: W3: no trend: ");
        let file = std::env::temp_dir().join(format!("openucl-{}-trend.txt", std::process::id()));
        document::save(&screen.app.documents[1].content, None, &file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(text.contains("VALUES, ESTIMATES AND RESIDUALS"), "{text}");
        screen.click("openucl-");
        for text in ["Statistical Tests", "OLS Regression…", "Compute"] {
            screen.click(text);
        }
        wait(&mut screen, 3);
        has(&mut screen, "95% prediction of a value");
        hasnt(&mut screen, "Theil-Sen from");
    }

    /// Three wells, two parameters, and one row to correct.
    const PACKED: &str = "point;parameter;values\n\
        1.10;TCE;\"0.5;1.2;0.8;<0.5;2.1;3.3;1.9;2.4\"\n\
        1.1;TCE;\"<0.5;0.9;1.4;2.2;1.1;0.7;1.8\"\n\
        W3;TCE;\"3.1;2.5;4.8;6.2 J;1.7;2.9;3.8;5.1\"\n\
        1.10;PCE;\"4.0;4.5;5.1;4.2;3.8;4.9\"\n\
        1.1;PCE;\"<0.7;0.9;1.4;1.1;0.8;1.6\"\n\
        W3;PCE;\"12.0;15.5\"\n";

    /// The pictures of the window in docs/graphs.md: the program itself, drawn without a window.
    /// See `docs_pictures` in graphs.rs, which makes the others.
    #[test]
    #[ignore = "writes docs/images from the ProUCL sample files (PROUCL_DATA)"]
    fn docs_pictures_of_the_window() {
        let file = "Zn-Cu-two-zones-NDs.xls";
        let mut screen = with_sample(file);
        for text in ["Graphs", "Box Plot", "With NDs…", "Select all", "No groups", "Zone: 2"] {
            screen.click(text);
        }
        screen.save("window-dialog.png");
        screen.click("Draw");
        screen.click("Zn · all groups");
        screen.save("window-box-plot.png");
        screen.click(file);
        for text in ["Graphs", "Histogram", "With NDs…", "Select all", "No groups", "Zone: 2", "Draw"] {
            screen.click(text);
        }
        for text in ["Zn · all groups", "Lognormal"] {
            screen.click(text);
        }
        screen.save("window-histogram.png");
        screen.click(file);
        for text in ["Statistical Tests", "Goodness-of-Fit Tests", "With NDs", "GOF Statistics…"] {
            screen.click(text);
        }
        for text in ["Select all", "No groups", "Zone: 2", "Compute"] {
            screen.click(text);
        }
        wait(&mut screen, 4);
        screen.save("window-gof-summary.png");
        screen.click("Zn · all groups");
        screen.click("Lognormal");
        screen.height = 1080.0;
        screen.frame(vec![]);
        screen.click("Log ROS");
        screen.save("window-gof-groups.png");
        screen.click("      Basin Trough");
        screen.save("window-gof.png");
        screen.height = 860.0;
        screen.click("Histogram · Cu");
        // The theme of the window leaves the graph white.
        screen.ctx.set_theme(Theme::Dark);
        screen.save("window-dark.png");
    }

    /// The pictures of the trends, exported and in the window.
    #[test]
    #[ignore = "writes docs/images from the ProUCL sample files (PROUCL_DATA)"]
    fn docs_pictures_of_the_trends() {
        let export = |screen: &Screen, name: &str| {
            let file = screen.app.documents[1].picture().unwrap().file(Format::Png).unwrap();
            std::fs::write(images().join(name), file).unwrap();
        };
        let mut wells = with_sample("MW-1-8-9.xls");
        for text in ["Statistical Tests", "Trend Analysis", "Theil-Sen…", "Mn-GW", "No groups", "Well ID: 3"]
        {
            wells.click(text);
        }
        for text in ["None: the rows in file order", "index"] {
            wells.click(text);
        }
        wells.click("Compute");
        wait(&mut wells, 2);
        wells.click("One panel each");
        export(&wells, "trend-wells.png");
        wells.click("Summary");
        wells.save("window-trend-summary.png");

        let mut dates = with_sample("Trend data-with missing.xls");
        for text in
            ["Statistical Tests", "OLS Regression…", "U (mg/L)", "None: the rows in file order", "Date"]
        {
            dates.click(text);
        }
        dates.click("Compute");
        wait(&mut dates, 2);
        dates.height = 1000.0;
        dates.frame(vec![]);
        dates.click("Theil-Sen");
        dates.save("window-trend.png");

        let mut well = with_sample("Trend-MW-28-Real-data.xls");
        for text in ["Statistical Tests", "OLS Regression…", "MW-28", "None: the rows in file order"] {
            well.click(text);
        }
        for text in ["Time (days)-6", "Compute"] {
            well.click(text);
        }
        wait(&mut well, 2);
        well.click("Theil-Sen");
        export(&well, "trend.png");
        well.click("Residuals of the OLS line");
        export(&well, "trend-residuals.png");
    }

    /// The sample sizes, which need no file.
    #[test]
    #[ignore = "writes docs/images"]
    fn docs_picture_of_the_sample_sizes() {
        let mut screen = Screen::new();
        style(&screen.ctx);
        screen.ctx.set_pixels_per_point(1.5);
        screen.ctx.set_theme(Theme::Light);
        screen.height = 1150.0;
        screen.frame(vec![]);
        for text in
            ["Stats/Sample Sizes", "DQOs Based Sample Sizes", "Hypothesis Tests", "Single Sample Tests"]
        {
            screen.click(text);
        }
        screen.click("t Test");
        screen.write("Samples you have or can take", "12");
        screen.save("window-sample-sizes.png");
    }

    /// The question of a test, from the menu to the sheet.
    #[test]
    #[ignore = "writes docs/images from the ProUCL sample files (PROUCL_DATA)"]
    fn docs_picture_of_a_test() {
        let mut screen = with_sample("SuperFund.xls");
        for text in ["Statistical Tests", "Single Sample Hypothesis", "Full (w/o NDs)", "t-Test…", "Aluminum"]
        {
            screen.click(text);
        }
        screen.click("Does the mean exceed");
        screen.write("Action level", "8000");
        screen.write("Substantial difference S", "1000");
        screen.save("window-test.png");
        screen.click("Compute");
        wait(&mut screen, 2);
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(t, _)| t == "Not shown below 9000"), "{shown:?}");
    }

    fn images() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/images")
    }

    /// The window as in the pictures, with one of ProUCL's sample files open.
    fn with_sample(file: &str) -> Screen {
        let folder = std::env::var("PROUCL_DATA").expect("PROUCL_DATA is the folder of the sample files");
        let table =
            Table::read(&Path::new(&folder).join(file), &openucl_data::TableOptions::default()).unwrap();
        let mut screen = Screen::new();
        style(&screen.ctx);
        // As sharp as on a screen at 150%.
        screen.ctx.set_pixels_per_point(1.5);
        screen.ctx.set_theme(Theme::Light);
        screen.height = 860.0;
        screen.app.documents.push(Document::new(file.into(), None, None, Content::Data(table), false));
        screen.app.selected = Some(0);
        screen.frame(vec![]);
        screen
    }

    fn open_packed(file: &str) -> Screen {
        let path = std::env::temp_dir().join(format!("openucl-{}-{file}", std::process::id()));
        std::fs::write(&path, PACKED).unwrap();
        let mut screen = Screen::new();
        screen.app.open(path.clone());
        std::fs::remove_file(path).unwrap();
        screen.frame(vec![]);
        screen
    }

    fn wait(screen: &mut Screen, documents: usize) {
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            screen.frame(vec![]);
            if screen.app.documents.len() == documents {
                return;
            }
        }
        panic!("no result: {:?}", screen.app.log.last().map(|l| &l.text));
    }

    #[test]
    fn a_packed_file_is_computed_and_summarised() {
        let mut screen = open_packed("batch.csv");
        let document = &screen.app.documents[0];
        assert!(document.packed);
        assert_eq!(document.check.packed.as_deref(), Some("5 series: 3 points, 2 parameters"));
        assert_eq!(document.check.title(), "Data check: 1 row left out");
        assert!(document.check.notes[0].contains("Row 3 left out: '6.2 J' is not a valid number"));

        // Every parameter is ticked; the row left out does not stop the others.
        for text in ["UCLs/EPCs", "With NDs", "All..."] {
            screen.click(text.trim_end_matches('.'));
        }
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(t, _)| t.starts_with("Computes 5 results: 2 parameters")), "{shown:?}");
        assert!(!shown.iter().any(|(t, _)| t == "Nonparametric…"), "the menu is closed: {shown:?}");
        screen.click("Compute");
        wait(&mut screen, 2);
        let names = |screen: &Screen| {
            let Content::Results(r) = &screen.app.documents[1].content else { panic!("results") };
            (r.shown, r.items.iter().map(|i| (i.name.clone(), i.outcome.is_ok())).collect::<Vec<_>>())
        };
        let (open, items) = names(&screen);
        assert_eq!(open, None, "opens on the summary");
        let Content::Results(r) = &screen.app.documents[1].content else { panic!("results") };
        let left_out = ("rows left out", "1 of 6, not readable: row 3".to_string());
        assert!(r.info.contains(&left_out), "{:?}", r.info);
        // Two wells that a number would make one, and a series too short reported in its row.
        let expected = [
            ("TCE · 1.10", true),
            ("TCE · 1.1", true),
            ("PCE · 1.10", true),
            ("PCE · 1.1", true),
            ("PCE · W3", false),
        ];
        assert_eq!(items, expected.map(|(n, ok)| (n.to_string(), ok)));
        let first = |screen: &mut Screen| {
            let shown = screen.frame(vec![]);
            let head = shown.iter().find(|(t, _)| t.starts_with("recommended ucl")).expect("the column").1;
            let below = shown.iter().filter(|(_, p)| p.x > head.x - 4.0 && p.y > head.y + 10.0);
            let cell = below.filter(|(t, _)| t.parse::<f64>().is_ok());
            cell.min_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)))
                .expect("a cell")
                .0
                .clone()
        };
        assert_eq!(first(&mut screen), "2.26855");
        screen.click("recommended ucl");
        assert_eq!(first(&mut screen), "1.38097", "from the smallest");
        screen.click("recommended ucl");
        assert_eq!(first(&mut screen), "4.83747", "from the largest");
        screen.click("No result 1");
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(t, _)| t.starts_with("no result: ")), "{shown:?}");
        screen.click("All 5");
        screen.click("4.83747");
        assert_eq!(names(&screen).0, Some(2), "a click on a row opens its sheet");
        screen.click("Summary");
        assert_eq!(names(&screen).0, None);

        // Read as ordinary columns there is nothing to compute, and back.
        screen.app.selected = Some(0);
        screen.click("Ordinary columns");
        assert!(!screen.app.documents[0].packed);
        screen.click("One series per row");
        assert!(screen.app.documents[0].packed && !screen.app.documents[0].modified);

        // The row corrected in the grid joins the others.
        let document = &mut screen.app.documents[0];
        let corrected = document.change(|table| {
            table.set(2, 2, "3.1;2.5;4.8;6.2;1.7;2.9;3.8;5.1", false);
            Ok(())
        });
        assert_eq!(corrected, Ok(()));
        assert_eq!(document.check.packed.as_deref(), Some("6 series: 3 points, 2 parameters"));
        assert!(document.check.notes.is_empty());
    }

    #[test]
    fn the_points_of_a_packed_file_are_compared() {
        let mut screen = open_packed("compare.csv");
        for text in ["Statistical Tests", "Oneway ANOVA", "Classical…"] {
            screen.click(text);
        }
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(t, _)| t == "ANOVA compares the 3 points"), "{shown:?}");
        screen.click("Compute");
        wait(&mut screen, 2);
        let Content::Results(r) = &screen.app.documents[1].content else { panic!("results") };
        assert_eq!(r.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["TCE", "PCE"]);
        assert!(r.items.iter().all(|i| i.outcome.is_ok()));
        // Columns of imputed values have no place beside a list of values.
        screen.app.selected = Some(0);
        for text in ["Stats/Sample Sizes", "Imputed NDs using ROS Methods", "Lognormal ROS"] {
            screen.click(text);
        }
        assert!(
            matches!(&screen.app.dialog, Some(Dialog::Error { title, .. }) if title == "Not for this layout")
        );
    }

    #[test]
    fn a_new_document_is_typed_and_computed() {
        let mut screen = Screen::new();
        screen.frame(vec![]);
        screen.click("File");
        screen.click("New");
        assert_eq!(screen.app.documents[0].name, "Untitled");
        let text = "Zn\n1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        screen.frame(vec![Event::Paste(text.into())]);
        assert_eq!(screen.app.documents[0].table().unwrap().rows.len(), 9);
        // Asking for a module keeps what is being typed.
        screen.frame(vec![Event::Text("4".into())]);
        screen.frame(vec![]);
        for text in ["UCLs/EPCs", "Full (w/o NDs)", "All"] {
            screen.click(text);
        }
        assert_eq!(screen.app.documents[0].table().unwrap().number(0, 0), Some(4.0));
        screen.click("Zn");
        screen.click("Compute");
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            screen.frame(vec![]);
            if screen.app.documents.len() > 1 {
                break;
            }
        }
        let Content::Results(results) = &screen.app.documents[1].content else { panic!("results") };
        assert!(results.items[0].outcome.is_ok());
        assert!(results.info[0].1.contains("Untitled (not saved)"), "{:?}", results.info);
        let top = |shown: Vec<(String, Pos2)>| {
            shown.iter().find(|(t, _)| t.starts_with("Suggested")).map(|(_, p)| p.y)
        };
        let tops: Vec<_> = (0..12).map(|_| top(screen.frame(vec![]))).collect();
        assert!(
            tops.iter().all(|y| *y == tops[0] && y.is_some_and(|y| y > 100.0)),
            "opens at the top: {tops:?}"
        );
    }
}
