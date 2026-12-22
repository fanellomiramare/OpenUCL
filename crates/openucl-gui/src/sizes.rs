//! The document of the sample sizes: every plan of ProUCL's "DQOs Based Sample Sizes" in one
//! place, computed again at each change. It needs no data.

use eframe::egui::*;
use openucl_core::sample_size::{MOST, Plan, Test};
use openucl_report::figure::Figure;
use openucl_report::graph;
use openucl_report::sample_sizes::{Answer, GOALS, Goal, HEADER, SIDES, form, question};

use crate::analysis::number;
use crate::document::{Item, Results};
use crate::graphs::{Action, Picture, background, export, group, paint};
use crate::results::{facts, sections};
use crate::{amber, red, title};

#[derive(Clone)]
pub struct Sizes {
    entries: Vec<Entry>,
    shown: usize,
    dark: bool,
    drawn: Option<Drawn>,
}

/// A plan with its own values, kept while the others are looked at.
#[derive(Clone)]
struct Entry {
    /// The choices, and the numbers of the last valid fields.
    goal: Goal,
    /// The two numbers of the plan and the user's own, as typed.
    texts: [String; 3],
    /// Shown at least once: it is in the saved file.
    opened: bool,
}

/// What is on the screen, and what it comes from.
#[derive(Clone)]
struct Drawn {
    from: (Goal, Option<usize>, f64),
    result: Result<(Answer, Figure), String>,
}

struct Field {
    label: &'static str,
    hint: &'static str,
}

const fn field(label: &'static str, hint: &'static str) -> Field {
    Field { label, hint }
}

const MINE: usize = 2;
const LEVELS: [f64; 8] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.15, 0.2, 0.25];
const CONFIDENCES: [f64; 6] = [0.8, 0.9, 0.95, 0.975, 0.99, 0.995];
const PILOT: &str = "From a pilot study or a similar site";

fn fields(goal: &Goal) -> [Field; 3] {
    let gray = field("Gray region (Δ)", "The smallest difference you must not miss");
    let [first, second] = match goal {
        Goal::Mean { .. } => {
            [field("Standard deviation", PILOT), field("Margin of error (±)", "How close the mean must be")]
        }
        Goal::Lot { .. } => [
            field("Share that must not pass (P)", "Of non-conforming items, such as 0.05"),
            field("Non-conforming allowed", "Among the items checked"),
        ],
        Goal::Test(plan) => match plan.test {
            Test::Proportion => {
                [field("Share to compare with (P0)", "Of values above the action level"), gray]
            }
            test if test.two_samples() => [field("Standard deviation, pooled", PILOT), gray],
            _ => [field("Standard deviation", PILOT), gray],
        },
    };
    let mine = match goal {
        Goal::Lot { .. } => "Items you can check",
        Goal::Test(plan) if plan.test.two_samples() => "Samples you have or can take, each",
        _ => "Samples you have or can take",
    };
    [first, second, field(mine, "Optional: shows what they give")]
}

/// The two numbers of a plan, in the order of its fields.
fn numbers(goal: &Goal) -> [f64; 2] {
    match *goal {
        Goal::Mean { sd, margin, .. } => [sd, margin],
        Goal::Lot { share, allowed, .. } => [share, allowed as f64],
        Goal::Test(Plan { test: Test::Proportion, p0, delta, .. }) => [p0, delta],
        Goal::Test(Plan { sd, delta, .. }) => [sd, delta],
    }
}

fn set(goal: &mut Goal, i: usize, v: f64) {
    match goal {
        Goal::Mean { sd, margin, .. } => *[sd, margin][i] = v,
        Goal::Lot { share, .. } if i == 0 => *share = v,
        Goal::Lot { allowed, .. } => *allowed = v as usize,
        Goal::Test(Plan { test: Test::Proportion, p0, delta, .. }) => *[p0, delta][i] = v,
        Goal::Test(Plan { sd, delta, .. }) => *[sd, delta][i] = v,
    }
}

/// The number typed in a field, or what to write instead.
fn typed(goal: &Goal, i: usize, text: &str) -> Result<f64, &'static str> {
    let share = matches!(goal, Goal::Test(Plan { test: Test::Proportion, .. }) | Goal::Lot { .. });
    let v = number(text);
    let whole = |least: f64, most: f64| v.filter(|v| v.fract() == 0.0 && (least..=most).contains(v));
    match (i, goal) {
        (MINE, _) => whole(2.0, MOST).ok_or("Write a whole number from 2 to 1000000."),
        (1, Goal::Lot { .. }) => whole(0.0, 1000.0).ok_or("Write a whole number from 0 to 1000."),
        (0, _) if share => v.filter(|v| *v > 0.0 && *v < 1.0).ok_or("Write a number between 0 and 1."),
        _ => v.filter(|v| *v > 0.0).ok_or("Write a number above 0."),
    }
}

