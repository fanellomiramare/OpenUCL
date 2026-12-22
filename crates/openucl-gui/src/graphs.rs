//! The graphs of a document: their index on the left, the figure with its numbers in the
//! middle, the options on the right, that change it at once.

use std::cell::OnceCell;

use eframe::egui::*;
use openucl_core::trend::Trend;
use openucl_data::Series;
use openucl_report::Focus;
use openucl_report::figure::{self, Figure, Ink, Point, SERIES};
use openucl_report::graph::{Drawing, Group, Kind, Look, Nondetects, Subject, draw};

use crate::document::{Format, Item};
use crate::{amber, red, title};

/// The graphs of one kind on the variables of a data document.
#[derive(Clone)]
pub struct Graphs {
    pub kind: Kind,
    /// The name of the data, for the figure.
    pub file: String,
    /// The group column.
    pub by: Option<String>,
    /// Nondetects are in the data and the user chose to ignore them.
    pub ignored: bool,
    /// The digits of the numbers.
    pub digits: usize,
    /// Each variable with its groups; without a group column, a single one.
    pub variables: Vec<(String, Vec<Series>)>,
    pub entries: Vec<Entry>,
    pub shown: usize,
    pub look: Look,
    /// The background of the graph, on the screen and in the files. It is a choice of its own: the
    /// theme of the window does not change it.
    pub dark: bool,
    /// The reference lines as they are written, for each variable and, last, for the graph with
    /// all of them: a limit of one says nothing on another.
    lines: Vec<Vec<(String, String)>>,
    /// The trend of each series, computed when its graph is first drawn.
    trends: Vec<Vec<OnceCell<Result<Trend, String>>>>,
    /// The figure on the screen, and what it was drawn from.
    drawn: Option<(usize, Look, f64, Result<Drawing, String>)>,
}

/// A graph of the index.
#[derive(Clone)]
pub struct Entry {
    pub title: String,
    /// None: every variable.
    pub variable: Option<usize>,
    /// None: every group.
    pub group: Option<usize>,
}

impl Graphs {
    pub fn new(
        kind: Kind,
        file: String,
        by: Option<String>,
        ignored: bool,
        digits: usize,
        variables: Vec<(String, Vec<Series>)>,
    ) -> Self {
        let mut entries = Vec::new();
        let by_text = by.as_ref().map(|b| format!(" by {b}")).unwrap_or_default();
        if variables.len() > 1 {
            let names: Vec<&str> = variables.iter().map(|(name, _)| name.as_str()).collect();
            let title = format!("{}{by_text}", names.join(", "));
            entries.push(Entry { title, variable: None, group: None });
        }
        for (i, (name, groups)) in variables.iter().enumerate() {
            entries.push(Entry { title: format!("{name}{by_text}"), variable: Some(i), group: None });
            if by.is_some() && groups.len() > 1 {
                entries.extend((0..groups.len()).map(|g| Entry {
                    title: format!("{name} · {}", group_name(kind, by.as_deref(), &groups[g])),
                    variable: Some(i),
                    group: Some(g),
                }));
            }
        }
        // It opens on the first variable: different ones may have different units.
        let shown = usize::from(variables.len() > 1);
        let lines = vec![Vec::new(); variables.len() + 1];
        let look = Look::default();
        let trends = variables.iter().map(|(_, groups)| vec![OnceCell::new(); groups.len()]).collect();
        Self {
            kind,
            file,
            by,
            ignored,
            digits,
            variables,
            entries,
            shown,
            look,
            dark: false,
            lines,
            trends,
            drawn: None,
        }
    }

    /// The graphs, without counting the one of all the variables and the ones of single groups.
    pub fn count(&self) -> usize {
        self.variables.len()
    }

    /// "Box plot - Zn by Zone"
    pub fn file_stem(&self) -> String {
        format!("{} - {}", self.kind.label(), self.entries[self.shown].title.replace(" · ", " - "))
    }

    /// The results of an entry of the index: one series, or the groups of a variable.
    pub fn items(&self, entry: &Entry) -> std::ops::Range<usize> {
        let variable = entry.variable.unwrap_or(0);
        let first: usize = self.variables[..variable].iter().map(|(_, groups)| groups.len()).sum();
        match entry.group {
            Some(group) => first + group..first + group + 1,
            None => first..first + self.variables[variable].1.len(),
        }
    }

    /// Shows the entry with that result alone.
    pub fn open(&mut self, item: usize) {
        let own = |entry: &Entry| entry.variable.is_some() && self.items(entry) == (item..item + 1);
        if let Some(entry) = self.entries.iter().position(own) {
            self.shown = entry;
        }
    }

