//! The graph of a trend: the values in time with their straight lines, and the residuals of the
//! OLS line.

use openucl_core::format::significant;
use openucl_core::gof::ShapiroWilk;
use openucl_core::qq::QqPlot;
use openucl_core::{date, trend::Trend};
use openucl_data::Clock;

use super::{
    Drawing, Group, LEFT, Look, Scale, Subject, caption, frame, grid, label, marker, range, short, value_name,
};
use crate::figure::{Align, Figure, Ink, Point, Shape};
use crate::trend::{below_zero, conclusion, p_text, per, residuals, time_text};
use crate::{num, percent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    None,
    /// The limits of the Theil-Sen slope.
    TheilSen,
    /// The confidence limits of the OLS line.
    Confidence,
    /// Those, and the prediction limits of a new value.
    Prediction,
}

/// What the graph of the trend shows.
#[derive(Debug, Clone, PartialEq)]
pub struct TrendLook {
    /// The residuals of the OLS line, for a single series, instead of its values.
    pub residuals: bool,
    pub theil_sen: bool,
    pub ols: bool,
    /// The values joined in the order of their times.
    pub join: bool,
    pub band: Band,
    /// Several series: one panel each, on the same vertical scale or each on its own.
    pub panels: bool,
    pub same_scale: bool,
    /// The name of the axis of the times.
    pub time: String,
    pub alpha: f64,
}

impl Default for TrendLook {
    fn default() -> Self {
        Self {
            residuals: false,
            theil_sen: true,
            ols: false,
            join: true,
            band: Band::None,
            panels: false,
            same_scale: true,
            time: "event".into(),
            alpha: 0.05,
        }
    }
}

/// A series as it is drawn.
struct Line<'a> {
    group: &'a Group<'a>,
    fit: Option<&'a Trend>,
    /// Time, value and place in the series, in the order of the times.
    points: Vec<(f64, f64, usize)>,
    first: f64,
    last: f64,
    form: usize,
}

/// A height at every time.
type Height<'a> = Box<dyn Fn(f64) -> f64 + 'a>;
type Limits<'a> = Box<dyn Fn(f64) -> (f64, f64) + 'a>;

impl Line<'_> {
    fn ink(&self) -> Ink {
        Ink::Series(self.group.color)
    }

    fn nondetect(&self, i: usize) -> bool {
        self.group.series.observations[i].nondetect
    }

    /// The straight lines at a time, and whether they are dashed.
    fn straight(&self, look: &TrendLook) -> Vec<(bool, Height<'_>)> {
        let mut out: Vec<(bool, Height)> = Vec::new();
        let Some(fit) = self.fit else { return out };
        if look.ols {
            out.push((true, Box::new(|t| fit.regression.at(t))));
        }
        if let Some(line) = fit.theil_sen.as_ref().filter(|_| look.theil_sen) {
            out.push((false, Box::new(|t| line.at(t))));
        }
        out
    }

    /// The bands at a time, lower and upper limit, with their opacity.
    fn bands(&self, look: &TrendLook) -> Vec<(f64, Limits<'_>)> {
        let mut out: Vec<(f64, Limits)> = Vec::new();
        let Some(fit) = self.fit else { return out };
        let line = &fit.regression;
        let k = line.errors(look.alpha);
        if look.ols && look.band == Band::Prediction {
            out.push((0.11, Box::new(move |t| around(line.at(t), k * line.prediction_error(t)))));
        }
        if look.ols && matches!(look.band, Band::Confidence | Band::Prediction) {
            out.push((0.2, Box::new(move |t| around(line.at(t), k * line.error(t)))));
        }
        if let Some(line) = fit.theil_sen.as_ref().filter(|_| look.theil_sen && look.band == Band::TheilSen) {
            let (time, value) = line.center;
            let limits = move |t: f64| {
                let [a, b] = [line.lower, line.upper].map(|slope| value + slope * (t - time));
                (a.min(b), a.max(b))
            };
            out.push((0.2, Box::new(limits)));
        }
        out
    }

    fn tip(&self, (time, value, i): (f64, f64, usize), text: Option<String>) -> String {
        let series = self.group.series;
        let (below, kind) = if self.nondetect(i) { ("<", " (nondetect)") } else { ("", "") };
        let text = text.unwrap_or_else(|| format!("{below}{}{kind}", num(value)));
        let place = series.rows.get(i).map_or(String::new(), |row| format!("\nrow {row} of the data"));
        let time = match series.clock {
            Clock::Events => format!("event {}", num(time)),
            clock => time_text(clock, time),
        };
        format!("{}\n{time}: {text}{place}", self.group.name)
    }

    /// The conclusion and the slopes, in words.
    fn legend(&self, look: &TrendLook) -> [String; 2] {
        let Some(fit) = self.fit else { return ["trend not computed".into(), String::new()] };
        let (unit, name) = per(self.group.series.clock);
        let word = match conclusion(&fit.mann_kendall, look.alpha) {
            "increasing" => "Increasing",
            "decreasing" => "Decreasing",
            _ => "No trend shown",
        };
        let slope = |v: f64| significant(v * unit, 4);
        let sen = fit.theil_sen.as_ref().filter(|_| look.theil_sen);
        let sen = sen.map(|line| format!("Theil-Sen {}", slope(line.slope)));
        let ols = look.ols.then(|| format!("OLS {}", slope(fit.regression.slope)));
        let slopes: Vec<String> = sen.into_iter().chain(ols).collect();
        let slopes = match slopes.is_empty() {
            true => String::new(),
            false => format!("{} per {name}", slopes.join(" · ")),
        };
        [format!("{word} ({})", p_text(fit.mann_kendall.p_value())), slopes]
    }
}

