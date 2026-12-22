//! The graphs of ProUCL's Graphs menu, and of its trends: box plots, histograms, Q-Q plots and
//! values in time of one or more series, drawn as a [`Figure`] with the table of its numbers.

use openucl_core::Observation;
use openucl_core::censored::Ros;
use openucl_core::format::significant;
use openucl_core::gamma::{self, GammaMle};
use openucl_core::normal;
use openucl_core::qq::{Distribution, QqPlot};
use openucl_core::sample::{mean, percentile, skewness, standard_deviation};
use openucl_data::Series;

use crate::figure::{Align, Figure, Ink, Point, Shape};
use crate::{Focus, VERSION, gof, num};

mod plan;
mod trend;
pub use plan::plan;
pub use trend::{Band, MOST_LINES, MOST_PANELS, TrendLook};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BoxPlot,
    Histogram,
    QqPlot,
    /// Its groups need their trends.
    Trend,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::BoxPlot => "Box plot",
            Kind::Histogram => "Histogram",
            Kind::QqPlot => "Q-Q plot",
            Kind::Trend => "Trend",
        }
    }
}

/// ProUCL's ways to treat the nondetects: the graphs offer the first three, the goodness of fit
/// also the imputed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nondetects {
    AtLimit,
    HalfLimit,
    Hidden,
    NormalRos,
    GammaRos,
    LognormalRos,
}

impl Nondetects {
    pub fn imputed(self) -> bool {
        matches!(self, Nondetects::NormalRos | Nondetects::GammaRos | Nondetects::LognormalRos)
    }

    /// Every observation as it is used, in the same order; None when it is left out.
    pub fn values(self, all: &[Observation]) -> Result<Vec<Option<f64>>, String> {
        let ros = match self {
            _ if all.iter().all(|o| !o.nondetect) => None,
            Nondetects::NormalRos => Some(Ros::normal(all)),
            Nondetects::GammaRos => Some(Ros::gamma(all)),
            Nondetects::LognormalRos => Some(Ros::lognormal(all)),
            _ => None,
        };
        if let Some(ros) = ros {
            return Ok(ros.map_err(|e| e.0)?.in_order(all).into_iter().map(Some).collect());
        }
        let value = |o: &Observation| match self {
            Nondetects::Hidden if o.nondetect => None,
            Nondetects::HalfLimit if o.nondetect => Some(o.value / 2.0),
            _ => Some(o.value),
        };
        Ok(all.iter().map(value).collect())
    }
}

/// How a graph looks; every graph uses the choices that concern it.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// The logarithmic scale; None: when the values span more than [`LOG_SPAN`] times.
    pub log: Option<bool>,
    pub nondetects: Nondetects,
    /// Box plot: every value beside the box.
    pub values: bool,
    pub mean: bool,
    /// Histogram.
    pub median: bool,
    pub bins: usize,
    /// Histogram: the fitted curve, Normal, Gamma or Lognormal.
    pub curve: Option<Focus>,
    /// Q-Q plot: Normal, Gamma or Lognormal.
    pub distribution: Focus,
    pub line: bool,
    pub band: bool,
    /// Q-Q plot of the detects: their quantiles count the nondetects (the censored plot).
    pub censored: bool,
    /// Q-Q plot: the conclusion of the goodness-of-fit tests at this alpha, beside each series.
    pub tests: Option<f64>,
    /// Reference lines: name and value.
    pub marks: Vec<(String, f64)>,
    pub trend: TrendLook,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            log: None,
            nondetects: Nondetects::AtLimit,
            values: true,
            mean: true,
            median: true,
            bins: 10,
            curve: None,
            distribution: Focus::Normal,
            line: true,
            band: true,
            censored: false,
            tests: None,
            marks: Vec::new(),
            trend: TrendLook::default(),
        }
    }
}

impl Look {
    fn counts_nondetects(&self) -> bool {
        self.censored && self.nondetects == Nondetects::Hidden
    }
}

/// Above this ratio of the largest to the smallest value the scale starts logarithmic.
pub const LOG_SPAN: f64 = 100.0;

/// The most series one graph can hold and still be read.
pub fn most_series(kind: Kind) -> usize {
    match kind {
        Kind::BoxPlot => 60,
        Kind::Histogram => 6,
        Kind::QqPlot | Kind::Trend => 8,
    }
}

/// One series of a graph.
pub struct Group<'a> {
    pub name: String,
    /// Its colour, the same in every graph of the document.
    pub color: usize,
    pub series: &'a Series,
    /// Its trend, for the graph of the trend.
    pub trend: Option<&'a Result<openucl_core::trend::Trend, String>>,
}

/// What a graph is about.
pub struct Subject<'a> {
    /// Such as "Zn by Zone".
    pub title: &'a str,
    /// The name of the axis of the values.
    pub axis: &'a str,
    /// The name of the data file.
    pub file: &'a str,
    /// The data have nondetects, but the user chose to count every value as detected.
    pub ignored: bool,
    /// The room for the figure, at least [`NARROWEST`]; many boxes can make it wider.
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub figure: Figure,
    /// The numbers under the graph: the colour of each series, its name and its cells.
    pub columns: &'static [&'static str],
    pub rows: Vec<(usize, Vec<String>)>,
    /// What could not be drawn, and why.
    pub notes: Vec<String>,
    /// The scale in use, and whether the logarithmic one is possible.
    pub log: bool,
    pub can_log: bool,
}

/// A value as it is drawn.
struct Item {
    y: f64,
    value: f64,
    nondetect: bool,
    /// Where it is in the data.
    place: String,
}

struct Set<'a> {
    name: &'a str,
    observations: &'a [Observation],
    variable: &'a str,
    color: usize,
    n: usize,
    nondetects: usize,
    /// The values drawn, in increasing order; at the same value the nondetects come first.
    items: Vec<Item>,
    y: Vec<f64>,
}

