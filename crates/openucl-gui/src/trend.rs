//! The trend in the window: one document for Mann-Kendall, Theil-Sen, OLS regression and the
//! time series plot. The values in time with their lines, then the tests.

use eframe::egui::*;
use openucl_report::graph::{Band, TrendLook};

use crate::document::Results;
use crate::graphs::{Action, Graphs, background, export, graph, group, index};
use crate::results::{Extra, facts, head, sections, summary};
use crate::{amber, blue, red};

/// The menu entry, which only decides what the document shows first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First {
    MannKendall,
    TheilSen,
    Ols,
    TimeSeries,
}

impl First {
    pub fn label(self) -> &'static str {
        match self {
            First::MannKendall => "Mann-Kendall",
            First::TheilSen => "Theil-Sen",
            First::Ols => "OLS regression",
            First::TimeSeries => "time series plot",
        }
    }

    /// The first view, in words.
    pub fn view(self) -> &'static str {
        match self {
            First::MannKendall => "the values with the Theil-Sen line",
            First::TheilSen => "the values with the Theil-Sen and the OLS line",
            First::Ols => "the OLS line with its confidence and prediction bands",
            First::TimeSeries => "the values joined in time, without lines",
        }
    }

    pub fn look(self, time: Option<String>, alpha: f64) -> TrendLook {
        let look = TrendLook { time: time.unwrap_or_default(), alpha, ..TrendLook::default() };
        match self {
            First::MannKendall => look,
            First::TheilSen => TrendLook { ols: true, ..look },
            First::Ols => {
                TrendLook { theil_sen: false, ols: true, join: false, band: Band::Prediction, ..look }
            }
            First::TimeSeries => TrendLook { theil_sen: false, ..look },
        }
    }

    /// The tables open at the start.
    fn opens(self, section: &str) -> bool {
        match self {
            First::MannKendall => section.starts_with("Mann-Kendall"),
            First::TheilSen => section.starts_with("Theil-Sen"),
            First::Ols => section.starts_with("OLS"),
            First::TimeSeries => false,
        }
    }
}

#[derive(Clone)]
pub struct Trends {
    pub graphs: Graphs,
    pub first: First,
}

/// The columns of the summary and their titles, after the names of the series and the small graph.
const COLUMNS: [(&str, &str); 8] = [
    ("n", "n"),
    ("trend", "Mann-Kendall"),
    ("mk_p_one_sided", "p"),
    ("theil_sen_slope", "Theil-Sen slope"),
    ("theil_sen_lcl", "LCL"),
    ("theil_sen_ucl", "UCL"),
    ("ols_slope", "OLS slope"),
    ("ols_r2", "R²"),
];

pub fn show(
    ui: &mut Ui,
    name: &str,
    saved: Option<&str>,
    results: &mut Results,
    trends: &mut Trends,
) -> Option<Action> {
    head(ui, name, saved, results);
    let Results { items, header, shown, view, .. } = results;
    index(ui, &mut trends.graphs, items, shown);
    let mut action = None;
    if shown.is_some() {
        Panel::right("trend options").resizable(false).exact_size(232.0).show(ui, |ui| {
            let frame = Frame::new().inner_margin(Margin { top: 6, ..Margin::ZERO });
            let bottom = Panel::bottom("trend export").show_separator_line(false).frame(frame);
            bottom.show(ui, |ui| action = export(ui));
            // One column: a title and its choices are always together, one under the other.
            ui.spacing_mut().scroll = style::ScrollStyle::solid();
            let area = ScrollArea::vertical().auto_shrink([false, false]);
            area.show(ui, |ui| options(ui, &mut trends.graphs));
        });
    }
    CentralPanel::default().show(ui, |ui| {
        if shown.is_none() {
            let place = |name: &str| header.iter().position(|h| *h == name);
            let columns =
                COLUMNS.iter().filter_map(|(name, title)| Some((place(name)?, Some(*title)))).collect();
            let series: Vec<_> = trends.graphs.variables.iter().flat_map(|(_, groups)| groups).collect();
            let draw = |ui: &mut Ui, item: usize| {
                if let Some(s) = series.get(item) {
                    sparkline(ui, s);
                }
            };
            let extra = Extra { columns, graph: Some(("values in time", &draw)) };
            *shown = summary(ui, name, items, header, view, Some(extra));
            if let Some(item) = *shown {
                trends.graphs.open(item);
            }
            return;
        }
        let id = ("trend", name, trends.graphs.shown);
        ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            let entry = &trends.graphs.entries[trends.graphs.shown];
            ui.label(RichText::new(&entry.title).strong().size(16.0));
            let of = trends.graphs.items(entry);
            // A series without a trend still has its values: the graph says why.
            let own = if of.len() == 1 { items.get(of.start) } else { None };
            let report = own.and_then(|item| item.outcome.as_ref().ok());
            if let Some(report) = report {
                facts(ui, &report.sheet.key);
                ui.add_space(4.0);
            }
            graph(ui, &mut trends.graphs);
            let Some(report) = report else {
                if own.is_none() {
                    ui.weak("Choose a group on the left for its tests.");
                }
                return;
            };
            if let Some(warning) = &report.sheet.warning {
                ui.add(Label::new(RichText::new(warning).color(amber(ui))).wrap());
                ui.add_space(4.0);
            }
            for warning in &report.warnings {
                ui.add(Label::new(RichText::new(warning).color(red(ui))).wrap());
            }
            sections(ui, &report.sheet.sections, id, |section| trends.first.opens(section));
        });
    });
    action
}