fn around(middle: f64, half: f64) -> (f64, f64) {
    (middle - half, middle + half)
}

/// The most series on one graph, and the most panels.
pub const MOST_LINES: usize = 8;
pub const MOST_PANELS: usize = 24;

pub fn draw(subject: &Subject, groups: &[Group], look: &Look) -> Result<Drawing, String> {
    let log_wanted = look.log == Some(true);
    let look = &look.trend;
    let most = if look.panels { MOST_PANELS } else { MOST_LINES };
    if groups.len() > most {
        return Err(format!(
            "{} series are too many for {} (up to {most}): choose one of them on the left{}.",
            groups.len(),
            if look.panels { "one panel each" } else { "one graph" },
            if look.panels { "" } else { ", or one panel each on the right" }
        ));
    }
    let (mut lines, mut notes) = (Vec::new(), Vec::new());
    for (i, group) in groups.iter().enumerate() {
        let series = group.series;
        let mut points: Vec<(f64, f64, usize)> = (series.times.iter().zip(&series.observations).enumerate())
            .map(|(i, (t, o))| (*t, o.value, i))
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            notes.push(format!("{}: no values.", group.name));
            continue;
        };
        let (first, last) = (first.0, last.0);
        let fit = match group.trend {
            Some(Ok(fit)) => Some(fit),
            Some(Err(problem)) => {
                notes.push(format!("{}: no trend: {problem}", group.name));
                None
            }
            None => None,
        };
        // Three colours are enough on their own.
        let form = if groups.len() > 3 { i % 4 } else { 0 };
        lines.push(Line { group, fit, points, first, last, form });
    }
    if lines.is_empty() {
        return Err(notes.join(" "));
    }
    let can_log = lines.iter().all(|l| l.points.iter().all(|p| p.1 > 0.0));
    let log = can_log && log_wanted;
    let figure = match &lines[..] {
        [line] if look.residuals && line.fit.is_none() => return Err(notes.join(" ")),
        [line] if look.residuals => residual_plots(subject, line, look)?,
        _ => in_time(subject, &lines, look, log),
    };
    let many = lines.len() > 1;
    if many {
        for line in &lines {
            let warning =
                line.fit.and_then(|fit| below_zero(line.group.series, fit, look.theil_sen, look.ols));
            notes.extend(warning.map(|text| format!("{}: {text}", line.group.name)));
        }
    }
    let rows = lines.iter().filter(|_| many).map(|line| {
        let series = line.group.series;
        let nondetects = series.observations.iter().filter(|o| o.nondetect).count();
        let counts = [line.group.name.clone(), series.observations.len().to_string(), nondetects.to_string()];
        let unit = per(series.clock).0;
        let values = |fit: &Trend| {
            let line = fit.theil_sen.as_ref();
            let limits = [line.map(|l| l.slope), line.map(|l| l.lower), line.map(|l| l.upper)];
            let ols = Some(fit.regression.slope);
            let slopes = limits.into_iter().chain([ols]).map(|v| num(v.map(|v| v * unit)));
            let mann_kendall = [num(fit.mann_kendall.s), num(fit.mann_kendall.p_value())];
            let r2 = significant(fit.regression.r2, 3);
            mann_kendall.into_iter().chain(slopes).chain([r2]).collect::<Vec<_>>()
        };
        let values = line.fit.map_or_else(|| vec!["-".to_string(); 7], values);
        (line.group.color, counts.into_iter().chain(values).collect())
    });
    let rows: Vec<_> = rows.collect();
    let columns: &[&str] = match many {
        true => &["Series", "n", "ND", "S", "p", "Theil-Sen slope", "LCL", "UCL", "OLS slope", "R²"],
        false => &[],
    };
    Ok(Drawing { figure, columns, rows, notes, log, can_log })
}