impl<'a> Set<'a> {
    fn new(group: &'a Group, how: Nondetects) -> Result<Self, String> {
        let all = &group.series.observations;
        let place = |i: usize| match group.series.rows.get(i) {
            Some(row) => format!("row {row} of the data"),
            None => format!("value {} of the series", i + 1),
        };
        let drawn = how.values(all).map_err(|e| format!("{}: {e}", group.name))?;
        let mut items: Vec<Item> = (all.iter().zip(drawn).enumerate())
            .filter_map(|(i, (o, y))| {
                let imputed = o.nondetect && how.imputed();
                let place = if imputed { format!("imputed {}, {}", num(y), place(i)) } else { place(i) };
                Some(Item { y: y?, value: o.value, nondetect: o.nondetect, place })
            })
            .collect();
        items.sort_by(|a, b| a.y.total_cmp(&b.y).then(b.nondetect.cmp(&a.nondetect)));
        let nondetects = all.iter().filter(|o| o.nondetect).count();
        let y = items.iter().map(|i| i.y).collect();
        Ok(Self {
            name: &group.name,
            observations: all,
            variable: &group.series.parameter,
            color: group.color,
            n: all.len(),
            nondetects,
            items,
            y,
        })
    }

    fn ink(&self) -> Ink {
        Ink::Series(self.color)
    }

    fn row(&self, cells: impl IntoIterator<Item = String>) -> (usize, Vec<String>) {
        let names = [self.name.to_string(), self.n.to_string(), self.nondetects.to_string()];
        (self.color, names.into_iter().chain(cells).collect())
    }

    fn tip(&self, item: &Item) -> String {
        let (below, kind) = if item.nondetect { ("<", " (nondetect)") } else { ("", "") };
        format!("{}: {below}{}{kind}\n{}", self.name, num(item.value), item.place)
    }
}

/// Draws the groups; the reason when there is nothing to draw.
pub fn draw(kind: Kind, subject: &Subject, groups: &[Group], look: &Look) -> Result<Drawing, String> {
    if kind == Kind::Trend {
        let subject = Subject { width: subject.width.max(NARROWEST), ..*subject };
        return trend::draw(&subject, groups, look);
    }
    let most = most_series(kind);
    if groups.len() > most {
        return Err(format!(
            "{} series are too many to tell apart in one graph (up to {most}): choose one of them on the left.",
            groups.len()
        ));
    }
    let subject = &Subject { width: subject.width.max(NARROWEST), ..*subject };
    let (mut sets, mut notes) = (Vec::new(), Vec::new());
    for group in groups {
        match Set::new(group, look.nondetects) {
            Ok(set) => sets.push(set),
            Err(problem) => notes.push(problem),
        }
    }
    let empty = sets.iter().filter(|s| s.y.is_empty()).map(|s| match s.n {
        0 => format!("{}: no values.", s.name),
        _ => format!("{}: only nondetects, not shown.", s.name),
    });
    notes.extend(empty);
    let sets: Vec<Set> = sets.into_iter().filter(|s| !s.y.is_empty()).collect();
    if sets.is_empty() {
        return Err(notes.join(" "));
    }
    let (low, high) = range(sets.iter().flat_map(|s| &s.y));
    let can_log = low > 0.0;
    let log = can_log && look.log.unwrap_or(high / low > LOG_SPAN);
    let on_log = if kind == Kind::QqPlot { look.distribution == Focus::Lognormal } else { log };
    if kind != Kind::Histogram && on_log && look.marks.iter().any(|(_, v)| *v <= 0.0) {
        notes.push("A reference line at 0 or below has no place on a logarithmic scale.".into());
    }
    let (figure, columns, rows): (Figure, &'static [&'static str], _) = match kind {
        Kind::BoxPlot => {
            let columns = &["Series", "n", "ND", "Min", "Q1", "Median", "Q3", "Max", "Mean"];
            let rows = sets.iter().map(|s| {
                let quantiles = [0.0, 0.25, 0.5, 0.75, 1.0].map(|p| percentile(&s.y, p));
                s.row(quantiles.into_iter().chain([mean(&s.y)]).map(num))
            });
            (box_plot(subject, &sets, look, log), columns, rows.collect())
        }
        Kind::Histogram => {
            let columns = &["Series", "n", "ND", "Mean", "Median", "SD", "Skewness"];
            let rows = sets.iter().map(|s| {
                let y = &s.y;
                s.row([mean(y), percentile(y, 0.5), standard_deviation(y), skewness(y)].map(num))
            });
            (histogram(subject, &sets, look, log, &mut notes), columns, rows.collect())
        }
        Kind::QqPlot => {
            let mut plots = Vec::new();
            for set in &sets {
                let distribution = match look.distribution {
                    Focus::Gamma => Distribution::Gamma,
                    Focus::Lognormal => Distribution::Lognormal,
                    _ => Distribution::Normal,
                };
                let plot = match look.distribution {
                    _ if look.counts_nondetects() => QqPlot::censored(set.observations, distribution, false),
                    Focus::Gamma => QqPlot::gamma(&set.y),
                    Focus::Lognormal => QqPlot::lognormal(&set.y),
                    _ => QqPlot::normal(&set.y),
                };
                match plot {
                    Ok(plot) => plots.push((set, plot)),
                    Err(e) => notes.push(format!("{}: {e}", set.name)),
                }
            }
            if plots.is_empty() {
                return Err(notes.join(" "));
            }
            let columns = &["Series", "n", "ND", "Slope", "Intercept", "R"];
            let rows = plots.iter().map(|(s, p)| s.row([p.slope, p.intercept, p.r].map(num)));
            let rows = rows.collect();
            (qq_plot(subject, &plots, look), columns, rows)
        }
        Kind::Trend => unreachable!("drawn above"),
    };
    Ok(Drawing { figure, columns, rows, notes, log, can_log })
}

fn range<'a>(values: impl Iterator<Item = &'a f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)))
}

/// From values to positions along an axis.
#[derive(Clone, Copy)]
struct Scale {
    low: f64,
    high: f64,
    from: f64,
    to: f64,
    log: bool,
}

impl Scale {
    /// The range with some room at both ends.
    fn around((low, high): (f64, f64), room: f64, log: bool, from: f64, to: f64) -> Self {
        let (a, b) = if log { (low.ln(), high.ln()) } else { (low, high) };
        let span = if b > a { b - a } else { (a.abs() * 0.2).max(1.0) };
        let (mut a, b) = (a - span * room, b + span * room);
        if !log && low >= 0.0 {
            a = a.max(0.0);
        }
        let back = |v: f64| if log { v.exp() } else { v };
        Self { low: back(a), high: back(b), from, to, log }
    }

    fn at(&self, v: f64) -> f64 {
        let f = |v: f64| if self.log { v.ln() } else { v };
        self.from + (f(v) - f(self.low)) / (f(self.high) - f(self.low)) * (self.to - self.from)
    }

