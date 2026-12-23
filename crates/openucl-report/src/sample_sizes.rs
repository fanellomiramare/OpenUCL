//! How many samples are needed: the plans of ProUCL's "DQOs Based Sample Sizes", each with its
//! answer in words, its sheet and its graph (see [`crate::graph::plan`]).

use openucl_core::Alternative;
use openucl_core::sample_size::{self, Plan, Test, acceptance, mean_margin, mean_size, passes};

use crate::sheet::{Fact, Section, Sheet, Tone};
use crate::{Report, num, percent};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    Mean {
        confidence: f64,
        sd: f64,
        margin: f64,
    },
    Test(Plan),
    /// Acceptance sampling: `share` of non-conforming items must not pass.
    Lot {
        confidence: f64,
        share: f64,
        allowed: usize,
    },
}

const fn first(test: Test) -> Goal {
    let delta = if matches!(test, Test::Proportion) { 0.15 } else { 2.0 };
    Goal::Test(Plan {
        test,
        alternative: Alternative::Greater,
        alpha: 0.05,
        beta: 0.1,
        delta,
        sd: 3.0,
        p0: 0.3,
    })
}

/// In the order of ProUCL's menu, with the values that its dialogs start with.
pub const GOALS: [Goal; 8] = [
    Goal::Mean { confidence: 0.95, sd: 10.0, margin: 5.0 },
    first(Test::T),
    first(Test::Proportion),
    first(Test::Sign),
    first(Test::SignedRank),
    first(Test::TwoSampleT),
    first(Test::Wmw),
    Goal::Lot { confidence: 0.95, share: 0.05, allowed: 0 },
];

/// The columns of the summary.
pub const HEADER: &[&str] = &["question", "inputs", "samples_needed", "chance_to_notice", "with_exact_test"];

pub const SIDES: [Alternative; 3] = [Alternative::Greater, Alternative::Less, Alternative::TwoSided];

/// What one plan needs, ready to be shown.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The answer in words.
    pub words: String,
    pub report: Report,
}

/// A chance as a percentage: never 0% or 100% when it is not.
pub(crate) fn chance(p: f64) -> String {
    match 100.0 * p {
        v if v > 99.9 && p < 1.0 => ">99.9%".into(),
        v if v < 0.1 && p > 0.0 => "<0.1%".into(),
        v => format!("{}%", num((v * 10.0).round() / 10.0)),
    }
}

pub(crate) fn subject(test: Test) -> &'static str {
    match test {
        Test::T | Test::TwoSampleT => "mean",
        Test::Proportion => "share",
        Test::Sign | Test::SignedRank | Test::Wmw => "median",
    }
}

pub fn question(test: Test, side: Alternative) -> String {
    use Alternative::*;
    let what = subject(test);
    match (test, side) {
        (Test::Proportion, Greater) => "Is the share above P0?".into(),
        (Test::Proportion, Less) => "Is the share below P0?".into(),
        (Test::Proportion, TwoSided) => "Is the share different from P0?".into(),
        (_, Greater) if test.two_samples() => format!("Is the {what} of sample 1 higher?"),
        (_, Less) if test.two_samples() => format!("Is the {what} of sample 1 lower?"),
        (_, TwoSided) if test.two_samples() => format!("Are the two {what}s different?"),
        (_, Greater) => format!("Is the {what} above the action level?"),
        (_, Less) => format!("Is the {what} below the action level?"),
        (_, TwoSided) => format!("Is the {what} different from the action level?"),
    }
}

/// As ProUCL calls them.
pub fn form(side: Alternative) -> &'static str {
    match side {
        Alternative::Greater => "Form 1 · one-sided",
        Alternative::Less => "Form 2 · one-sided",
        Alternative::TwoSided => "Two-sided",
    }
}