impl Entry {
    fn new(goal: Goal) -> Self {
        let [a, b] = numbers(&goal).map(|v| v.to_string());
        Self { goal, texts: [a, b, String::new()], opened: false }
    }

    /// The plan as typed, with the user's number; or what is wrong in each field.
    fn read(&self) -> Result<(Goal, Option<usize>), [Option<String>; 3]> {
        let mut goal = self.goal;
        let mut mine = None;
        let mut problems = [const { None }; 3];
        for (i, text) in self.texts.iter().enumerate() {
            if i == MINE && text.trim().is_empty() {
                continue;
            }
            match typed(&goal, i, text) {
                Ok(v) if i == MINE => mine = Some(v as usize),
                Ok(v) => set(&mut goal, i, v),
                Err(why) => problems[i] = Some(why.to_string()),
            }
        }
        // Good numbers that do not go together, such as a gray region that ends below 0%.
        if problems.iter().all(Option::is_none)
            && let Err(why) = goal.size()
        {
            problems[1] = Some(why.to_string());
        }
        if problems.iter().all(Option::is_none) { Ok((goal, mine)) } else { Err(problems) }
    }
}

fn name(goal: &Goal) -> String {
    format!("{} · {}", goal.group(), goal.name())
}

impl Sizes {
    pub fn new() -> Self {
        Self { entries: GOALS.map(Entry::new).into(), shown: 0, dark: false, drawn: None }
    }

    /// Shows the plan at that place of [`GOALS`].
    pub fn open(&mut self, i: usize) {
        self.shown = i;
        self.entries[i].opened = true;
    }

    /// The plans opened so far, as the results of a module: what is saved.
    pub fn results(&self) -> Results {
        let item = |entry: &Entry| {
            let outcome = entry.read().map_err(|problems| problems.into_iter().flatten().collect::<Vec<_>>());
            let outcome = outcome.map_err(|p| p.join(" ")).and_then(|(goal, mine)| goal.answer(mine));
            Item {
                name: name(&entry.goal),
                identification: Vec::new(),
                outcome: outcome.map(|answer| answer.report),
            }
        };
        Results {
            module: "Minimum sample sizes".into(),
            info: vec![("version", format!("OpenUCL {}", openucl_report::VERSION))],
            header: HEADER,
            items: self.entries.iter().filter(|e| e.opened).map(item).collect(),
            shown: None,
            view: Default::default(),
            plots: None,
        }
    }

    pub fn picture(&self) -> Picture {
        let figure = match &self.drawn {
            Some(Drawn { result: Ok((_, figure)), .. }) => Ok(figure.clone()),
            Some(Drawn { result: Err(why), .. }) => Err(why.clone()),
            None => Err("the graph is not drawn: a value is missing".into()),
        };
        let stem = format!("Sample sizes - {}", name(&self.entries[self.shown].goal).replace(" · ", " - "));
        Picture { figure, dark: self.dark, stem }
    }

    fn update(&mut self, width: f64) {
        let Ok((goal, mine)) = self.entries[self.shown].read() else {
            self.drawn = None;
            return;
        };
        let from = (goal, mine, width);
        if self.drawn.as_ref().is_none_or(|d| d.from != from) {
            let both = || Ok((goal.answer(mine)?, graph::plan(&goal, mine, width)?));
            self.drawn = Some(Drawn { from, result: both() });
        }
    }
}

pub fn show(
    ui: &mut Ui,
    document: &str,
    saved: Option<&str>,
    sizes: &mut Sizes,
    modified: &mut bool,
) -> Option<Action> {
    title(ui, document);
    ui.weak("No data file needed   ·   every change is computed at once");
    ui.weak(saved.unwrap_or("Not saved yet: File → Save As writes the plans you opened, as .xlsx or .txt"));
    ui.add_space(4.0);
    Panel::left("sizes index").resizable(true).default_size(170.0).show(ui, |ui| {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut last = "";
            for (i, goal) in GOALS.iter().enumerate() {
                if goal.group() != last {
                    last = goal.group();
                    ui.add_space(4.0);
                    ui.weak(last);
                }
                if ui.add(Button::selectable(sizes.shown == i, goal.name())).clicked() {
                    sizes.open(i);
                }
            }
        });
    });
    let mut action = None;
    Panel::right("sizes options").resizable(false).exact_size(232.0).show(ui, |ui| {
        let frame = Frame::new().inner_margin(Margin { top: 6, ..Margin::ZERO });
        let bottom = Panel::bottom("sizes export").show_separator_line(false).frame(frame);
        bottom.show(ui, |ui| action = export(ui));
        ui.spacing_mut().scroll = style::ScrollStyle::solid();
        ScrollArea::vertical().id_salt(sizes.shown).auto_shrink([false, false]).show(ui, |ui| {
            *modified |= options(ui, &mut sizes.entries[sizes.shown]);
            background(ui, &mut sizes.dark);
        });
    });
    CentralPanel::default().show(ui, |ui| {
        let id = ("sizes", sizes.shown);
        ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            sizes.update(f64::from(ui.available_width()).min(1000.0));
            let entry = &sizes.entries[sizes.shown];
            ui.add(Label::new(RichText::new(entry.goal.title()).strong().size(16.0)).wrap());
            let problems = entry.read().err();
            match sizes.drawn.as_ref().map(|drawn| &drawn.result) {
                Some(Ok((answer, figure))) => {
                    ui.add(Label::new(&answer.words).wrap());
                    ui.add_space(4.0);
                    facts(ui, &answer.report.sheet.key);
                    ui.add_space(6.0);
                    paint(ui, figure, sizes.dark);
                    ui.add_space(6.0);
                    sections(ui, &answer.report.sheet.sections, id, |_| true);
                }
                other => {
                    let why = other.and_then(|result| result.as_ref().err().cloned());
                    let why = why.or(problems.and_then(|p| p.into_iter().flatten().next()));
                    let text = format!("Not computed: {}", why.unwrap_or_default());
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(text).color(amber(ui))).wrap());
                }
            }
        });
    });
    action
}