    fn ticks(&self, about: f64) -> Vec<f64> {
        let round = |v: f64| significant(v, 12).parse().unwrap_or(v);
        let decades = (self.high / self.low).log10();
        if self.log && decades > 1.0 {
            let steps: &[f64] = match decades {
                d if d > 3.2 => &[1.0],
                d if d > 1.6 => &[1.0, 3.0],
                _ => &[1.0, 2.0, 5.0],
            };
            // Over many decades one tick every so many.
            let every = (decades / 8.0).ceil() as i32;
            let powers = self.low.log10().floor() as i32..=self.high.log10().ceil() as i32;
            let ticks = powers.filter(|p| p.rem_euclid(every) == 0);
            let ticks = ticks.flat_map(|p| steps.iter().map(move |s| round(s * 10f64.powi(p))));
            return ticks.filter(|v| (self.low..=self.high).contains(v)).collect();
        }
        let step = (self.high - self.low) / about;
        let power = 10f64.powf(step.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * power).find(|s| *s >= step * 0.999);
        let step = step.unwrap_or(10.0 * power);
        let first = (self.low / step - 1e-9).ceil() as i64;
        let ticks = (first..).map(|i| round(i as f64 * step)).take_while(|v| *v <= self.high + step * 1e-9);
        ticks.take(50).collect()
    }
}

fn label(v: f64) -> String {
    significant(v, 6)
}

/// At most `chars` characters, the last one an ellipsis when the text is longer.
fn short(text: &str, chars: usize) -> String {
    match text.chars().count() <= chars {
        true => text.to_string(),
        false => text.chars().take(chars.saturating_sub(1)).chain(['…']).collect(),
    }
}

/// Below this the texts would not fit.
pub const NARROWEST: f64 = 540.0;
const LEFT: f64 = 66.0;
const TOP: f64 = 66.0;
/// Room on the right for the names of the reference lines.
const MARGIN: f64 = 138.0;

fn frame(subject: &Subject, width: f64, height: f64, how: &str) -> Figure {
    let mut figure = Figure { width, height, ..Default::default() };
    figure.text([20.0, 20.0], short(subject.title, 70), Ink::Text, Align::Start).size = 17.0;
    figure.text([20.0, 40.0], how, Ink::Weak, Align::Start);
    figure
}

/// What the figure needs to be understood on its own, from `y` down to its end.
fn caption(figure: &mut Figure, subject: &Subject, y: f64, sentences: &[&str]) {
    let most = ((figure.width - 40.0) / 5.2) as usize;
    let mut lines = vec![String::new()];
    let fits = |line: &String, text: &str| line.chars().count() + text.chars().count() < most;
    for sentence in sentences.iter().filter(|s| !s.is_empty()) {
        // A sentence starts a new line rather than breaking, unless it is longer than a line.
        if lines.last().is_some_and(|l| !l.is_empty() && !fits(l, sentence)) {
            lines.push(String::new());
        }
        for word in sentence.split_whitespace() {
            let line = lines.last_mut().expect("never empty");
            match fits(line, word) {
                true if line.is_empty() => line.push_str(word),
                true => *line += &format!(" {word}"),
                false => lines.push(word.to_string()),
            }
        }
    }
    lines.push(format!("{} · OpenUCL {VERSION}", short(subject.file, most.saturating_sub(20))));
    figure.height = y + 15.0 * lines.len() as f64;
    for (i, line) in lines.into_iter().enumerate() {
        figure.text([20.0, y + 15.0 * i as f64], line, Ink::Weak, Align::Start).size = 10.5;
    }
}

fn shown(subject: &Subject, sets: &[&Set], look: &Look) -> String {
    if subject.ignored {
        return "nondetects ignored: every value counted as detected".into();
    }
    if sets.iter().all(|s| s.nondetects == 0) {
        return "every value detected".into();
    }
    match look.nondetects {
        Nondetects::AtLimit => "nondetects at their detection limit",
        Nondetects::HalfLimit => "nondetects at half their detection limit",
        _ if look.counts_nondetects() => "detects only, quantiles that count the nondetects (censored plot)",
        Nondetects::Hidden if look.tests.is_some() => "detects only, nondetects left out",
        Nondetects::Hidden => "nondetects not shown",
        Nondetects::NormalRos => "nondetects imputed with normal ROS",
        Nondetects::GammaRos => "nondetects imputed with gamma ROS",
        Nondetects::LognormalRos => "nondetects imputed with lognormal ROS",
    }
    .into()
}

/// The key of the points, at the top right.
fn point_key(figure: &mut Figure, sets: &[&Set], look: &Look) {
    if !sets.iter().any(|s| s.items.iter().any(|i| i.nondetect)) {
        return;
    }
    let (name, room) =
        if look.nondetects.imputed() { ("imputed nondetect", 132.0) } else { ("nondetect", 88.0) };
    for (x, name, nondetect) in
        [(figure.width - room - 58.0, "detect", false), (figure.width - room, name, true)]
    {
        marker(figure, [x, 20.0], 4.0, Ink::Weak, nondetect, 0);
        figure.text([x + 9.0, 20.0], name, Ink::Weak, Align::Start);
    }
}

/// Filled for a detect, open for a nondetect. `form`: 0 a circle, 1 a square, 2 a triangle, 3 a
/// diamond, so that many series do not rest on the colour alone.
fn marker(figure: &mut Figure, center: Point, radius: f64, ink: Ink, nondetect: bool, form: usize) {
    let (fill, stroke) = match nondetect {
        true => ((Ink::Surface, 1.0), (ink, 1.6)),
        false => ((ink, 0.8), (Ink::Surface, 1.0)),
    };
    let [x, y] = center;
    let at = |corners: &[Point]| corners.iter().map(|[a, b]| [x + a * radius, y + b * radius]).collect();
    let points: Vec<Point> = match form {
        0 => return figure.shapes.push(Shape::Circle { center, radius, fill, stroke }),
        1 => at(&[[-0.9, -0.9], [0.9, -0.9], [0.9, 0.9], [-0.9, 0.9]]),
        2 => at(&[[0.0, -1.2], [1.15, 0.85], [-1.15, 0.85]]),
        _ => at(&[[0.0, -1.3], [1.3, 0.0], [0.0, 1.3], [-1.3, 0.0]]),
    };
    figure.shapes.push(Shape::Polygon { points, fill, stroke });
}

fn point(figure: &mut Figure, center: Point, radius: f64, set: &Set, item: &Item, form: usize) {
    marker(figure, center, radius, set.ink(), item.nondetect, form);
    let reach = radius.max(4.0) + 1.5;
    figure.tip(center.map(|c| c - reach), center.map(|c| c + reach), set.tip(item));
}