/// The name of the times, and what they are.
fn time_name(line: &Line, look: &TrendLook) -> (String, &'static str) {
    match line.group.series.clock {
        Clock::Events => ("Event".into(), "events in the order of the data"),
        Clock::Numbers => (short(&look.time, 60), "times read from the data"),
        Clock::Dates => (short(&look.time, 60), "times read from the dates"),
    }
}

/// The ticks of the times, with their texts.
fn time_ticks(clock: Clock, x: Scale) -> Vec<(f64, String)> {
    let most = (x.to - x.from) / 72.0;
    if clock != Clock::Dates {
        let whole = |v: &f64| clock != Clock::Events || v.fract() == 0.0;
        return x.ticks(most.min(8.0)).into_iter().filter(whole).map(|v| (v, label(v))).collect();
    }
    let months = (x.high - x.low) / 30.44;
    if months < 3.0 {
        let mut days: Vec<f64> = x.ticks(most.min(5.0)).into_iter().filter(|v| v.fract() == 0.0).collect();
        days.dedup();
        return days.into_iter().map(|v| (v, date::text(v))).collect();
    }
    let steps = [1, 2, 3, 6, 12, 24, 60, 120, 240, 600, 1200];
    let step = steps.into_iter().find(|s| months / *s as f64 <= most).unwrap_or(6000);
    let (year, month, _) = date::of(x.low);
    let start = (year * 12 + month - 1).div_euclid(step) * step;
    (0..)
        .map(|i| start + i * step)
        .map(|m| (date::month_start(m.div_euclid(12), m.rem_euclid(12) + 1), m))
        .take_while(|(at, _)| *at <= x.high)
        .filter(|(at, _)| *at >= x.low)
        .map(|(at, m)| {
            let (year, month) = (m.div_euclid(12), m.rem_euclid(12) + 1);
            (at, if step >= 12 { year.to_string() } else { format!("{year}-{month:02}") })
        })
        .collect()
}

fn time_scale(low: f64, high: f64, from: f64, to: f64) -> Scale {
    let room = if high > low { (high - low) * 0.025 } else { 1.0 };
    Scale { low: low - room, high: high + room, from, to, log: false }
}

fn time_axis(figure: &mut Figure, clock: Clock, x: Scale, y: f64, texts: bool) {
    figure.line([x.from, y], [x.to, y], (Ink::Axis, 1.0));
    for (at, text) in time_ticks(clock, x) {
        figure.line([x.at(at), y], [x.at(at), y + 4.0], (Ink::Axis, 1.0));
        if texts {
            figure.text([x.at(at), y + 16.0], text, Ink::Weak, Align::Middle);
        }
    }
}

enum Sign {
    Value(bool),
    Solid,
    Dashed,
    Area(f64),
}