/// The values in time, as small as a word.
fn sparkline(ui: &mut Ui, series: &openucl_data::Series) {
    let (rect, _) = ui.allocate_exact_size(vec2(112.0, 18.0), Sense::hover());
    let mut points: Vec<(f64, f64)> =
        series.times.iter().copied().zip(series.observations.iter().map(|o| o.value)).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let reach = |values: &mut dyn Iterator<Item = f64>| {
        values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    let times = reach(&mut points.iter().map(|p| p.0));
    let values = reach(&mut points.iter().map(|p| p.1));
    let share = |v: f64, (a, b): (f64, f64)| if b > a { ((v - a) / (b - a)) as f32 } else { 0.5 };
    let area = rect.shrink2(vec2(4.0, 3.0));
    let at = |p: &(f64, f64)| {
        pos2(
            area.left() + share(p.0, times) * area.width(),
            area.bottom() - share(p.1, values) * area.height(),
        )
    };
    let ink = blue(ui);
    if let Some(last) = points.last() {
        ui.painter().circle_filled(at(last), 2.6, ink);
    }
    ui.painter().line(points.iter().map(at).collect(), Stroke::new(1.4, ink));
}

fn options(ui: &mut Ui, graphs: &mut Graphs) {
    let many = graphs.items(&graphs.entries[graphs.shown]).len() > 1;
    let (log, can_log) = graphs.scale();
    let look = &mut graphs.look;
    let trend = &mut look.trend;
    let residuals = trend.residuals && !many;
    group(ui, "Graph", |ui| {
        if ui.radio(!residuals, "Values and trend").clicked() {
            trend.residuals = false;
        }
        let button = RadioButton::new(residuals, "Residuals of the OLS line");
        if ui.add_enabled(!many, button).clicked() {
            trend.residuals = true;
        }
        if many {
            ui.label(RichText::new("Residuals: choose one group.").small().weak());
        }
    });
    if !residuals {
        group(ui, "Lines", |ui| {
            if ui.checkbox(&mut trend.theil_sen, "Theil-Sen").changed() && trend.band == Band::TheilSen {
                trend.band = Band::None;
            }
            let ols = ui.checkbox(&mut trend.ols, "Least squares (OLS)").changed();
            if ols && matches!(trend.band, Band::Confidence | Band::Prediction) {
                trend.band = Band::None;
            }
            ui.checkbox(&mut trend.join, "Join the values");
        });
        let level = openucl_core::format::significant(100.0 * (1.0 - trend.alpha), 4);
        group(ui, &format!("{level}% band"), |ui| {
            for (band, text, possible) in [
                (Band::None, "None", true),
                (Band::TheilSen, "Theil-Sen: limits of the slope", trend.theil_sen),
                (Band::Confidence, "OLS: confidence", trend.ols),
                (Band::Prediction, "OLS: confidence, prediction", trend.ols),
            ] {
                let button = RadioButton::new(trend.band == band, text);
                let button = ui.add_enabled(possible, button);
                if button.on_disabled_hover_text("Turn its line on first.").clicked() {
                    trend.band = band;
                }
            }
        });
        if many {
            group(ui, "Groups", |ui| {
                ui.radio_value(&mut trend.panels, false, "On one graph");
                ui.radio_value(&mut trend.panels, true, "One panel each");
                ui.add_enabled(trend.panels, Checkbox::new(&mut trend.same_scale, "Same vertical scale"));
            });
        }
        group(ui, "Scale", |ui| {
            if ui.radio(!log, "Linear").clicked() {
                look.log = Some(false);
            }
            if ui.add_enabled(can_log, RadioButton::new(log, "Logarithmic")).clicked() {
                look.log = Some(true);
            }
            if !can_log {
                let why = "Some values are 0 or below: a logarithmic scale is not possible.";
                ui.add(Label::new(RichText::new(why).small().weak()).wrap());
            }
        });
    }
    background(ui, &mut graphs.dark);
}