/// The grid and the names of the vertical axis.
fn value_axis(figure: &mut Figure, axis: &str, scale: Scale, right: f64) {
    grid(figure, scale, right);
    value_name(figure, axis, scale.log, (scale.from + scale.to) / 2.0);
}

/// The horizontal lines with their values: about six, fewer in a low panel.
fn grid(figure: &mut Figure, scale: Scale, right: f64) {
    for tick in scale.ticks(((scale.from - scale.to) / 45.0).min(6.0)) {
        let y = scale.at(tick);
        figure.line([LEFT, y], [right, y], (Ink::Grid, 1.0));
        figure.text([LEFT - 8.0, y], label(tick), Ink::Weak, Align::End);
    }
}

fn value_name(figure: &mut Figure, axis: &str, log: bool, middle: f64) {
    let name = format!("{}{}", short(axis, 50), if log { " (log scale)" } else { "" });
    figure.text([14.0, middle], name, Ink::Text, Align::Middle).vertical = true;
}

/// A horizontal line across the graph, named on its right.
struct Mark {
    y: f64,
    name: String,
    value: f64,
    /// Drawn by the user, not by the program.
    own: bool,
}

/// The names keep apart from one another and are tied to their lines.
fn marks(figure: &mut Figure, mut marks: Vec<Mark>, right: f64, (top, bottom): (f64, f64)) {
    const APART: f64 = 32.0;
    marks.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut places: Vec<f64> = Vec::new();
    for mark in &marks {
        places.push(places.last().map_or(mark.y, |last| mark.y.max(last + APART)));
    }
    let mut limit = bottom - 8.0;
    for place in places.iter_mut().rev() {
        *place = place.min(limit).max(top);
        limit = *place - APART;
    }
    for (mark, place) in marks.iter().zip(places) {
        let (ink, dash) = if mark.own { (Ink::Text, [6.0, 4.0]) } else { (Ink::Weak, [2.0, 3.0]) };
        figure.dashed([LEFT, mark.y], [right, mark.y], (ink, 1.5), dash);
        figure.line([right, mark.y], [right + 10.0, place], (ink, 1.0));
        figure.text([right + 14.0, place - 7.0], short(&mark.name, 21), Ink::Weak, Align::Start).size = 11.0;
        figure.text([right + 14.0, place + 7.0], label(mark.value), Ink::Text, Align::Start);
        figure.tip(
            [right + 10.0, place - 14.0],
            [figure.width, place + 14.0],
            format!("{}: {}", mark.name, num(mark.value)),
        );
    }
}

fn own_marks(look: &Look, scale: Scale) -> Vec<Mark> {
    let marks = look.marks.iter().filter(|(_, v)| !scale.log || *v > 0.0);
    marks.map(|(name, v)| Mark { y: scale.at(*v), name: name.clone(), value: *v, own: true }).collect()
}

fn box_plot(subject: &Subject, sets: &[Set], look: &Look, log: bool) -> Figure {
    let all: Vec<&Set> = sets.iter().collect();
    // One limit for the groups of a variable, that are compared; its own for each variable.
    let mixed = sets.iter().any(|s| s.variable != sets[0].variable);
    let limit_of = |s: &Set| s.items.iter().filter(|i| i.nondetect).map(|i| i.value).reduce(f64::max);
    let limits: Vec<Option<f64>> = sets.iter().map(limit_of).collect();
    let largest = limits.iter().copied().flatten().reduce(f64::max);
    let limit = largest.filter(|_| !mixed);
    let own = look.marks.iter().filter(|(_, v)| !log || *v > 0.0);
    let margin = if limit.is_some() || own.clone().count() > 0 { MARGIN } else { 20.0 };
    // Many boxes make a wider figure, not thinner boxes.
    let width = subject.width.max(LEFT + margin + 64.0 * sets.len() as f64);
    let (right, bottom) = (width - margin, 420.0);
    let mut figure = frame(subject, width, 518.0, &shown(subject, &all, look));
    point_key(&mut figure, &all, look);
    let values = sets.iter().flat_map(|s| &s.y).chain(own.map(|(_, v)| v)).chain(&largest);
    let scale = Scale::around(range(values), 0.06, log, bottom, TOP);
    let slot = (right - LEFT) / sets.len() as f64;
    let shades = match limit {
        Some(limit) => vec![(LEFT, right, limit)],
        None => {
            let side = |i: usize| LEFT + slot * i as f64;
            limits
                .iter()
                .enumerate()
                .filter_map(|(i, v)| Some((side(i) + 3.0, side(i + 1) - 3.0, (*v)?)))
                .collect()
        }
    };
    for (x0, x1, limit) in shades {
        let (min, max) = ([x0, scale.at(limit)], [x1, bottom]);
        figure.shapes.push(Shape::Rect { min, max, radius: 0.0, fill: (Ink::Weak, 0.07), stroke: None });
    }
    value_axis(&mut figure, subject.axis, scale, right);
    let mut lines = own_marks(look, scale);
    lines.extend(limit.map(|v| Mark {
        y: scale.at(v),
        name: "Largest detect. limit".into(),
        value: v,
        own: false,
    }));
    marks(&mut figure, lines, right, (TOP, bottom));

    // Side by side where there is room, otherwise the values over the box.
    let wide = look.values && slot >= 150.0;
    for (i, set) in sets.iter().enumerate() {
        let start = LEFT + slot * i as f64;
        let (ink, y) = ((set.ink(), 2.0), &set.y);
        let [q1, q2, q3] = [0.25, 0.5, 0.75].map(|p| percentile(y, p));
        let reach = 1.5 * (q3 - q1);
        let low = y.iter().copied().find(|v| *v >= q1 - reach).unwrap_or(q1);
        let high = y.iter().rev().copied().find(|v| *v <= q3 + reach).unwrap_or(q3);
        let center = start + slot * if wide { 0.25 } else { 0.5 };
        let half = (slot * if wide { 0.14 } else { 0.32 }).min(40.0);
        for (end, side) in [(high, q3), (low, q1)] {
            figure.line([center, scale.at(side)], [center, scale.at(end)], ink);
            let cap = half * 0.4;
            figure.line([center - cap, scale.at(end)], [center + cap, scale.at(end)], ink);
        }
        let (min, max) =
            ([center - half, scale.at(q3)], [center + half, scale.at(q1).max(scale.at(q3) + 1.0)]);
        let fill = (set.ink(), 0.18);
        figure.shapes.push(Shape::Rect { min, max, radius: 3.0, fill, stroke: Some(ink) });
        let text = format!("{}\nQ3 {}\nmedian {}\nQ1 {}", set.name, num(q3), num(q2), num(q1));
        figure.tip(min, max, text);
        figure.line([center - half, scale.at(q2)], [center + half, scale.at(q2)], (set.ink(), 4.0));

        let middle = start + slot * if wide { 0.7 } else { 0.5 };
        let mut beside = center;
        if look.values {
            let (space, radius) = if wide { (slot * 0.27, 3.9) } else { (slot * 0.42, 2.8) };
            beside = swarm(&mut figure, set, scale, middle, space, radius);
        } else {
            for item in set.items.iter().filter(|i| i.y < low || i.y > high) {
                point(&mut figure, [center, scale.at(item.y)], 4.0, set, item, 0);
            }
        }
        if let Some(top) = set.items.last().filter(|i| i.y > high && slot >= 110.0) {
            let at = [beside + 9.0, scale.at(top.y)];
            figure.text(at, label(top.value), Ink::Text, Align::Start).halo = true;
        }
        if look.mean {
            let (center, m) = ([center, scale.at(mean(y))], mean(y));
            let stroke = (Ink::Text, 1.6);
            let points = [[0.0, -6.0], [6.0, 0.0], [0.0, 6.0], [-6.0, 0.0]];
            let points = points.map(|[a, b]| [center[0] + a, center[1] + b]).to_vec();
            figure.shapes.push(Shape::Polygon { points, fill: (Ink::Surface, 1.0), stroke });
            let text = format!("{}\nmean {}", set.name, num(m));
            figure.tip(center.map(|c| c - 6.0), center.map(|c| c + 6.0), text);
        }
        let name = short(set.name, (slot / 6.8) as usize);
        let share = 100.0 * set.nondetects as f64 / set.n as f64;
        let below = match slot >= 130.0 {
            true => vec![format!("n {} · {} ND ({share:.0}%)", set.n, set.nondetects)],
            false => vec![format!("n {}", set.n), format!("{} ND", set.nondetects)],
        };
        let x = start + slot / 2.0;
        figure.text([x, bottom + 15.0], name, Ink::Text, Align::Middle);
        for (j, line) in below.into_iter().enumerate() {
            figure.text([x, bottom + 30.0 + 13.0 * j as f64], line, Ink::Weak, Align::Middle).size = 11.0;
        }
        figure.tip([start, bottom + 6.0], [start + slot, bottom + 50.0], set.name.to_string());
    }
    figure.line([LEFT, bottom], [right, bottom], (Ink::Axis, 1.0));
    let mean = if look.mean { "Diamond: mean." } else { "" };
    let shaded = match (largest, mixed) {
        (None, _) => "",
        (_, false) => "Shaded: below the largest detection limit the order of the values is uncertain.",
        (_, true) => {
            "Shaded: below the largest detection limit of each series the order of its values is uncertain."
        }
    };
    // Under the names, that take one line more in the narrow boxes.
    let y = bottom + if slot >= 130.0 { 54.0 } else { 66.0 };
    let whiskers = "Whiskers: last value within 1.5 times the box.";
    caption(&mut figure, subject, y, &["Box: quartiles and median.", whiskers, mean, shaded]);
    figure
}