    /// Whether the scale in use is logarithmic, and whether it can be.
    pub fn scale(&self) -> (bool, bool) {
        match &self.drawn {
            Some((.., Ok(drawing))) => (drawing.log, drawing.can_log),
            _ => (false, true),
        }
    }

    fn lines_shown(&self) -> usize {
        self.entries[self.shown].variable.unwrap_or(self.variables.len())
    }

    /// Draws the graph shown, unless nothing changed.
    fn update(&mut self, width: f64) {
        let lines = &self.lines[self.lines_shown()];
        let written = lines.iter().filter_map(|(name, value)| {
            let name = if name.trim().is_empty() { "Reference line" } else { name.trim() };
            Some((name.to_string(), number(value)?))
        });
        self.look.marks = written.collect();
        if let Some((shown, look, at, _)) = &self.drawn
            && (*shown, look, *at) == (self.shown, &self.look, width)
        {
            return;
        }
        let entry = &self.entries[self.shown];
        let every = entry.variable.is_none();
        let mut groups = Vec::new();
        for (v, (variable, all)) in self.variables.iter().enumerate() {
            if entry.variable.is_some_and(|only| only != v) {
                continue;
            }
            for (g, series) in all.iter().enumerate() {
                if entry.group.is_some_and(|only| only != g) {
                    continue;
                }
                let name = match (self.by.is_some(), every) {
                    (false, _) => variable.clone(),
                    (true, false) => group_name(self.kind, self.by.as_deref(), series),
                    (true, true) => format!("{variable} · {}", series.point),
                };
                // A group keeps its colour in every graph, but for one that has it twice.
                let color = match (self.by.is_some(), every && self.kind == Kind::QqPlot) {
                    (false, _) => v,
                    (true, true) => groups.len(),
                    (true, false) => g,
                };
                let fit = || openucl_report::trend::compute(series, self.look.trend.alpha);
                let trend = (self.kind == Kind::Trend).then(|| self.trends[v][g].get_or_init(fit));
                groups.push(Group { name, color, series, trend });
            }
        }
        let axis = entry.variable.map_or("Value", |v| self.variables[v].0.as_str());
        let (title, file, ignored) = (entry.title.as_str(), self.file.as_str(), self.ignored);
        openucl_report::set_digits(self.digits);
        let drawing = draw(self.kind, &Subject { title, axis, file, ignored, width }, &groups, &self.look);
        openucl_report::set_digits(6);
        self.drawn = Some((self.shown, self.look.clone(), width, drawing));
    }

    fn figure(&self) -> Result<&Figure, String> {
        match &self.drawn {
            Some((.., Ok(drawing))) => Ok(&drawing.figure),
            Some((.., Err(problem))) => Err(problem.clone()),
            None => Err("the graph is not drawn yet".into()),
        }
    }

    pub fn picture(&self) -> Picture {
        Picture { figure: self.figure().cloned(), dark: self.dark, stem: self.file_stem() }
    }
}

/// The graph on the screen, ready to be exported.
pub struct Picture {
    /// Or why there is none.
    pub figure: Result<Figure, String>,
    pub dark: bool,
    /// The name of its file, without the extension.
    pub stem: String,
}

impl Picture {
    pub fn file(&self, format: Format) -> Result<Vec<u8>, String> {
        let figure = self.figure.as_ref().map_err(String::clone)?;
        if format == Format::Svg {
            Ok(figure.svg(self.dark).into_bytes())
        } else {
            png(&picture(figure, self.dark))
        }
    }
}

/// The name of a group; in the trends, which have no axis with the groups, a number says of what.
fn group_name(kind: Kind, by: Option<&str>, series: &Series) -> String {
    match by {
        Some(by) if kind == Kind::Trend && series.point.parse::<f64>().is_ok() => {
            format!("{by} {}", series.point)
        }
        _ => series.point.clone(),
    }
}

/// Accepts a decimal comma as well as a point.
fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

pub enum Action {
    Export(Format),
    Copy,
}