impl Goal {
    pub fn group(&self) -> &'static str {
        match self {
            Goal::Mean { .. } => "Estimate",
            Goal::Test(plan) if plan.test.two_samples() => "Two samples",
            Goal::Test(_) => "One sample",
            Goal::Lot { .. } => "Lots",
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Goal::Mean { .. } => "Mean",
            Goal::Lot { .. } => "Acceptance sampling",
            Goal::Test(plan) => match plan.test {
                Test::T | Test::TwoSampleT => "t-test",
                Test::Proportion => "Proportion",
                Test::Sign => "Sign test",
                Test::SignedRank => "Wilcoxon signed-rank",
                Test::Wmw => "Wilcoxon-Mann-Whitney",
            },
        }
    }

    pub fn title(&self) -> String {
        match self {
            Goal::Mean { .. } => "How many samples to estimate the mean?".into(),
            Goal::Lot { .. } => "How many items to check in a lot?".into(),
            Goal::Test(plan) => {
                let question = question(plan.test, plan.alternative);
                let (start, rest) = question.split_at(1);
                format!("How many samples for this question: {}{rest}", start.to_lowercase())
            }
        }
    }

    /// The values that the answer comes from.
    pub fn inputs(&self) -> String {
        match *self {
            Goal::Mean { confidence, sd, margin } => {
                let (c, sd, margin) = (percent(confidence), num(sd), num(margin));
                format!("{c}% confidence, standard deviation {sd}, margin of error {margin}")
            }
            Goal::Lot { confidence, share, allowed } => format!(
                "{}% confidence, {}% must not pass, {allowed} non-conforming allowed",
                percent(confidence),
                percent(share)
            ),
            Goal::Test(Plan { test, alpha, beta, delta, sd, p0, .. }) => {
                let own = match test {
                    Test::Proportion => format!("P0 {}", num(p0)),
                    _ => format!("standard deviation {}", num(sd)),
                };
                let (a, b) = (percent(alpha), percent(beta));
                format!("false rejection {a}%, false acceptance {b}%, {own}, gray region {}", num(delta))
            }
        }
    }

    pub fn size(&self) -> openucl_core::Result<usize> {
        match *self {
            Goal::Mean { confidence, sd, margin } => mean_size(confidence, sd, margin),
            Goal::Test(plan) => plan.size(),
            Goal::Lot { confidence, share, allowed } => acceptance(confidence, share, allowed).map(|n| n.0),
        }
    }

    /// `mine`: the number of samples that the user has, or can take.
    pub fn answer(&self, mine: Option<usize>) -> Result<Answer, String> {
        let n = self.size().map_err(|e| e.to_string())?;
        let parts = match *self {
            Goal::Mean { confidence, sd, margin } => mean(self, n, mine, (confidence, sd, margin)),
            Goal::Test(plan) => test(self, n, mine, &plan),
            Goal::Lot { confidence, share, allowed } => lot(n, mine, (confidence, share, allowed)),
        };
        let Parts { words, facts, sections, cells: [chance, exact] } = parts;
        let question = match self {
            Goal::Test(plan) => question(plan.test, plan.alternative),
            _ => self.title(),
        };
        let mut header = vec![
            ("plan for", format!("{} · {}", self.group(), self.name())),
            ("question", question.clone()),
            ("inputs", self.inputs()),
        ];
        header.extend(mine.map(|n| ("your number", n.to_string())));
        header.push(("answer", words.clone()));
        let mut sheet = Sheet::new("minimum sample size", header);
        sheet.key = facts;
        sheet.sections = sections;
        let cells = vec![question, self.inputs(), n.to_string(), chance, exact];
        Ok(Answer { words, report: Report { sheet, cells, warnings: Vec::new() } })
    }
}

struct Parts {
    words: String,
    facts: Vec<Fact>,
    sections: Vec<Section>,
    /// The chance and the exact size, for the summary.
    cells: [String; 2],
}