/// Every value at its height, side by side where they would overlap. Returns where the row of
/// the largest value ends.
fn swarm(figure: &mut Figure, set: &Set, scale: Scale, middle: f64, half: f64, radius: f64) -> f64 {
    let mut end = middle;
    let level = |i: &Item| (scale.at(i.y) / (1.8 * radius)).round() as i64;
    for row in set.items.chunk_by(|a, b| level(a) == level(b)) {
        // The detects first, then the nondetects.
        let mut row: Vec<&Item> = row.iter().collect();
        row.sort_by_key(|i| i.nondetect);
        let step = (2.15 * radius).min(2.0 * half / row.len() as f64);
        let start = middle - step * (row.len() - 1) as f64 / 2.0;
        end = 2.0 * middle - start;
        for (j, item) in row.into_iter().enumerate() {
            point(figure, [start + step * j as f64, scale.at(item.y)], radius, set, item, 0);
        }
    }
    end
}

/// Density of a distribution fitted to the values by maximum likelihood (the sample sd for
/// the normal and for the logarithms).
fn fitted(curve: Focus, y: &[f64]) -> Result<Box<dyn Fn(f64) -> f64>, String> {
    let bell = |values: &[f64]| match (mean(values), standard_deviation(values)) {
        (m, sd) if sd > 0.0 => Ok((m, sd)),
        _ => Err("no curve, the values are all the same.".to_string()),
    };
    match curve {
        Focus::Gamma => {
            let fit = GammaMle::fit(y).map_err(|e| e.0)?;
            Ok(Box::new(move |x| gamma::density(x, fit.k_hat, fit.theta_hat)))
        }
        Focus::Lognormal if y.iter().any(|v| *v <= 0.0) => {
            Err("no lognormal curve, it needs positive values.".into())
        }
        Focus::Lognormal => {
            let (m, sd) = bell(&y.iter().map(|v| v.ln()).collect::<Vec<_>>())?;
            Ok(Box::new(move |x| if x > 0.0 { normal::density((x.ln() - m) / sd) / (sd * x) } else { 0.0 }))
        }
        _ => {
            let (m, sd) = bell(y)?;
            Ok(Box::new(move |x| normal::density((x - m) / sd) / sd))
        }
    }
}