pub fn show(ui: &mut Ui, name: &str, graphs: &mut Graphs) -> Option<Action> {
    title(ui, name);
    let mut action = None;
    if graphs.entries.len() > 1 {
        Panel::left("graphs index").resizable(true).default_size(150.0).show(ui, |ui| {
            ui.weak("Graphs");
            let height = ui.spacing().interact_size.y;
            let rows = graphs.entries.len();
            ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, height, rows, |ui, visible| {
                for i in visible {
                    let entry = &graphs.entries[i];
                    let of = |v: usize| graphs.variables[v].0.as_str();
                    let text = match (entry.variable, entry.group) {
                        (None, _) => "All variables".to_string(),
                        (Some(v), Some(g)) => format!("      {}", graphs.variables[v].1[g].point),
                        (Some(v), None) if graphs.by.is_some() => format!("{} · all groups", of(v)),
                        (Some(v), None) => of(v).to_string(),
                    };
                    let button = Button::selectable(graphs.shown == i, text).truncate();
                    if ui.add(button).on_hover_text(&entry.title).clicked() {
                        graphs.shown = i;
                    }
                }
            });
        });
    }
    Panel::right("graph options").resizable(false).exact_size(214.0).show(ui, |ui| {
        // Always in sight, however many the options are.
        let frame = Frame::new().inner_margin(Margin { top: 6, ..Margin::ZERO });
        let bottom = Panel::bottom("graph export").show_separator_line(false).frame(frame);
        bottom.show(ui, |ui| action = export(ui));
        // One column: a title and its choices are always together, one under the other.
        ui.spacing_mut().scroll = style::ScrollStyle::solid();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| options(ui, graphs));
    });
    CentralPanel::default().show(ui, |ui| {
        ScrollArea::both().id_salt((name, graphs.shown)).auto_shrink([false, false]).show(ui, |ui| {
            graph(ui, graphs);
        });
    });
    action
}

/// The index of the results that have graphs; None in `shown` is the summary.
pub fn index(ui: &mut Ui, graphs: &mut Graphs, items: &[Item], shown: &mut Option<usize>) {
    Panel::left("results index").resizable(true).default_size(150.0).show(ui, |ui| {
        ui.weak("Results");
        if items.len() > 1 && ui.add(Button::selectable(shown.is_none(), "Summary")).clicked() {
            *shown = None;
        }
        // Without the graph of every variable together: they are different quantities.
        let entries = &graphs.entries;
        let first = entries.iter().take_while(|e| e.variable.is_none()).count();
        let height = ui.spacing().interact_size.y;
        let rows = entries.len() - first;
        ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, height, rows, |ui, visible| {
            for i in visible.map(|i| i + first) {
                let entry = &graphs.entries[i];
                let (variable, groups) = &graphs.variables[entry.variable.unwrap_or(0)];
                let text = match entry.group {
                    Some(group) => {
                        format!("      {}", group_name(graphs.kind, graphs.by.as_deref(), &groups[group]))
                    }
                    None if groups.len() > 1 => format!("{variable} · all groups"),
                    None => entry.title.clone(),
                };
                let failed = entry.group.is_some() || groups.len() == 1;
                let failed =
                    failed && items.get(graphs.items(entry).start).is_some_and(|i| i.outcome.is_err());
                let text = if failed { RichText::new(text).color(red(ui)) } else { RichText::new(text) };
                let chosen = shown.is_some() && graphs.shown == i;
                let button = ui.add(Button::selectable(chosen, text).truncate());
                if button.on_hover_text(&entry.title).clicked() {
                    (graphs.shown, *shown) = (i, Some(0));
                }
            }
        });
    });
}

/// The graph shown with its numbers, or why there is none.
pub fn graph(ui: &mut Ui, graphs: &mut Graphs) {
    // Whole steps, so that dragging a border does not draw at every pixel.
    let room = (f64::from(ui.available_width()) / 10.0).floor() * 10.0;
    graphs.update(room.clamp(openucl_report::graph::NARROWEST, 1000.0));
    match &graphs.drawn {
        Some((.., Ok(drawing))) => {
            paint(ui, &drawing.figure, graphs.dark);
            numbers(ui, drawing, graphs.dark);
        }
        Some((.., Err(problem))) => {
            ui.add(Label::new(RichText::new(format!("No graph: {problem}")).color(red(ui))).wrap());
        }
        None => {}
    }
}

fn color(ink: Ink, opacity: f64, dark: bool) -> Color32 {
    let [r, g, b] = ink.rgb(dark);
    Color32::from_rgba_unmultiplied(r, g, b, (255.0 * opacity).round() as u8)
}

/// The figure as in the files, and what is under the mouse.
pub fn paint(ui: &mut Ui, figure: &Figure, dark: bool) {
    let (rect, response) = ui.allocate_exact_size(size(figure), Sense::hover());
    paint_at(&ui.painter_at(rect), rect, figure, dark);
    if let Some(mouse) = response.hover_pos() {
        let mouse = mouse - rect.min;
        if let Some(text) = figure.tip_at([f64::from(mouse.x), f64::from(mouse.y)]) {
            response.on_hover_text_at_pointer(text);
        }
    }
}