fn section(name: impl Into<String>, columns: &[&'static str]) -> Section {
    Section { name: name.into(), columns: columns.to_vec(), ..Section::default() }
}

fn method(text: &str) -> Section {
    let mut section = section("method", &[]);
    section.note(text);
    section
}

/// "at least as good" in blue, less in amber.
fn enough(yes: bool) -> Tone {
    if yes { Tone::Suggested } else { Tone::Notice }
}

/// The size with other standard deviations: it is often only a guess.
fn deviations(goal: &Goal, sd: f64, column: &'static str) -> Section {
    let mut table =
        section(format!("if the standard deviation is not {}", num(sd)), &["Standard deviation", column]);
    let mut fewest = 0;
    for factor in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
        let sd = sd * factor;
        let other = match *goal {
            Goal::Mean { confidence, margin, .. } => Goal::Mean { confidence, sd, margin },
            Goal::Test(plan) => Goal::Test(Plan { sd, ..plan }),
            lot => lot,
        };
        if let (Goal::Test(plan), Ok(n)) = (other, other.size()) {
            fewest = fewest.max(if n < plan.fewest() { plan.fewest() } else { 0 });
        }
        let size = other.size().map_or_else(|_| too_many(), |n| n.to_string());
        table.row_if_suggested(factor == 1.0, [&num(sd), &size]);
    }
    if fewest > 0 {
        table.note(format!("Below {fewest} the test can never say yes."));
    }
    table
}

fn too_many() -> String {
    format!("more than {}", sample_size::MOST)
}

fn mean(goal: &Goal, n: usize, mine: Option<usize>, (confidence, sd, margin): (f64, f64, f64)) -> Parts {
    let level = percent(confidence);
    let mut facts = vec![Fact::new(
        "Samples needed",
        n.to_string(),
        format!("for a mean within ±{}, at {level}% confidence", num(margin)),
        Tone::Suggested,
    )];
    if let Some(mine) = mine {
        let reached = mean_margin(confidence, sd, mine as f64);
        let value = reached.map_or("too few".into(), |m| format!("±{}", rounded(m)));
        let detail = if mine >= n { "at least as close as asked" } else { "wider than asked" };
        facts.push(Fact::new(format!("With your {mine} samples"), value, detail, enough(mine >= n)));
    }
    if let Ok(more) = mean_size(confidence, sd, margin / 2.0) {
        let detail = format!("{more} samples for ±{}", num(margin / 2.0));
        let times = format!("×{}", num((more as f64 / n as f64 * 10.0).round() / 10.0));
        facts.push(Fact::new("Half the error", times, detail, Tone::Plain));
    }
    let words = format!(
        "With {n} samples, the mean of the data is within {} of the true mean in {level}% of cases.",
        num(margin)
    );
    let how = "Formula 8-4 of the ProUCL Technical Guide: n = z²s²/Δ² + z²/2, rounded up. The mean \
               must be close to normal: skewed data need more samples.";
    let sections = vec![deviations(goal, sd, "Samples needed"), method(how)];
    Parts { words, facts, sections, cells: Default::default() }
}

/// Three digits: more would promise too much.
pub(crate) fn rounded(v: f64) -> String {
    openucl_core::format::significant(v, 3)
}

fn lot(n: usize, mine: Option<usize>, (confidence, share, allowed): (f64, f64, usize)) -> Parts {
    let found = match allowed {
        0 => "none is non-conforming".to_string(),
        1 => "at most 1 is non-conforming".into(),
        _ => format!("at most {allowed} are non-conforming"),
    };
    let sizes = |allowed| acceptance(confidence, share, allowed);
    let mut facts = vec![Fact::new(
        "Items to check",
        n.to_string(),
        format!("if {found}, the lot passes"),
        Tone::Suggested,
    )];
    if let Some(mine) = mine {
        let reached = chance(1.0 - passes(mine, allowed, share));
        let label = format!("With your {mine} items");
        facts.push(Fact::new(label, reached, "confidence reached", enough(mine >= n)));
    }
    let approximate = sizes(allowed).map_or_else(|_| too_many(), |n| n.1.to_string());
    let detail = "Scheffé-Tukey, Technical Guide 8-17";
    facts.push(Fact::new("Chi-square approximation", approximate, detail, Tone::Plain));
    let mut table = section(
        "if more non-conforming items are allowed",
        &["Allowed", "Items to check", "Chi-square approximation"],
    );
    let mut rows = vec![0, 1, 2, 3, 5, allowed];
    rows.sort_unstable();
    rows.dedup();
    for d in rows {
        let [exact, approximate] =
            sizes(d).map_or_else(|_| [too_many(), too_many()], |(a, b)| [a, b].map(|n| n.to_string()));
        table.row_if_suggested(d == allowed, [&d.to_string(), &exact, &approximate]);
    }
    let words = format!(
        "Check {n} items. If {found}, less than {}% of the lot is, with {}% \
         confidence.",
        percent(share),
        percent(confidence)
    );
    let how = "Exact binomial distribution (ProUCL Technical Guide 8.4.2). The lot is taken as much larger \
               than the sample: if it is not, fewer items are enough.";
    Parts { words, facts, sections: vec![table, method(how)], cells: Default::default() }
}