fn histogram(subject: &Subject, sets: &[Set], look: &Look, log: bool, notes: &mut Vec<String>) -> Figure {
    const GAP: f64 = 46.0;
    let panel = if sets.len() > 1 { 158.0 } else { 340.0 };
    let top = TOP + 14.0;
    let bottom = top + (panel + GAP) * sets.len() as f64 - GAP;
    let right = subject.width - 20.0;
    let bins = look.bins.max(1);
    let how = format!("{bins} bins{}", if log { ", equally wide on the log scale" } else { "" });
    let all: Vec<&Set> = sets.iter().collect();
    let mut figure =
        frame(subject, subject.width, bottom + 100.0, &format!("{how} · {}", shown(subject, &all, look)));

    // From the smallest value to the largest.
    let f = |v: f64| if log { v.ln() } else { v };
    let back = |v: f64| if log { v.exp() } else { v };
    let (low, high) = range(sets.iter().flat_map(|s| &s.y));
    let (mut a, mut b) = (f(low), f(high));
    if a == b {
        let room = (a.abs() * 0.1).max(0.5);
        (a, b) = (a - room, b + room);
    }
    let step = (b - a) / bins as f64;
    let edge = |i: usize| back(a + step * i as f64);
    let x = Scale { low: back(a), high: back(b), from: LEFT, to: right, log };

    if sets.iter().any(|s| s.items.iter().any(|i| i.nondetect)) {
        let [detects, nondetects] = [right - 150.0, right - 80.0].map(|x| ([x, 14.0], [x + 12.0, 26.0]));
        let (fill, radius) = ((Ink::Weak, 0.85), 2.0);
        figure.shapes.push(Shape::Rect { min: detects.0, max: detects.1, radius, fill, stroke: None });
        hatch(&mut figure, nondetects.0, nondetects.1, Ink::Weak);
        figure.text([right - 133.0, 20.0], "detects", Ink::Weak, Align::Start);
        figure.text([right - 63.0, 20.0], "nondetects", Ink::Weak, Align::Start);
    }
    for (i, set) in sets.iter().enumerate() {
        let y0 = top + (panel + GAP) * i as f64;
        let y1 = y0 + panel;
        // Detects and nondetects of each bin.
        let mut counts = vec![[0usize; 2]; bins];
        for item in &set.items {
            let bin = ((f(item.y) - a) / step + 1e-9).floor().max(0.0) as usize;
            counts[bin.min(bins - 1)][usize::from(item.nondetect)] += 1;
        }
        let most = counts.iter().map(|[d, nd]| d + nd).max().unwrap_or(0) as f64;
        let mut curve: Vec<Point> = Vec::new();
        match look.curve.map(|c| fitted(c, &set.y)) {
            Some(Ok(density)) => {
                // The count expected in a bin centred there.
                curve.extend((0..=240).map(|j| {
                    let v = back(a + (b - a) * f64::from(j) / 240.0);
                    let width = if log { v * step } else { step };
                    [v, set.y.len() as f64 * density(v) * width]
                }));
            }
            Some(Err(problem)) => notes.push(format!("{}: {problem}", set.name)),
            None => {}
        }
        // Room for the curve, unless its peak would flatten the bars.
        let peak = curve.iter().map(|p| p[1]).filter(|v| *v < 2.5 * most).fold(most, f64::max);
        let y = Scale { low: 0.0, high: peak * 1.42, from: y1, to: y0, log: false };
        for tick in y.ticks(4.0).into_iter().filter(|t| t.fract() == 0.0) {
            figure.line([LEFT, y.at(tick)], [right, y.at(tick)], (Ink::Grid, 1.0));
            figure.text([LEFT - 8.0, y.at(tick)], label(tick), Ink::Weak, Align::End);
        }
        // Over the curve and the lines.
        let mut texts: Vec<(Point, String, Ink, Align)> = Vec::new();
        for (j, [detects, nondetects]) in counts.iter().enumerate().filter(|(_, c)| **c != [0, 0]) {
            let (x0, x1) = (x.at(edge(j)) + 1.0, x.at(edge(j + 1)) - 1.0);
            let (d, n) = (y.at(*detects as f64), y.at((detects + nondetects) as f64));
            if *detects > 0 {
                let (min, max, fill) = ([x0, d], [x1, y1], (set.ink(), 0.85));
                figure.shapes.push(Shape::Rect { min, max, radius: 2.0, fill, stroke: None });
            }
            if *nondetects > 0 {
                hatch(&mut figure, [x0, n], [x1, if *detects > 0 { d - 1.5 } else { y1 }], set.ink());
            }
            let text = format!(
                "{}\n{} to {}\n{detects} detects, {nondetects} nondetects",
                set.name,
                num(edge(j)),
                num(edge(j + 1))
            );
            figure.tip([x0, n.min(y1 - 8.0)], [x1, y1], text);
            if x1 - x0 >= 18.0 {
                let count = (detects + nondetects).to_string();
                texts.push(([(x0 + x1) / 2.0, n - 9.0], count, Ink::Weak, Align::Middle));
            }
        }
        // Where the curve is higher than the panel it leaves it, and comes back.
        for part in curve.split(|p| p[1] > y.high) {
            let points: Vec<Point> = part.iter().map(|p| [x.at(p[0]), y.at(p[1])]).collect();
            if points.len() > 1 {
                figure.shapes.push(Shape::Curve { points, stroke: (Ink::Text, 2.0) });
            }
        }
        let mut lines = Vec::new();
        if look.median {
            lines.push(("median", percentile(&set.y, 0.5), [2.0, 3.0]));
        }
        if look.mean {
            lines.push(("mean", mean(&set.y), [6.0, 4.0]));
        }
        // Two lines close to each other have their labels on the same side, one under the other,
        // and the outer line starts below the label it would cross.
        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
        let last = lines.last().map_or(LEFT, |l| x.at(l.1));
        let on_the_left = |at: f64| last > right - 100.0 && last - at < 110.0;
        if lines.iter().all(|l| on_the_left(x.at(l.1))) {
            lines.reverse();
        }
        for (j, (name, value, dash)) in lines.into_iter().enumerate() {
            let at = x.at(value);
            figure.dashed([at, y0 + 11.0 * j as f64], [at, y1], (Ink::Text, 1.5), dash);
            let (at, align) = if on_the_left(at) { (at - 5.0, Align::End) } else { (at + 5.0, Align::Start) };
            let text = format!("{name} {}", significant(value, 5));
            texts.push(([at, y0 + 4.0 + 14.0 * j as f64], text, Ink::Text, align));
        }
        for (at, text, ink, align) in texts {
            let text = figure.text(at, text, ink, align);
            (text.size, text.halo) = (11.0, true);
        }
        for item in &set.items {
            let at = x.at(item.y);
            figure.line([at, y1 + 2.0], [at, y1 + 8.0], (set.ink(), 1.0));
        }
        figure.line([LEFT, y1], [right, y1], (Ink::Axis, 1.0));
        let name = format!("{} · n {}, {} ND", short(set.name, 60), set.n, set.nondetects);
        figure.text([LEFT, y0 - 11.0], name, Ink::Text, Align::Start);
        figure.text([14.0, (y0 + y1) / 2.0], "Count", Ink::Text, Align::Middle).vertical = true;
    }
    for tick in x.ticks(8.0) {
        figure.text([x.at(tick), bottom + 18.0], label(tick), Ink::Weak, Align::Middle);
    }
    let axis = format!("{}{}", short(subject.axis, 60), if log { " (log scale)" } else { "" });
    figure.text([(LEFT + right) / 2.0, bottom + 36.0], axis, Ink::Text, Align::Middle);
    let curve = look.curve.map(|c| {
        let name = c.label().to_lowercase();
        format!("Curve: {name} distribution fitted to the values shown; it is not a goodness-of-fit test.")
    });
    let ticks = "Ticks under the bars: the single values.";
    caption(&mut figure, subject, bottom + 60.0, &[ticks, &curve.unwrap_or_default()]);
    figure
}