fn size(figure: &Figure) -> Vec2 {
    vec2(figure.width as f32, figure.height as f32)
}

fn paint_at(painter: &Painter, rect: Rect, figure: &Figure, dark: bool) {
    painter.rect_filled(rect, 0.0, color(Ink::Surface, 1.0, dark));
    let at = |p: &Point| rect.min + vec2(p[0] as f32, p[1] as f32);
    let line = |(ink, width): figure::Stroke| Stroke::new(width as f32, color(ink, 1.0, dark));
    let fill = |(ink, opacity): figure::Fill| color(ink, opacity, dark);
    for shape in &figure.shapes {
        match shape {
            figure::Shape::Line { from, to, stroke, dash: None } => {
                painter.line_segment([at(from), at(to)], line(*stroke));
            }
            figure::Shape::Line { from, to, stroke, dash: Some([on, off]) } => {
                let points = [at(from), at(to)];
                painter.extend(Shape::dashed_line(&points, line(*stroke), *on as f32, *off as f32));
            }
            figure::Shape::Curve { points, stroke } => {
                painter.line(points.iter().map(at).collect(), line(*stroke));
            }
            figure::Shape::Rect { min, max, radius, fill: f, stroke } => {
                let area = Rect::from_min_max(at(min), at(max));
                let stroke = stroke.map_or(Stroke::NONE, line);
                painter.rect(area, *radius as f32, fill(*f), stroke, StrokeKind::Middle);
            }
            figure::Shape::Circle { center, radius, fill: f, stroke } => {
                painter.circle(at(center), *radius as f32, fill(*f), line(*stroke));
            }
            figure::Shape::Polygon { points, fill: f, stroke } => {
                let points = points.iter().map(at).collect();
                painter.add(Shape::convex_polygon(points, fill(*f), line(*stroke)));
            }
            figure::Shape::Band { upper, lower, fill: f } => {
                // Not convex: a strip of triangles.
                let mut mesh = Mesh::default();
                for (i, (a, b)) in upper.iter().zip(lower).enumerate() {
                    mesh.colored_vertex(at(a), fill(*f));
                    mesh.colored_vertex(at(b), fill(*f));
                    if i > 0 {
                        let k = 2 * i as u32;
                        mesh.add_triangle(k - 2, k - 1, k);
                        mesh.add_triangle(k - 1, k, k + 1);
                    }
                }
                painter.add(mesh);
            }
            figure::Shape::Text(text) => {
                let font = FontId::proportional(text.size as f32);
                let write = |offset: Vec2, ink: Ink| {
                    let ink = color(ink, 1.0, dark);
                    let galley = painter.layout_no_wrap(text.text.clone(), font.clone(), ink);
                    let anchor = match text.align {
                        figure::Align::Start => Align2::LEFT_CENTER,
                        figure::Align::Middle => Align2::CENTER_CENTER,
                        figure::Align::End => Align2::RIGHT_CENTER,
                    };
                    let place = at(&text.at) + offset;
                    if text.vertical {
                        // Turned around its centre.
                        let shape = epaint::TextShape::new(place - galley.size() / 2.0, galley, ink);
                        let turn = -std::f32::consts::FRAC_PI_2;
                        painter.add(shape.with_angle_and_anchor(turn, Align2::CENTER_CENTER));
                    } else {
                        painter.galley(anchor.anchor_size(place, galley.size()).min, galley, ink);
                    }
                };
                if text.halo {
                    for (x, y) in [(-1.3, 0.0), (1.3, 0.0), (0.0, -1.3), (0.0, 1.3), (-1.0, -1.0), (1.0, 1.0)]
                    {
                        write(vec2(x, y), Ink::Surface);
                    }
                }
                write(Vec2::ZERO, text.ink);
            }
        }
    }
}

/// The numbers of the figure, series by series.
fn numbers(ui: &mut Ui, drawing: &Drawing, dark: bool) {
    ui.add_space(8.0);
    // The trend of one series has its numbers in the results.
    if !drawing.rows.is_empty() {
        rows(ui, drawing, dark);
    }
    for note in &drawing.notes {
        ui.add(Label::new(RichText::new(note).color(amber(ui))).wrap());
    }
    ui.add_space(8.0);
}