/// What the signs mean, from the left, on as many rows as they need. Returns where they end.
fn key(figure: &mut Figure, signs: Vec<(Sign, String)>, mut y: f64) -> f64 {
    let mut x = 20.0;
    for (sign, name) in signs {
        let room = if matches!(sign, Sign::Value(_)) { 15.0 } else { 33.0 };
        let width = room + 6.3 * name.chars().count() as f64;
        if x > 20.0 && x + width > figure.width - 16.0 {
            (x, y) = (20.0, y + 18.0);
        }
        match sign {
            Sign::Value(nondetect) => marker(figure, [x + 5.0, y], 4.0, Ink::Weak, nondetect, 0),
            Sign::Solid => figure.line([x, y], [x + 26.0, y], (Ink::Text, 2.2)),
            Sign::Dashed => figure.dashed([x, y], [x + 26.0, y], (Ink::Text, 2.2), [7.0, 4.5]),
            Sign::Area(opacity) => figure.shapes.push(Shape::Rect {
                min: [x, y - 6.0],
                max: [x + 26.0, y + 6.0],
                radius: 2.0,
                fill: (Ink::Weak, opacity),
                stroke: None,
            }),
        }
        figure.text([x + room, y], name, Ink::Weak, Align::Start);
        x += width + 16.0;
    }
    y
}

/// The name, the conclusion and the slopes: on one row when there is room. Returns the next row.
fn heading(figure: &mut Figure, line: &Line, look: &TrendLook, many: bool, y: f64) -> f64 {
    let [conclusion, slopes] = line.legend(look);
    let name = if many { format!("{}: ", short(&line.group.name, 36)) } else { String::new() };
    marker(figure, [26.0, y], 5.0, line.ink(), false, line.form);
    let whole = format!("{name}{conclusion} · {slopes}");
    if slopes.is_empty() || 38.0 + 6.4 * whole.chars().count() as f64 > figure.width {
        figure.text([38.0, y], format!("{name}{conclusion}"), Ink::Text, Align::Start);
        if slopes.is_empty() {
            return y + 19.0;
        }
        figure.text([38.0, y + 17.0], slopes, Ink::Text, Align::Start);
        return y + 38.0;
    }
    figure.text([38.0, y], whole, Ink::Text, Align::Start);
    y + 19.0
}

/// The heights the series, their lines and their bands need; on a logarithmic scale the values
/// alone, because a line can reach zero.
fn heights<'a>(lines: impl Iterator<Item = &'a Line<'a>>, look: &TrendLook, log: bool) -> (f64, f64) {
    let mut all = Vec::new();
    for line in lines {
        all.extend(line.points.iter().map(|p| p.1));
        // Lines and bands are farthest at the ends.
        for t in [line.first, line.last].into_iter().filter(|_| !log) {
            all.extend(line.straight(look).iter().map(|(_, at)| at(t)));
            all.extend(line.bands(look).iter().flat_map(|(_, at)| <[f64; 2]>::from(at(t))));
        }
    }
    range(all.iter())
}