/// A light area with lines at 45 degrees: the nondetects.
fn hatch(figure: &mut Figure, min: Point, max: Point, ink: Ink) {
    figure.shapes.push(Shape::Rect { min, max, radius: 0.0, fill: (ink, 0.16), stroke: None });
    let [w, h] = [max[0] - min[0], max[1] - min[1]];
    let mut c = 5.0;
    while c < w + h {
        // The part inside the rectangle of the line x + y = c, from its top left corner.
        let (from, to) = ((c - h).max(0.0), c.min(w));
        let at = |x: f64| [min[0] + x, min[1] + c - x];
        figure.line(at(from), at(to), (ink, 1.4));
        c += 7.0;
    }
}

fn qq_plot(subject: &Subject, plots: &[(&Set, QqPlot)], look: &Look) -> Figure {
    let log = look.distribution == Focus::Lognormal;
    let gamma = look.distribution == Focus::Gamma;
    let own = look.marks.iter().filter(|(_, v)| !log || *v > 0.0);
    let right = subject.width - if own.clone().count() > 0 { MARGIN } else { 20.0 };
    let bottom = 424.0;
    let sets: Vec<&Set> = plots.iter().map(|(s, _)| *s).collect();
    let name = look.distribution.label();
    let title = format!("{}: {} Q-Q plot", subject.title, name.to_lowercase());
    let subject = &Subject { title: &title, ..*subject };
    let mut figure = frame(subject, subject.width, 518.0, &shown(subject, &sets, look));
    point_key(&mut figure, &sets, look);
    let values = sets.iter().flat_map(|s| &s.y).chain(own.map(|(_, v)| v));
    let y = Scale { from: bottom, to: TOP, ..Scale::around(range(values), 0.08, log, bottom, TOP) };
    let x = range(plots.iter().flat_map(|(_, p)| &p.x));
    let (first, last) = x;
    let x = Scale::around(x, 0.04, false, LEFT, right);
    value_axis(&mut figure, subject.axis, y, right);
    for tick in x.ticks(8.0) {
        figure.line([x.at(tick), TOP], [x.at(tick), bottom], (Ink::Grid, 1.0));
        figure.text([x.at(tick), bottom + 15.0], label(tick), Ink::Weak, Align::Middle);
    }
    // The heights of the line and of the band, in logarithms in the lognormal plot.
    let (floor, ceiling) = if log { (y.low.ln(), y.high.ln()) } else { (y.low, y.high) };
    let height = |v: f64| bottom + (v - floor) / (ceiling - floor) * (TOP - bottom);
    let inside = |v: f64| height(v).clamp(TOP, bottom);
    let band = look.band && !look.counts_nondetects();
    if band {
        for (set, plot) in plots {
            let side = |sign: f64| {
                let points = (0..=120).map(|i| first + (last - first) * f64::from(i) / 120.0);
                // Each series only as far as its own quantiles.
                let own = points.filter(|v| (plot.x[0]..=plot.x[plot.x.len() - 1]).contains(v));
                own.map(|v| [x.at(v), inside(plot.line(v) + sign * plot.band(v))]).collect::<Vec<Point>>()
            };
            let (upper, lower) = (side(1.0), side(-1.0));
            if upper.len() > 1 {
                figure.shapes.push(Shape::Band { upper, lower, fill: (set.ink(), 0.13) });
            }
        }
    }
    marks(&mut figure, own_marks(look, y), right, (TOP, bottom));
    if look.line {
        for (set, plot) in plots {
            // Where the line enters the graph and where it leaves it.
            let at = |v: f64| if plot.slope > 0.0 { (v - plot.intercept) / plot.slope } else { x.low };
            let (from, to) = (at(floor).max(x.low), at(ceiling).min(x.high));
            if plot.slope > 0.0 && from < to {
                let ends = [from, to].map(|v| [x.at(v), height(plot.line(v))]);
                figure.line(ends[0], ends[1], (set.ink(), 2.0));
            }
        }
    }
    // Three colours are enough on their own.
    let form = |i: usize| if plots.len() > 3 { i % 4 } else { 0 };
    for (i, (set, plot)) in plots.iter().enumerate() {
        for ((q, v), item) in plot.x.iter().zip(&plot.y).zip(&set.items) {
            point(&mut figure, [x.at(*q), height(*v)], 4.3, set, item, form(i));
        }
    }
    for (i, (set, plot)) in plots.iter().enumerate() {
        let y = TOP + 14.0 + 19.0 * i as f64;
        marker(&mut figure, [LEFT + 18.0, y], 5.0, set.ink(), false, form(i));
        let fit = look.tests.map(|alpha| gof::conclusion(&set.y, alpha, look.distribution));
        let fit = fit.map(|fit| format!(": {}", gof::phrase(fit))).unwrap_or_default();
        let text = format!("{}{fit} · R {}", short(set.name, 40), significant(plot.r, 3));
        figure.text([LEFT + 29.0, y], text, Ink::Text, Align::Start).halo = true;
    }
    figure.line([LEFT, bottom], [right, bottom], (Ink::Axis, 1.0));
    let axis =
        if gamma { "Theoretical quantiles (gamma)" } else { "Theoretical quantiles (standard normal)" };
    figure.text([(LEFT + right) / 2.0, bottom + 33.0], axis, Ink::Text, Align::Middle);
    let line = if look.line { "Line: least squares." } else { "" };
    let band = if band { "Band: 95% pointwise interval if the distribution is right." } else { "" };
    let positions = match gamma {
        _ if look.counts_nondetects() => {
            "Quantiles that count the nondetects: plotting positions for several detection limits (Helsel-Cohn)."
        }
        true => "Positions (i-0.5)/n and bias-corrected shape, as ProUCL.",
        false => "Blom plotting positions, as ProUCL.",
    };
    let tests = look.tests.map(|alpha| {
        format!(
            "The conclusion is that of the tests at {}% confidence.",
            significant(100.0 * (1.0 - alpha), 4)
        )
    });
    caption(&mut figure, subject, 482.0, &[line, band, tests.as_deref().unwrap_or_default(), positions]);
    figure
}