fn rows(ui: &mut Ui, drawing: &Drawing, dark: bool) {
    Grid::new("graph numbers").striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
        for (i, column) in drawing.columns.iter().enumerate() {
            let name = RichText::new(*column).strong();
            match i {
                0 => ui.label(name),
                _ => ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(name)).inner,
            };
        }
        ui.end_row();
        for (series, cells) in &drawing.rows {
            for (i, cell) in cells.iter().enumerate() {
                if i == 0 {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        let ink = Ink::Series(*series % SERIES.len());
                        ui.painter().rect_filled(rect, 2.0, color(ink, 1.0, dark));
                        ui.label(cell);
                    });
                } else {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(cell));
                }
            }
            ui.end_row();
        }
    });
}

/// A title with its choices in a frame of their own.
pub fn group(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) {
    Frame::group(ui.style()).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.label(RichText::new(name).strong());
            content(ui);
        });
    });
    ui.add_space(4.0);
}

fn options(ui: &mut Ui, graphs: &mut Graphs) {
    let (log, can_log) = graphs.scale();
    let lines = graphs.lines_shown();
    let look = &mut graphs.look;
    let kind = graphs.kind;
    let distributions = [Focus::Normal, Focus::Gamma, Focus::Lognormal];
    if kind == Kind::QqPlot {
        group(ui, "Distribution", |ui| {
            for focus in distributions {
                ui.radio_value(&mut look.distribution, focus, focus.label());
            }
        });
    } else {
        group(ui, "Scale", |ui| {
            if ui.radio(!log, "Linear").clicked() {
                look.log = Some(false);
            }
            if ui.add_enabled(can_log, RadioButton::new(log, "Logarithmic")).clicked() {
                look.log = Some(true);
            }
            let why = match (can_log, look.log) {
                (false, _) => "Some values are 0 or below: a logarithmic scale is not possible.",
                (_, Some(_)) => return,
                (_, None) if log => "Chosen by OpenUCL: the values span more than 100 times.",
                (_, None) => "Chosen by OpenUCL: the values span less than 100 times.",
            };
            ui.add(Label::new(RichText::new(why).small().weak()).wrap());
        });
    }
    if kind == Kind::Histogram {
        group(ui, "Bins", |ui| {
            ui.spacing_mut().slider_width = 120.0;
            ui.add(Slider::new(&mut look.bins, 4..=30));
        });
        group(ui, "Fitted curve", |ui| {
            ui.radio_value(&mut look.curve, None, "None");
            for focus in distributions {
                ui.radio_value(&mut look.curve, Some(focus), focus.label());
            }
        });
    }
    group(ui, "Show", |ui| match kind {
        Kind::BoxPlot => {
            ui.checkbox(&mut look.values, "Every value");
            ui.checkbox(&mut look.mean, "Mean");
        }
        Kind::Histogram => {
            ui.checkbox(&mut look.mean, "Mean");
            ui.checkbox(&mut look.median, "Median");
        }
        Kind::QqPlot => {
            ui.checkbox(&mut look.line, "Best fit line");
            ui.checkbox(&mut look.band, "95% band");
        }
        Kind::Trend => {}
    });
    let nondetects = graphs.variables.iter().flat_map(|(_, all)| all).flat_map(|s| &s.observations);
    if nondetects.clone().any(|o| o.nondetect) {
        group(ui, "Nondetects", |ui| {
            for (how, text) in [
                (Nondetects::AtLimit, "At the detection limit"),
                (Nondetects::HalfLimit, "At half of it (DL/2)"),
                (Nondetects::Hidden, "Not shown"),
            ] {
                ui.radio_value(&mut look.nondetects, how, text);
            }
        });
    }
    if kind != Kind::Histogram {
        group(ui, "Reference lines", |ui| {
            let lines = &mut graphs.lines[lines];
            let mut removed = None;
            for (i, (name, value)) in lines.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(name).hint_text("Name").desired_width(82.0));
                    ui.add(TextEdit::singleline(value).hint_text("Value").desired_width(46.0));
                    if ui.small_button("×").on_hover_text("Remove this line").clicked() {
                        removed = Some(i);
                    }
                });
                if !value.trim().is_empty() && number(value).is_none() {
                    ui.colored_label(red(ui), "Write a number, such as 10.");
                }
            }
            if let Some(i) = removed {
                lines.remove(i);
            }
            if ui
                .button("+ Add a line")
                .on_hover_text("Such as a background limit or an action level")
                .clicked()
            {
                lines.push(Default::default());
            }
        });
    }
    background(ui, &mut graphs.dark);
}