/// One column: every title with its own choices under it. Returns whether something changed.
fn options(ui: &mut Ui, entry: &mut Entry) -> bool {
    let before = (entry.goal, entry.texts.clone());
    if let Goal::Test(plan) = &mut entry.goal {
        group(ui, "Question", |ui| {
            for side in SIDES {
                if ui.radio(plan.alternative == side, question(plan.test, side)).clicked() {
                    plan.alternative = side;
                }
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.label(RichText::new(form(side)).small().weak());
                });
            }
        });
    }
    let problems = entry.read().err().unwrap_or_default();
    let specs = fields(&entry.goal);
    let texts = &mut entry.texts;
    let mut write = |ui: &mut Ui, i: usize| {
        ui.label(specs[i].label);
        // The fields are what this document is made of: they show also when not in use.
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.visuals_mut().widgets.inactive.bg_stroke = border;
        let mut edit = TextEdit::singleline(&mut texts[i]).desired_width(110.0);
        if problems[i].is_some() {
            edit = edit.text_color(red(ui));
        }
        ui.add(edit);
        let below = match &problems[i] {
            Some(why) => RichText::new(why).small().color(red(ui)),
            None => RichText::new(specs[i].hint).small().weak(),
        };
        ui.add(Label::new(below).wrap());
    };
    group(ui, "What you expect", |ui| {
        write(ui, 0);
        write(ui, 1);
    });
    match &mut entry.goal {
        Goal::Test(plan) => group(ui, "Accepted risks", |ui| {
            let (alpha, beta) = (&mut plan.alpha, &mut plan.beta);
            choose(ui, "False rejection (α)", "The test says yes, the truth is no", alpha, &LEVELS);
            choose(ui, "False acceptance (β)", "The truth is yes, the test misses it", beta, &LEVELS);
        }),
        Goal::Mean { confidence, .. } | Goal::Lot { confidence, .. } => group(ui, "Confidence", |ui| {
            choose(ui, "Confidence level", "ProUCL starts with 95%", confidence, &CONFIDENCES);
        }),
    }
    group(ui, "Your number", |ui| write(ui, MINE));
    before != (entry.goal, entry.texts.clone())
}

fn choose(ui: &mut Ui, label: &str, hint: &str, value: &mut f64, among: &[f64]) {
    let text = |v: f64| format!("{}%", openucl_core::format::significant(100.0 * v, 4));
    ui.label(label);
    ComboBox::from_id_salt(label).width(110.0).selected_text(text(*value)).show_ui(ui, |ui| {
        for &v in among {
            ui.selectable_value(value, v, text(v));
        }
    });
    ui.add(Label::new(RichText::new(hint).small().weak()).wrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_checked_where_they_are() {
        let mut entry = Entry::new(GOALS[2]);
        assert_eq!(entry.texts, ["0.3", "0.15", ""]);
        entry.texts = ["0,3", "0.8", "50"].map(String::from);
        let [first, second, mine] = entry.read().unwrap_err();
        assert_eq!((first, mine), (None, None));
        assert_eq!(second.unwrap(), "Not feasible: P0 + gray region is above 1.");
        entry.texts = ["30", "", "1.5"].map(String::from);
        assert!(entry.read().unwrap_err().iter().all(Option::is_some));
        entry.texts = ["0.3", "0.15", "50"].map(String::from);
        assert_eq!(entry.read().unwrap(), (GOALS[2], Some(50)));

        let mut lot = Entry::new(GOALS[7]);
        assert_eq!(lot.texts, ["0.05", "0", ""]);
        lot.texts[1] = "1.5".into();
        assert!(lot.read().unwrap_err()[1].is_some());
    }
}