#[cfg(test)]
mod tests {
    use super::*;
    use openucl_core::Observation;

    fn series(values: &[(f64, bool)]) -> Series {
        Series {
            point: String::new(),
            parameter: "Zn".into(),
            observations: values.iter().map(|&(value, nondetect)| Observation { value, nondetect }).collect(),
            missing: 0,
            left_out: 0,
            times: vec![],
            clock: Default::default(),
            rows: (1..=values.len()).collect(),
        }
    }

    const SUBJECT: Subject =
        Subject { title: "Zn by Zone", axis: "Zn", file: "a.xls", ignored: false, width: 780.0 };

    fn drawn(kind: Kind, all: &[Series], look: &Look) -> Result<Drawing, String> {
        let groups: Vec<Group> = (all.iter().enumerate())
            .map(|(color, series)| Group { name: format!("G{color}"), color, series, trend: None })
            .collect();
        let drawing = draw(kind, &SUBJECT, &groups, look)?;
        let svg = drawing.figure.svg(false);
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
        Ok(drawing)
    }

    fn sample() -> Series {
        series(&[(10.0, true), (2.0, false), (5.0, false), (700.0, false), (20.0, false), (10.0, false)])
    }

    #[test]
    fn the_scale_is_logarithmic_over_a_hundred_times_unless_told() {
        let mut look = Look::default();
        for kind in [Kind::BoxPlot, Kind::Histogram] {
            look.log = None;
            assert!(drawn(kind, &[sample()], &look).unwrap().log);
            look.log = Some(false);
            assert!(!drawn(kind, &[sample()], &look).unwrap().log);
            look.log = Some(true);
            let zero = drawn(kind, &[series(&[(0.0, false), (5.0, false), (6.0, false)])], &look).unwrap();
            assert!(!zero.log && !zero.can_log);
        }
    }

    #[test]
    fn nondetects_at_the_limit_at_half_or_hidden() {
        let min = |nondetects| {
            let look = Look { nondetects, ..Look::default() };
            let d =
                drawn(Kind::BoxPlot, &[series(&[(4.0, true), (6.0, false), (8.0, false)])], &look).unwrap();
            assert_eq!(d.rows[0].1[1..3], ["3", "1"], "the counts do not change");
            d.rows[0].1[3].clone()
        };
        assert_eq!(
            [Nondetects::AtLimit, Nondetects::HalfLimit, Nondetects::Hidden].map(min),
            ["4", "2", "6"]
        );
        let hidden = Look { nondetects: Nondetects::Hidden, ..Look::default() };
        let problem = drawn(Kind::BoxPlot, &[series(&[(4.0, true)])], &hidden).unwrap_err();
        assert_eq!(problem, "G0: only nondetects, not shown.");
    }

    /// Every value is under the mouse once, with its row; the bins hold them all.
    #[test]
    fn every_value_is_drawn() {
        let look = Look { bins: 7, ..Look::default() };
        for kind in [Kind::BoxPlot, Kind::QqPlot] {
            let tips = drawn(kind, &[sample()], &look).unwrap().figure.tips;
            for (row, text) in [(1, "G0: <10 (nondetect)"), (4, "G0: 700"), (6, "G0: 10")] {
                let wanted = format!("{text}\nrow {row} of the data");
                assert_eq!(tips.iter().filter(|t| t.text == wanted).count(), 1, "{wanted}");
            }
        }
        for log in [false, true] {
            let look = Look { log: Some(log), ..look.clone() };
            let tips = drawn(Kind::Histogram, &[sample()], &look).unwrap().figure.tips;
            let count = |t: &str| t.split_whitespace().filter_map(|w| w.parse::<usize>().ok()).sum::<usize>();
            assert_eq!(tips.iter().filter_map(|t| t.text.lines().last()).map(count).sum::<usize>(), 6);
        }
    }

    /// Few values, equal values, one value: a graph or a reason, never a fault.
    #[test]
    fn hard_data_give_a_graph_or_a_reason() {
        let same = series(&[(5.0, false); 6]);
        let one = series(&[(5.0, false)]);
        let below = series(&[(-3.0, false), (0.0, false), (2.0, false), (9.0, false)]);
        for curve in [Focus::Normal, Focus::Gamma, Focus::Lognormal] {
            let look = Look { curve: Some(curve), distribution: curve, ..Look::default() };
            for data in [&same, &one, &below] {
                for kind in [Kind::BoxPlot, Kind::Histogram] {
                    assert!(drawn(kind, std::slice::from_ref(data), &look).is_ok());
                }
                let _ = drawn(Kind::QqPlot, std::slice::from_ref(data), &look);
            }
        }
        assert!(drawn(Kind::QqPlot, &[one], &Look::default()).unwrap_err().contains("at least 3 values"));
        let many = vec![sample(); 9];
        assert!(
            drawn(Kind::QqPlot, &many, &Look::default()).unwrap_err().starts_with("9 series are too many")
        );
        assert!(drawn(Kind::BoxPlot, &many, &Look::default()).is_ok());
    }

    #[test]
    fn names_of_the_lines_keep_apart_and_inside() {
        let near = [("A", 10.0), ("B", 10.5), ("C", 2.1), ("D", 2.0)].map(|(n, v)| (n.to_string(), v));
        let look = Look { marks: near.to_vec(), log: Some(true), ..Look::default() };
        let figure = drawn(Kind::BoxPlot, &[sample()], &look).unwrap().figure;
        let mut heights: Vec<f64> = (figure.tips.iter())
            .filter(|t| t.max[0] == figure.width)
            .map(|t| (t.min[1] + t.max[1]) / 2.0)
            .collect();
        heights.sort_by(f64::total_cmp);
        assert_eq!(heights.len(), 5, "with the largest detection limit");
        assert!(heights.windows(2).all(|w| w[1] - w[0] >= 31.9), "{heights:?}");
        assert!(heights[0] >= TOP && heights[4] <= 420.0, "{heights:?}");
    }
}