pub fn background(ui: &mut Ui, dark: &mut bool) {
    group(ui, "Background", |ui| {
        ui.radio_value(dark, false, "White");
        ui.radio_value(dark, true, "Dark");
    });
}

pub fn export(ui: &mut Ui) -> Option<Action> {
    let mut action = None;
    group(ui, "Export", |ui| {
        ui.horizontal(|ui| {
            for (text, format) in [("PNG…", Format::Png), ("SVG…", Format::Svg)] {
                if ui.button(text).clicked() {
                    action = Some(Action::Export(format));
                }
            }
            if ui.button("Copy").on_hover_text("Copies the picture, to paste it in a report").clicked() {
                action = Some(Action::Copy);
            }
        });
        let text = "The file is the graph as you see it. PNG at 300 dpi.";
        ui.add(Label::new(RichText::new(text).small().weak()).wrap());
    });
    action
}

/// The font of the window: Segoe UI where Windows has it, egui's own elsewhere.
pub fn font() -> Option<Vec<u8>> {
    std::fs::read("C:/Windows/Fonts/segoeui.ttf").ok()
}

const DPI: f32 = 300.0;

/// The figure at 300 dpi, painted as in the window: its triangles are coloured here, because the
/// window's own are coloured by the graphics card.
fn picture(figure: &Figure, dark: bool) -> ColorImage {
    let ctx = Context::default();
    crate::fonts(&ctx);
    let scale = DPI / 96.0;
    let rect = Rect::from_min_size(Pos2::ZERO, size(figure));
    let mut input = RawInput { screen_rect: Some(rect), ..Default::default() };
    input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
    let mut output = ctx.run_ui(input, |ui| paint_at(&ui.painter().with_clip_rect(rect), rect, figure, dark));
    let mut letters = ColorImage::default();
    keep_letters(&mut output.textures_delta, &mut letters);
    raster(&ctx, output, &letters, color(Ink::Surface, 1.0, dark))
}

/// The one texture there is, the letters: whole in the first frame, then what is new.
pub fn keep_letters(delta: &mut TexturesDelta, letters: &mut ColorImage) {
    for delta in delta.set.drain().flat_map(|(_, deltas)| deltas) {
        let ImageData::Color(image) = delta.image;
        let Some([left, top]) = delta.pos else {
            *letters = (*image).clone();
            continue;
        };
        let ([width, _], [own, _]) = (letters.resolution(), image.resolution());
        for (y, row) in image.pixels().chunks_exact(own).enumerate() {
            let start = (top + y) * width + left;
            letters.pixels_mut()[start..start + own].copy_from_slice(row);
        }
    }
    delta.clear();
}

/// What a frame has drawn, as an image.
pub fn raster(ctx: &Context, output: FullOutput, letters: &ColorImage, background: Color32) -> ColorImage {
    let scale = output.pixels_per_point;
    let size = ctx.content_rect().size() * scale;
    let mut picture = ColorImage::filled([size.x, size.y].map(|v| v.round() as usize), background);
    for shape in ctx.tessellate(output.shapes, scale) {
        if let epaint::Primitive::Mesh(mesh) = shape.primitive {
            let clip = shape.clip_rect * scale;
            for corners in mesh.indices.as_chunks::<3>().0 {
                let corners = corners.map(|i| mesh.vertices[i as usize]);
                fill(&mut picture, letters, corners, scale, clip);
            }
        }
    }
    picture
}