fn in_time(subject: &Subject, lines: &[Line], look: &TrendLook, log: bool) -> Figure {
    let many = lines.len() > 1;
    let panels = many && look.panels;
    let right = subject.width - 20.0;
    let clock = lines[0].group.series.clock;
    let (name, what) = time_name(&lines[0], look);
    let nondetects = lines.iter().any(|l| (0..l.points.len()).any(|i| l.nondetect(i)));
    let values = match (subject.ignored, nondetects) {
        (true, _) => "nondetects ignored: every value counted as detected",
        (_, true) => "nondetects at their detection limit",
        _ => "every value detected",
    };
    let mut figure = frame(subject, subject.width, 0.0, &format!("{what} · {values}"));

    let level = percent(1.0 - look.alpha);
    let fits = lines.iter().any(|l| l.fit.is_some());
    let mut signs = vec![(Sign::Value(false), "value".to_string())];
    if nondetects {
        signs = vec![(Sign::Value(false), "detect".into()), (Sign::Value(true), "nondetect".into())];
    }
    if look.theil_sen && fits {
        signs.push((Sign::Solid, "Theil-Sen".into()));
        if look.band == Band::TheilSen {
            signs.push((Sign::Area(0.3), format!("{level}% limits of the slope")));
        }
    }
    if look.ols && fits {
        signs.push((Sign::Dashed, "Least squares (OLS)".into()));
        if matches!(look.band, Band::Confidence | Band::Prediction) {
            signs.push((Sign::Area(0.4), format!("{level}% confidence of the line")));
        }
        if look.band == Band::Prediction {
            signs.push((Sign::Area(0.18), format!("{level}% prediction of a value")));
        }
    }
    let mut y = key(&mut figure, signs, 62.0) + 24.0;

    let (first, last) = range(lines.iter().flat_map(|l| [&l.first, &l.last]));
    let x = time_scale(first, last, LEFT, right);
    let start = y;
    if panels {
        let same = look.same_scale.then(|| heights(lines.iter(), look, log));
        for (i, line) in lines.iter().enumerate() {
            let top = heading(&mut figure, line, look, true, y);
            let bottom = top + 130.0;
            let reach = same.unwrap_or_else(|| heights([line].into_iter(), look, log));
            let last = i + 1 == lines.len();
            plot(&mut figure, std::slice::from_ref(line), look, x, (reach, log), (top, bottom), true);
            time_axis(&mut figure, clock, x, bottom, last);
            y = bottom + 24.0;
        }
        y -= 24.0;
    } else {
        for line in lines {
            y = heading(&mut figure, line, look, many, y);
        }
        let bottom = y + 340.0;
        plot(&mut figure, lines, look, x, (heights(lines.iter(), look, log), log), (y, bottom), !many);
        time_axis(&mut figure, clock, x, bottom, true);
        y = bottom;
    }
    value_name(&mut figure, subject.axis, log, (start + y) / 2.0);
    figure.text([(LEFT + right) / 2.0, y + 35.0], name, Ink::Text, Align::Middle);
    let turning = "The limits of the slope turn around the median time and the median value.";
    let holding = "The OLS bands hold if the residuals follow a normal distribution.";
    let curved = "On a logarithmic scale a straight line looks curved; it is drawn where it is above zero.";
    let sentences = [
        if look.theil_sen && look.band == Band::TheilSen { turning } else { "" },
        if look.ols && matches!(look.band, Band::Confidence | Band::Prediction) { holding } else { "" },
        if log && (look.theil_sen || look.ols) { curved } else { "" },
    ];
    caption(&mut figure, subject, y + 60.0, &sentences);
    figure
}