fn test(goal: &Goal, n: usize, mine: Option<usize>, plan: &Plan) -> Parts {
    let Plan { test, alternative: side, alpha, beta, delta, sd, p0 } = *plan;
    let (two, share) = (test.two_samples(), test == Test::Proportion);
    let (each, about) = (if two { " per sample" } else { "" }, if test.approximate() { "≈ " } else { "" });
    let power = plan.with(n).least();
    let exact = plan.exact();
    let asked = format!("{} asked for", chance(1.0 - beta));
    let falls_short = power < 1.0 - beta && !test.approximate();
    let fewest = plan.fewest();
    let never = format!("never a yes: at least {fewest} needed{each}");
    let about = |n: usize| if n < fewest { "" } else { about };

    let (value, detail) = match two {
        true => (format!("{n} + {n}"), format!("{n} in each sample, {} in all", 2 * n)),
        false => (n.to_string(), "Technical Guide formula".into()),
    };
    let mut facts = vec![Fact::new("Samples needed", value, detail, Tone::Suggested)];
    let detail = match exact.filter(|_| falls_short) {
        Some(exact) => format!("{asked}: the exact test needs {exact}"),
        None if n < fewest => never.clone(),
        None => asked,
    };
    let tone = if falls_short || n < fewest { Tone::Notice } else { Tone::Plain };
    facts.push(Fact::new("Chance to notice it", format!("{}{}", about(n), chance(power)), detail, tone));
    if let Some(mine) = mine {
        let reached = plan.with(mine).least();
        let tone = enough(reached >= 1.0 - beta);
        let label = format!("With your {mine}{each}");
        let detail = if mine < fewest { never.as_str() } else { "chance to notice it" };
        facts.push(Fact::new(label, format!("{}{}", about(mine), chance(reached)), detail, tone));
    } else if let Some(exact) = exact {
        let detail = match exact.cmp(&n) {
            std::cmp::Ordering::Greater => format!("{} more{each}", exact - n),
            std::cmp::Ordering::Less => format!("{} fewer{each}", n - exact),
            std::cmp::Ordering::Equal => "the same".into(),
        };
        facts.push(Fact::new("With the exact test", exact.to_string(), detail, Tone::Plain));
    }

    let mut columns = vec!["Question", if two { "Samples needed, each" } else { "Samples needed" }];
    if !test.approximate() {
        columns.push("With the exact test");
    }
    if test == Test::Wmw {
        columns.push("MARSSIM (Noether), in all");
    }
    let mut kinds = section(if share { "all three questions" } else { "both kinds of question" }, &columns);
    let sides: &[Alternative] = if share { &SIDES } else { &[Alternative::Greater, Alternative::TwoSided] };
    for &kind in sides {
        let other = Plan { alternative: kind, ..*plan };
        let name = match kind {
            _ if share => question(test, kind),
            Alternative::TwoSided => "Two-sided".into(),
            _ => "One-sided (Form 1 or 2)".into(),
        };
        let missing = || if share { "not feasible".into() } else { too_many() };
        if other.size().is_ok_and(|n| n < other.fewest()) {
            kinds.note(format!("{name}: below {}{each} the test can never say yes.", other.fewest()));
        }
        let mut cells = vec![name, other.size().map_or_else(|_| missing(), |n| n.to_string())];
        if !test.approximate() {
            cells.push(other.exact().map_or("-".into(), |n| n.to_string()));
        }
        if test == Test::Wmw {
            cells.push(other.noether().map_or("-".into(), |n| n.to_string()));
        }
        let shown = kind == side || !share && kind == Alternative::Greater && side == Alternative::Less;
        kinds.rows.push(crate::sheet::Row { cells, highlighted: shown });
    }
    let mut sections = vec![kinds];
    if !share {
        let column = if two { "Samples needed, each" } else { "Samples needed" };
        sections.push(deviations(goal, sd, column));
    }
    sections.push(method(match test {
        Test::T => "Formulas 8-5 and 8-6 of the ProUCL Technical Guide. Exact: noncentral t distribution.",
        Test::TwoSampleT => {
            "Formulas 8-13 and 8-14 of the ProUCL Technical Guide. Exact: noncentral t distribution."
        }
        Test::Proportion => {
            "Formulas 8-7 and 8-8 of the ProUCL Technical Guide: a normal approximation. Exact: the \
             binomial test of OpenUCL, with the number from which the chance never falls below the one asked for."
        }
        Test::Sign => {
            "Formula 8-9 of the ProUCL Technical Guide. Exact: the binomial test. Both take the data \
             as normal to turn the gray region into a share of values above the level."
        }
        Test::SignedRank => {
            "Formulas 8-11 and 8-12 of the ProUCL Technical Guide: 16% more than the t-test, to be \
             safe with any symmetric distribution. The chance is approximate."
        }
        Test::Wmw => {
            "Formulas 8-15 and 8-16 of the ProUCL Technical Guide: 16% more than the t-test. The \
             chance is approximate. MARSSIM also asks to raise Noether's number by 20%: it is not raised here."
        }
    }));

    let what = subject(test);
    let (width, two_sided) = (num(delta), side == Alternative::TwoSided);
    let way = |up: &str, down: &str| match side {
        Alternative::Greater => up.to_string(),
        Alternative::Less => down.to_string(),
        Alternative::TwoSided => format!("{up} or {down}"),
    };
    let truth = match () {
        () if share && plan.ends().len() == 2 => {
            format!("is {} points away from {}%", percent(delta), percent(p0))
        }
        () if share => format!("is {}%", percent(plan.ends()[0])),
        () if two => format!("of sample 1 is {width} {}", way("higher", "lower")),
        () => format!("is {width} {} the action level", way("above", "below")),
    };
    let equal = match () {
        () if share => format!("it is {}%", percent(p0)),
        () if two => format!("the two {what}s are equal"),
        () => "it is at the action level".into(),
    };
    let words = format!(
        "If the true {what} {truth}, {n} samples{} make the test say yes {}{} times out of 100. If {equal}, it \
         says yes by mistake at most {} times out of 100.",
        if two { " from each side" } else { "" },
        if test.approximate() { "about " } else { "" },
        // Of the chance as written on its card: 88.96% is 89% there, so 89 times here.
        ((1000.0 * power).round() / 10.0).floor(),
        percent(alpha)
    );
    let words = match plan.ends()[..] {
        _ if n < fewest => format!(
            "With {n} samples{} the test can never say yes, whatever the data: it needs at least {fewest} \
             samples{} for a false rejection rate of {}%. The formula does not see this when the difference is \
             large.",
            if two { " from each side" } else { "" },
            if two { " from each side" } else { "" },
            percent(alpha)
        ),
        [end] if share && two_sided => {
            let far = if end > p0 { "below" } else { "above" };
            format!(
                "{words} On the other side there is nothing to plan for: a share that far {far} P0 cannot be."
            )
        }
        _ => words,
    };
    let exact = exact.map_or(String::new(), |n| n.to_string());
    Parts { words, facts, sections, cells: [chance(power), exact] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(goal: Goal, mine: Option<usize>) -> (String, String) {
        let answer = goal.answer(mine).unwrap();
        (answer.words, answer.report.sheet.render_text())
    }

    #[test]
    fn answers_in_words() {
        let (words, sheet) = texts(GOALS[1], None);
        assert_eq!(
            words,
            "If the true mean is 2 above the action level, 21 samples make the test say yes 90 times out of \
             100. If it is at the action level, it says yes by mistake at most 5 times out of 100."
        );
        assert!(sheet.contains(" > One-sided (Form 1 or 2) 21"), "{sheet}");
        assert!(sheet.contains(" > 3                  21"), "{sheet}");

        let (words, sheet) = texts(GOALS[2], None);
        assert!(words.starts_with("If the true share is 45%, 87 samples make the test say yes 88 times"));
        assert!(sheet.contains(" * Chance to notice it: 88.9% (90% asked for: the exact test needs 98)"));

        let Goal::Test(plan) = GOALS[2] else { panic!("proportion") };
        let (words, sheet) = texts(Goal::Test(Plan { alternative: Alternative::Less, ..plan }), None);
        assert!(words.contains("say yes 89 times") && sheet.contains("Chance to notice it: 89%"), "{sheet}");

        let far = Plan { alternative: Alternative::TwoSided, delta: 0.4, ..plan };
        let (words, sheet) = texts(Goal::Test(far), None);
        assert!(words.starts_with("If the true share is 70%") && words.ends_with("below P0 cannot be."));
        assert!(sheet.contains("Is the share below P0?          not feasible"), "{sheet}");

        let (words, sheet) = texts(GOALS[7], Some(40));
        assert!(words.starts_with("Check 59 items. If none is non-conforming, less than 5% of the lot"));
        assert!(sheet.contains(" * With your 40 items: 87.1% (confidence reached)"), "{sheet}");
        let (_, sheet) = texts(GOALS[0], Some(1000));
        assert!(sheet.contains(" > With your 1000 samples: ±0.62"), "{sheet}");
    }

    #[test]
    fn a_plan_whose_test_cannot_say_yes() {
        let Goal::Test(plan) = GOALS[4] else { panic!("signed rank") };
        let plan = Plan { sd: 2.0, delta: 5.0, ..plan };
        let (words, sheet) = texts(Goal::Test(plan), Some(3));
        assert!(words.starts_with("With 4 samples the test can never say yes"), "{words}");
        assert!(words.contains("at least 5 samples"), "{words}");
        assert!(
            sheet.contains("Samples needed: 4") && sheet.contains("Chance to notice it: 0% (never a yes"),
            "{sheet}"
        );
        assert!(sheet.contains("With your 3: 0% (never a yes") && !sheet.contains("\u{2248} 0%"), "{sheet}");
        let wmw = Plan { test: Test::Wmw, beta: 0.2, sd: 1.0, delta: 4.0, ..plan };
        assert!(
            texts(Goal::Test(wmw), None).0.starts_with("With 2 samples from each side the test can never")
        );
        assert!(!texts(GOALS[4], None).1.contains("never"));
    }

    /// Every plan and side answers, also far from the usual values, and says why when it cannot.
    #[test]
    fn every_plan_answers() {
        for goal in GOALS {
            for side in SIDES {
                for (alpha, beta) in [(0.005, 0.005), (0.05, 0.1), (0.25, 0.25)] {
                    for scale in [0.05, 1.0, 5.0] {
                        let goal = match goal {
                            Goal::Test(plan) => {
                                let delta = plan.delta * scale;
                                Goal::Test(Plan { alternative: side, alpha, beta, delta, ..plan })
                            }
                            goal => goal,
                        };
                        for mine in [None, Some(2), Some(1_000_000)] {
                            match goal.answer(mine) {
                                Ok(answer) => {
                                    let text = answer.report.sheet.render_text();
                                    assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
                                    assert_eq!(answer.report.cells.len(), HEADER.len());
                                    let figure = crate::graph::plan(&goal, mine, 700.0).unwrap();
                                    assert!(!figure.svg(false).contains("NaN"), "{goal:?}");
                                }
                                Err(why) => assert!(why.contains("Not feasible"), "{goal:?}: {why}"),
                            }
                        }
                    }
                }
            }
        }
    }
}