/// Colours the pixels whose centre is in the triangle; one on a side shared by two triangles
/// goes to one of them only, or a transparent area would show the seam.
fn fill(
    picture: &mut ColorImage,
    letters: &ColorImage,
    corners: [epaint::Vertex; 3],
    scale: f32,
    clip: Rect,
) {
    let [a, b, mut c] = corners.map(|v| (v.pos.to_vec2() * scale, v.uv, v.color));
    let cross = |p: Vec2, q: Vec2, r: Vec2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let mut b = b;
    let mut area = cross(a.0, b.0, c.0);
    if area < 0.0 {
        std::mem::swap(&mut b, &mut c);
        area = -area;
    }
    if area <= 0.0 {
        return;
    }
    let [width, height] = picture.resolution();
    let span = |v: [f32; 3], clip: Rangef, end: usize| {
        let (low, high) = (v[0].min(v[1]).min(v[2]).floor(), v[0].max(v[1]).max(v[2]).ceil());
        let (low, high) = (low.max(clip.min.round()).max(0.0), high.min(clip.max.round()).max(0.0));
        (low as usize)..(high as usize).min(end)
    };
    // Whether a pixel exactly on the side from `p` to `q` belongs to this triangle.
    let owned = |p: Vec2, q: Vec2| p.y > q.y || (p.y == q.y && p.x < q.x);
    let sides = [(b.0, c.0), (c.0, a.0), (a.0, b.0)].map(|(p, q)| (p, q, owned(p, q)));
    for y in span([a.0.y, b.0.y, c.0.y], clip.y_range(), height) {
        for x in span([a.0.x, b.0.x, c.0.x], clip.x_range(), width) {
            let at = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let weights = sides.map(|(p, q, _)| cross(p, q, at));
            if weights.iter().zip(&sides).any(|(w, side)| *w < 0.0 || (*w == 0.0 && !side.2)) {
                continue;
            }
            let [i, j, k] = weights.map(|w| w / area);
            let uv = a.1.to_vec2() * i + b.1.to_vec2() * j + c.1.to_vec2() * k;
            let letter = sample(letters, uv);
            let [a, b, c] = [a.2, b.2, c.2].map(|c| c.to_array().map(f32::from));
            let ink: [f32; 4] = std::array::from_fn(|n| (a[n] * i + b[n] * j + c[n] * k) * letter[n] / 255.0);
            let below = &mut picture.pixels_mut()[y * width + x];
            let old = below.to_array().map(f32::from);
            let new = std::array::from_fn(|n| (ink[n] + old[n] * (1.0 - ink[3] / 255.0)).round() as u8);
            let [r, g, b, a] = new;
            *below = Color32::from_rgba_premultiplied(r, g, b, a);
        }
    }
}

/// The texture between its four nearest points.
fn sample(image: &ColorImage, uv: Vec2) -> [f32; 4] {
    let [width, height] = image.resolution();
    let (x, y) = (uv.x * width as f32 - 0.5, uv.y * height as f32 - 0.5);
    let at = |x: f32, y: f32| {
        let (x, y) = (x.clamp(0.0, width as f32 - 1.0), y.clamp(0.0, height as f32 - 1.0));
        image.pixels()[y as usize * width + x as usize].to_array().map(f32::from)
    };
    let (left, top) = (x.floor(), y.floor());
    let (dx, dy) = (x - left, y - top);
    let corners = [at(left, top), at(left + 1.0, top), at(left, top + 1.0), at(left + 1.0, top + 1.0)];
    let weights = [(1.0 - dx) * (1.0 - dy), dx * (1.0 - dy), (1.0 - dx) * dy, dx * dy];
    std::array::from_fn(|n| corners.iter().zip(weights).map(|(c, w)| c[n] * w).sum())
}

pub fn png(picture: &ColorImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let [width, height] = picture.resolution().map(|v| v as u32);
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    let per_metre = (DPI / 0.0254).round() as u32;
    let unit = png::Unit::Meter;
    encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: per_metre, yppu: per_metre, unit }));
    let fail = |e: png::EncodingError| e.to_string();
    let mut writer = encoder.write_header().map_err(fail)?;
    // Without transparency: the background covers everything.
    let data: Vec<u8> = picture.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    writer.write_image_data(&data).map_err(fail)?;
    writer.finish().map_err(fail)?;
    Ok(bytes)
}