/// Values, lines and bands between two heights. `alone`: a single series, whose lines can be in
/// the colour of the texts.
fn plot(
    figure: &mut Figure,
    lines: &[Line],
    look: &TrendLook,
    x: Scale,
    (reach, log): ((f64, f64), bool),
    (top, bottom): (f64, f64),
    alone: bool,
) {
    let y = Scale::around(reach, 0.06, log, bottom, top);
    let positive = lines.iter().all(|l| l.points.iter().all(|p| p.1 >= 0.0));
    if !log && positive && y.low < 0.0 {
        let zero = y.at(0.0);
        let (min, max, fill) = ([x.from, zero], [x.to, bottom], (Ink::Grid, 0.6));
        figure.shapes.push(Shape::Rect { min, max, radius: 0.0, fill, stroke: None });
    }
    grid(figure, y, x.to);
    if !log && positive && y.low < 0.0 {
        let zero = y.at(0.0);
        figure.line([x.from, zero], [x.to, zero], (Ink::Axis, 1.0));
        if bottom - zero > 17.0 {
            let text = "below zero: not a possible concentration";
            figure.text([x.from + 8.0, bottom - 9.0], text, Ink::Weak, Align::Start).size = 11.0;
        }
    }
    let times = |line: &Line| {
        let (first, last) = (line.first, line.last);
        let mut times: Vec<f64> = (0..=160).map(|i| first + (last - first) * f64::from(i) / 160.0).collect();
        // Where the limits of the Theil-Sen slope cross.
        times.extend(line.fit.and_then(|f| f.theil_sen.as_ref()).map(|l| l.center.0));
        times.sort_by(f64::total_cmp);
        times
    };
    for line in lines.iter().filter(|l| l.last > l.first) {
        for (opacity, limits) in line.bands(look) {
            let side = |upper: bool| {
                let height = |t: f64| if upper { limits(t).1 } else { limits(t).0 };
                let at = |t: &f64| [x.at(*t), y.at(height(*t).clamp(y.low, y.high))];
                times(line).iter().map(at).collect::<Vec<Point>>()
            };
            figure.shapes.push(Shape::Band {
                upper: side(true),
                lower: side(false),
                fill: (line.ink(), opacity),
            });
        }
    }
    for line in lines.iter().filter(|l| look.join && l.points.len() > 1) {
        let points = line.points.iter().map(|p| [x.at(p.0), y.at(p.1)]).collect();
        figure.shapes.push(Shape::Curve { points, stroke: (line.ink(), 1.2) });
    }
    for line in lines.iter().filter(|l| l.last > l.first) {
        let ink = if alone { Ink::Text } else { line.ink() };
        for (dashed, height) in line.straight(look) {
            let mut times = times(line);
            if log {
                // Up to the edge of the graph, where the curve is steep.
                let (first, last) = (height(line.first), height(line.last));
                let at = |v: f64| line.first + (v - first) / (last - first) * (line.last - line.first);
                let edges = [y.low * (1.0 + 1e-9), y.high * (1.0 - 1e-9)].map(at);
                times.extend(edges.into_iter().filter(|t| (line.first..line.last).contains(t)));
                times.sort_by(f64::total_cmp);
            }
            let points: Vec<[f64; 2]> = times.into_iter().map(|t| [t, height(t)]).collect();
            // On a logarithmic scale the line can leave the graph.
            let outside = |p: &[f64; 2]| !(y.low..=y.high).contains(&p[1]);
            for part in points.split(outside) {
                let part: Vec<Point> = part.iter().map(|p| [x.at(p[0]), y.at(p[1])]).collect();
                let (Some(from), Some(to)) = (part.first(), part.last()) else { continue };
                match (dashed, log) {
                    (true, false) => figure.dashed(*from, *to, (ink, 2.2), [7.0, 5.0]),
                    (false, false) => figure.line(*from, *to, (ink, 2.4)),
                    (true, true) => dashes(figure, &part, (ink, 2.2)),
                    (false, true) => figure.shapes.push(Shape::Curve { points: part, stroke: (ink, 2.4) }),
                }
            }
        }
    }
    for line in lines {
        for &point in &line.points {
            let at = [x.at(point.0), y.at(point.1)];
            marker(figure, at, 4.3, line.ink(), line.nondetect(point.2), line.form);
            figure.tip(at.map(|c| c - 6.0), at.map(|c| c + 6.0), line.tip(point, None));
        }
    }
}

/// A dashed curve: strokes of 7 and gaps of 5 along it.
pub(super) fn dashes(figure: &mut Figure, points: &[Point], stroke: (Ink, f64)) {
    let (mut along, mut stretch) = (0.0, Vec::new());
    for pair in points.windows(2) {
        let length = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        let pieces = length.ceil().max(1.0);
        for i in 0..pieces as usize {
            let on = along % 12.0 < 7.0;
            let share = i as f64 / pieces;
            if on {
                stretch.push([0, 1].map(|k| pair[0][k] + share * (pair[1][k] - pair[0][k])));
            } else if stretch.len() > 1 {
                figure.shapes.push(Shape::Curve { points: std::mem::take(&mut stretch), stroke });
            }
            along += length / pieces;
        }
    }
    if stretch.len() > 1 {
        figure.shapes.push(Shape::Curve { points: stretch, stroke });
    }
}