pub fn copy(ctx: &Context, shown: Picture) -> Result<(), String> {
    ctx.copy_image(picture(&shown.figure?, shown.dark));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openucl_core::Observation;

    pub fn graphs(kind: Kind) -> Graphs {
        let series = |point: &str, factor: f64| Series {
            point: point.into(),
            parameter: "Zn".into(),
            observations: (1..=9)
                .map(|i| Observation { value: factor * f64::from(i), nondetect: i < 3 })
                .collect(),
            missing: 0,
            left_out: 0,
            times: (1..=9).map(f64::from).collect(),
            clock: Default::default(),
            rows: (1..=9).collect(),
        };
        let groups = vec![series("A", 1.0), series("B/C", 30.0)];
        let variables = vec![("Cu".to_string(), groups.clone()), ("Zn".to_string(), groups)];
        Graphs::new(kind, "a.xls".into(), Some("Zone".into()), false, 6, variables)
    }

    /// The colour of a group is the same in every graph, and a line stays on its variable.
    #[test]
    fn the_index_has_every_graph() {
        let mut graphs = graphs(Kind::BoxPlot);
        let titles: Vec<&str> = graphs.entries.iter().map(|e| e.title.as_str()).collect();
        let expected =
            ["Cu, Zn by Zone", "Cu by Zone", "Cu · A", "Cu · B/C", "Zn by Zone", "Zn · A", "Zn · B/C"];
        assert_eq!(titles, expected);
        assert_eq!(graphs.shown, 1);
        graphs.lines[0].push(("Limit".into(), "12,5".into()));
        let mut rows = |shown| {
            graphs.shown = shown;
            graphs.update(600.0);
            let Some((.., Ok(drawing))) = &graphs.drawn else { panic!("drawn") };
            let lines = graphs.look.marks.clone();
            (drawing.rows.iter().map(|(c, r)| (*c, r[0].clone())).collect::<Vec<_>>(), lines)
        };
        let names = |all: &[(usize, &str)]| all.iter().map(|(c, n)| (*c, n.to_string())).collect::<Vec<_>>();
        assert_eq!(rows(1), (names(&[(0, "A"), (1, "B/C")]), vec![("Limit".to_string(), 12.5)]));
        assert_eq!(rows(6), (names(&[(1, "B/C")]), vec![]));
        assert_eq!(rows(0).0, names(&[(0, "Cu · A"), (1, "Cu · B/C"), (0, "Zn · A"), (1, "Zn · B/C")]));
    }

    /// 300 dpi, written in the file, on white, with the texts.
    #[test]
    fn the_png_is_the_figure_at_300_dpi() {
        let mut graphs = graphs(Kind::QqPlot);
        assert!(graphs.picture().file(Format::Png).is_err(), "nothing drawn yet");
        graphs.update(600.0);
        let bytes = graphs.picture().file(Format::Png).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.pixel_dims.unwrap().xppu), (1875, 11811));
        let width = info.width as usize;
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels[..3], [255; 3]);
        // The title, at the top left.
        let dark = |x: usize, y: usize| pixels[3 * (y * width + x)] < 100;
        let title =
            (40..85).flat_map(|y| (62..400).map(move |x| (x, y))).filter(|&(x, y)| dark(x, y)).count();
        assert!(title > 500, "{title} dark pixels: the texts are missing");
        let svg = String::from_utf8(graphs.picture().file(Format::Svg).unwrap()).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("Cu by Zone: normal Q-Q plot"));
    }

    /// The pictures of docs/graphs.md, from ProUCL's own data; again when the graphs change:
    /// `PROUCL_DATA=<folder> cargo test --release -p openucl-gui -- --ignored docs_pictures`
    #[test]
    #[ignore = "writes docs/images from the ProUCL sample files (PROUCL_DATA)"]
    fn docs_pictures() {
        use openucl_data::{Selection, Table, TableOptions};
        let folder = std::env::var("PROUCL_DATA").expect("PROUCL_DATA is the folder of the sample files");
        let file = "Zn-Cu-two-zones-NDs.xls";
        let path = std::path::Path::new(&folder).join(file);
        let table = Table::read(&path, &TableOptions::default()).unwrap();
        let read = |variable: &str| {
            let selection = Selection {
                value_columns: vec![variable.into()],
                group_column: Some("Zone".into()),
                nd_flag_columns: vec![format!("D_{variable}")],
                ..Selection::default()
            };
            (variable.to_string(), table.series(&selection).unwrap())
        };
        let images = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/images");
        std::fs::create_dir_all(&images).unwrap();
        let draw = |name: &str, kind: Kind, shown: usize, change: fn(&mut Graphs)| {
            let variables = vec![read("Cu"), read("Zn")];
            let mut graphs = Graphs::new(kind, file.into(), Some("Zone".into()), false, 6, variables);
            graphs.shown = shown;
            change(&mut graphs);
            graphs.update(760.0);
            std::fs::write(images.join(name), graphs.picture().file(Format::Png).unwrap()).unwrap();
        };
        // In the index: 0 all the variables, 1 Cu, 4 Zn, 5 and 6 its two zones.
        draw("box-plot.png", Kind::BoxPlot, 4, |g| g.lines[1].push(("Screening level".into(), "60".into())));
        draw("box-plot-all.png", Kind::BoxPlot, 0, |_| {});
        draw("histogram.png", Kind::Histogram, 4, |g| g.look.curve = Some(Focus::Lognormal));
        draw("qq-plot.png", Kind::QqPlot, 4, |g| g.look.distribution = Focus::Lognormal);
        draw("qq-plot-dark.png", Kind::QqPlot, 6, |g| {
            (g.look.distribution, g.dark) = (Focus::Gamma, true);
        });
    }
}