/// The residuals of the OLS line, in units of its scale: in time, and against the quantiles of
/// a normal distribution.
fn residual_plots(subject: &Subject, line: &Line, look: &TrendLook) -> Result<Figure, String> {
    let Some(fit) = line.fit else { return Err("no residuals without the OLS line.".into()) };
    let scale = fit.regression.scale;
    if scale <= 1e-12 * fit.regression.total.sqrt() {
        return Err("every value is on the OLS line: there are no residuals to show.".into());
    }
    let all: Vec<f64> = residuals(line.group.series, fit).map(|v| v / scale).collect();
    let title = format!("{}: residuals of the OLS line", subject.title);
    let subject = &Subject { title: &title, ..*subject };
    let how = format!("residual = value - line, in units of the scale ({})", num(scale));
    let mut figure = frame(subject, subject.width, 0.0, &how);
    let (top, bottom) = (92.0, 372.0);
    let gap = 64.0;
    let half = (subject.width - LEFT - 20.0 - gap) / 2.0;
    let largest = all.iter().fold(2.2, |most: f64, v| most.max(v.abs())) * 1.08;
    let y = Scale { low: -largest, high: largest, from: bottom, to: top, log: false };

    let x = time_scale(line.first, line.last, LEFT, LEFT + half);
    let write = |figure: &mut Figure, x: f64, text: &str| {
        figure.text([x, top - 16.0], text, Ink::Text, Align::Start).size = 13.0;
    };
    write(&mut figure, LEFT, "In time");
    grid(&mut figure, y, x.to);
    figure.line([x.from, y.at(0.0)], [x.to, y.at(0.0)], (Ink::Text, 1.5));
    time_axis(&mut figure, line.group.series.clock, x, bottom, true);
    figure.text([LEFT + half / 2.0, bottom + 35.0], time_name(line, look).0, Ink::Text, Align::Middle);
    value_name(&mut figure, "Residual / scale", false, (top + bottom) / 2.0);

    let from = LEFT + half + gap;
    let plot = QqPlot::normal(&all).map_err(|e| e.0)?;
    let (low, high) = range(plot.x.iter());
    let q = Scale::around((low, high), 0.06, false, from, from + half);
    let p = ShapiroWilk::compute(&all).map(|w| format!(" · Shapiro-Wilk {}", p_text(w.p_value)));
    write(&mut figure, from, &format!("Normal Q-Q{}", p.unwrap_or_default()));
    for tick in y.ticks(6.0) {
        figure.line([from, y.at(tick)], [q.to, y.at(tick)], (Ink::Grid, 1.0));
        figure.text([from - 8.0, y.at(tick)], label(tick), Ink::Weak, Align::End);
    }
    for tick in q.ticks(5.0) {
        figure.text([q.at(tick), bottom + 16.0], label(tick), Ink::Weak, Align::Middle);
    }
    figure.line([from, bottom], [q.to, bottom], (Ink::Axis, 1.0));
    figure.text([from + half / 2.0, bottom + 35.0], "Normal quantiles", Ink::Text, Align::Middle);
    let ends = [low, high].map(|v| [q.at(v), y.at((plot.intercept + plot.slope * v).clamp(y.low, y.high))]);
    figure.line(ends[0], ends[1], (Ink::Text, 1.8));

    let mut order: Vec<&(f64, f64, usize)> = line.points.iter().collect();
    order.sort_by(|a, b| all[a.2].total_cmp(&all[b.2]));
    for (rank, &&point) in order.iter().enumerate() {
        let residual = all[point.2];
        let text = line.tip(point, Some(format!("residual {}", significant(residual, 3))));
        for at in [x.at(point.0), q.at(plot.x[rank])] {
            let at = [at, y.at(residual)];
            marker(&mut figure, at, 4.3, line.ink(), line.nondetect(point.2), 0);
            figure.tip(at.map(|c| c - 6.0), at.map(|c| c + 6.0), text.clone());
        }
    }
    let nondetects = match line.group.series.observations.iter().any(|o| o.nondetect) {
        true => "Open circles: nondetects, at their detection limit.",
        false => "",
    };
    let how = "The p-value and the bands of the OLS line hold when the residuals are scattered around zero \
               with no pattern and follow a normal distribution.";
    caption(&mut figure, subject, bottom + 60.0, &[how, nondetects]);
    Ok(figure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Kind;
    use openucl_core::Observation;
    use openucl_data::Series;

    fn series(clock: Clock, start: f64, step: f64, values: &[f64]) -> Series {
        let observation = |(i, value): (usize, &f64)| Observation { value: *value, nondetect: i == 2 };
        Series {
            point: "1".into(),
            parameter: "Mn".into(),
            observations: values.iter().enumerate().map(observation).collect(),
            missing: 0,
            left_out: 0,
            times: (0..values.len()).map(|i| start + step * i as f64).collect(),
            clock,
            rows: Vec::new(),
        }
    }

    const FALLING: [f64; 8] = [90.0, 60.0, 30.0, 14.0, 9.0, 6.0, 4.0, 2.0];

    fn drawn(all: &[Series], look: &Look, width: f64) -> Result<Drawing, String> {
        let fits: Vec<_> = all.iter().map(|s| crate::trend::compute(s, 0.05)).collect();
        let groups: Vec<Group> = (all.iter().zip(&fits).enumerate())
            .map(|(color, (series, fit))| Group {
                name: format!("G{color}"),
                color,
                series,
                trend: Some(fit),
            })
            .collect();
        let subject = Subject { title: "Mn by Well", axis: "Mn", file: "a.xls", ignored: false, width };
        let drawing = super::super::draw(Kind::Trend, &subject, &groups, look)?;
        let svg = drawing.figure.svg(false);
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
        for shape in &drawing.figure.shapes {
            if let Shape::Text(text) = shape {
                assert!(text.at[1] > 0.0 && text.at[1] < drawing.figure.height, "{text:?}");
            }
        }
        Ok(drawing)
    }

    #[test]
    fn every_choice_draws_inside_the_figure() {
        let one = series(Clock::Events, 1.0, 1.0, &FALLING);
        let two = series(Clock::Events, 1.0, 1.0, &[1.0, 2.0, 5.0, 3.0]);
        for residuals in [false, true] {
            for panels in [false, true] {
                for band in [Band::None, Band::TheilSen, Band::Confidence, Band::Prediction] {
                    for log in [None, Some(true)] {
                        let trend = TrendLook { residuals, panels, band, ols: true, ..Default::default() };
                        let look = Look { log, trend, ..Default::default() };
                        let single = drawn(std::slice::from_ref(&one), &look, 540.0).unwrap();
                        assert!(single.rows.is_empty() && single.can_log && single.log == log.is_some());
                        let both = drawn(&[one.clone(), two.clone()], &look, 900.0).unwrap();
                        assert_eq!((both.rows.len(), both.rows[0].1.len()), (2, both.columns.len()));
                        // The falling line of the first goes below zero.
                        assert!(both.notes[0].starts_with("G0: A straight line goes below zero"));
                    }
                }
            }
        }
    }

    #[test]
    fn a_series_without_a_trend_keeps_its_values_and_says_why() {
        let look = Look::default();
        let short = drawn(&[series(Clock::Events, 1.0, 1.0, &[1.0, 2.0])], &look, 700.0).unwrap();
        assert!(short.notes[0].starts_with("G0: no trend: "), "{:?}", short.notes);
        assert_eq!(short.figure.tips.len(), 2);
        assert!(drawn(&[series(Clock::Events, 1.0, 1.0, &[])], &look, 700.0).is_err());
        let line = series(Clock::Numbers, 1.0, 1.0, &[1.0, 2.0, 3.0, 4.0, 5.0]);
        let residuals = TrendLook { residuals: true, ..Default::default() };
        let problem = drawn(&[line], &Look { trend: residuals, ..Default::default() }, 700.0).unwrap_err();
        assert!(problem.starts_with("every value is on the OLS line"), "{problem}");
        let many = vec![series(Clock::Events, 1.0, 1.0, &FALLING); 9];
        assert!(drawn(&many, &look, 700.0).unwrap_err().contains("one panel each on the right"));
    }

    #[test]
    fn the_ticks_of_the_dates_are_whole_days_months_or_years() {
        let ticks = |low: f64, high: f64| {
            let texts = time_ticks(Clock::Dates, time_scale(low, high, 66.0, 760.0));
            texts.into_iter().map(|(_, text)| text).collect::<Vec<_>>()
        };
        let day = |text: &str| date::parse(text).unwrap();
        assert_eq!(
            ticks(day("2001-05-10"), day("2008-03-01")),
            ["2002", "2003", "2004", "2005", "2006", "2007", "2008"]
        );
        assert_eq!(
            ticks(day("2023-11-20"), day("2024-04-10")),
            ["2023-12", "2024-01", "2024-02", "2024-03", "2024-04"]
        );
        let days = ticks(day("2024-01-30"), day("2024-02-20"));
        assert!(days.len() > 2 && days.iter().all(|d| d.len() == 10), "{days:?}");
        let century = ticks(day("1900-01-01"), day("2024-01-01"));
        assert!((4..=10).contains(&century.len()), "{century:?}");
    }
}
