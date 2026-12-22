//! Step 3 of the hypothesis tests: the hypothesis as a question, with ProUCL's name under it.

use eframe::egui::*;
use openucl_core::Alternative;
use openucl_report::Pick;
use openucl_report::hypothesis::TestOptions;

use crate::analysis::{Field, field, number, problem};

/// The fields of step 3, in the order of their texts; two samples have the first three.
pub const FORM: usize = 0;
pub const CONFIDENCE: usize = 1;
pub const DIFFERENCE: usize = 2;
pub const ACTION_LEVEL: usize = 3;
pub const P0: usize = 4;

/// The tests whose Form 2 takes the substantial difference S, as in ProUCL.
pub fn has_difference(test: Pick, two: bool) -> bool {
    test == Pick::T || (!two && matches!(test, Pick::Sign | Pick::SignedRank))
}

/// The value of the field [`FORM`].
pub fn form_of(options: TestOptions) -> &'static str {
    match options.alternative {
        Alternative::Greater => "greater",
        Alternative::Less if options.difference > 0.0 => "excess",
        Alternative::Less => "less",
        Alternative::TwoSided => "two",
    }
}

pub fn alternative(form: &str) -> Alternative {
    match form {
        "greater" => Alternative::Greater,
        "two" => Alternative::TwoSided,
        _ => Alternative::Less,
    }
}

/// The options offered again to another `test`, which may not have their form.
pub fn suited(options: TestOptions, test: Pick, two: bool) -> TestOptions {
    if options.difference > 0.0 && !has_difference(test, two) {
        return TestOptions { alternative: Alternative::Greater, difference: 0.0, ..options };
    }
    options
}

/// "mean" or "median", what a one-sample test is about.
fn subject(test: Pick) -> &'static str {
    if test == Pick::T { "mean" } else { "median" }
}

/// The null hypothesis with ProUCL's name: "Form 1 · H0: mean ≤ action level".
pub fn null_hypothesis(test: Pick, two: bool, form: &str) -> String {
    let (what, reference) = match () {
        () if test == Pick::Proportion => ("P", "P0"),
        () if two => ("sample 1", "sample 2"),
        () => (subject(test), "action level"),
    };
    match form {
        "greater" => format!("Form 1 · H0: {what} ≤ {reference}"),
        "less" => format!("Form 2 · H0: {what} ≥ {reference}"),
        "excess" => format!("Form 2 with S · H0: {what} ≥ {reference} + S"),
        _ => format!("Two-sided · H0: {what} = {reference}"),
    }
}

/// A typed number as typed, or `otherwise`.
fn typed(text: &str, otherwise: &str) -> String {
    number(text).map_or(otherwise.into(), |_| text.trim().into())
}

/// 0.1 as "10%", or P0.
fn share(text: &str) -> String {
    let p0 = number(text).filter(|p| *p > 0.0 && *p < 1.0);
    p0.map_or("P0".into(), |p| format!("{}%", openucl_core::format::significant(100.0 * p, 4)))
}

fn question(test: Pick, two: bool, form: &str, texts: &[String]) -> String {
    if two {
        let (start, that) = match test {
            Pick::T => ("Is the mean of sample 1", "that"),
            _ => ("Are the values of sample 1", "those"),
        };
        return match form {
            "greater" => format!("{start} higher than {that} of sample 2?"),
            "less" => format!("{start} lower than {that} of sample 2?"),
            "excess" => "Does the mean of sample 1 exceed that of sample 2 by less than S?".into(),
            _ => format!("{start} different from {that} of sample 2?"),
        };
    }
    let level = typed(&texts[ACTION_LEVEL], "the action level");
    if test == Pick::Proportion {
        let p0 = share(&texts[P0]);
        return match form {
            "greater" => format!("Is the share of values above {level} larger than {p0}?"),
            "less" => format!("Is the share of values above {level} smaller than {p0}?"),
            _ => format!("Is the share of values above {level} different from {p0}?"),
        };
    }
    let what = subject(test);
    match form {
        "greater" => format!("Is the {what} above {level}?"),
        "less" => format!("Is the {what} below {level}?"),
        "excess" => format!("Does the {what} exceed {level} by less than S?"),
        _ => format!("Is the {what} different from {level}?"),
    }
}

/// The action level and S, added when both are numbers.
fn moved(texts: &[String]) -> Option<String> {
    let sum = number(&texts[ACTION_LEVEL])? + number(&texts[DIFFERENCE])?;
    Some(openucl_core::format::significant(sum, 6))
}

/// What the chosen test can tell, in words.
pub fn explain(test: Pick, two: bool, texts: &[String]) -> String {
    if test == Pick::Proportion {
        return format!(
            "The exact binomial test compares the share of values above {} with {}.",
            typed(&texts[ACTION_LEVEL], "the action level"),
            share(&texts[P0])
        );
    }
    match texts[FORM].as_str() {
        "excess" if two => {
            let s = typed(&texts[DIFFERENCE], "S");
            format!(
                "Rejecting H0 shows that the excess of sample 1, if any, is smaller than {s}. It does not \
                 show that sample 1 is below sample 2."
            )
        }
        "excess" => format!(
            "Rejecting H0 shows that the {} is below {}. It does not show that it is below {}.",
            subject(test),
            moved(texts).unwrap_or("the action level plus S".into()),
            typed(&texts[ACTION_LEVEL], "the action level")
        ),
        "two" => "The test looks for a difference on either side, so it needs a clearer one than Form 1 or \
                  Form 2."
            .into(),
        _ => "If H0 is kept, nothing is shown: it does not mean that H0 is true.".into(),
    }
}

pub fn show(
    ui: &mut Ui,
    test: Pick,
    two: bool,
    specs: &[Field],
    texts: &mut [String],
    problems: &mut [Option<&'static str>],
) {
    let shown: &[usize] = match () {
        () if two => &[CONFIDENCE],
        () if test == Pick::Proportion => &[ACTION_LEVEL, P0, CONFIDENCE],
        () => &[ACTION_LEVEL, CONFIDENCE],
    };
    ui.columns(shown.len(), |columns| {
        for (column, &i) in columns.iter_mut().zip(shown) {
            column.with_layout(Layout::top_down(Align::Min), |ui| {
                field(ui, &specs[i], &mut texts[i], &mut problems[i]);
            });
        }
    });
    ui.add_space(4.0);
    ui.label("What do you want to show?");
    let forms = ["greater", "less", "excess", "two"];
    ui.spacing_mut().item_spacing.y = 2.0;
    for form in forms.into_iter().filter(|f| *f != "excess" || has_difference(test, two)) {
        let on = texts[FORM] == form;
        let fill = if on { crate::pale_blue(ui) } else { Color32::TRANSPARENT };
        Frame::new().fill(fill).corner_radius(6.0).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            if ui.radio(on, RichText::new(question(test, two, form, texts)).strong()).clicked() {
                texts[FORM] = form.into();
                problems[DIFFERENCE] = None;
            }
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(RichText::new(null_hypothesis(test, two, form)).small().weak());
            });
            if on && form == "excess" {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.label(specs[DIFFERENCE].label);
                    let text = &mut texts[DIFFERENCE];
                    if ui.add(TextEdit::singleline(text).desired_width(110.0)).changed() {
                        problems[DIFFERENCE] = None;
                    }
                    ui.small(specs[DIFFERENCE].hint);
                });
                problem(ui, problems[DIFFERENCE]);
            }
        });
    }
    ui.add_space(4.0);
    sketch(ui, test, two, texts);
}

/// Where the test can reach a conclusion, on a line with the reference.
fn sketch(ui: &mut Ui, test: Pick, two: bool, texts: &[String]) {
    let size = vec2(ui.available_width().min(560.0), 52.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let (form, ink, line) = (texts[FORM].as_str(), ui.visuals().text_color(), rect.top() + 26.0);
    let at = |share: f32| rect.left() + share * rect.width();
    let (reference, plus) = (at(0.36), at(0.58));
    let (red, green, amber) = (crate::pale_red(ui), crate::pale_green(ui), crate::pale_amber(ui));
    let p = ui.painter();
    let write = |x: f32, y: f32, text: String| {
        p.text(pos2(x, y), Align2::CENTER_CENTER, text, FontId::proportional(12.0), ink);
    };
    let zone = |from: f32, to: f32, fill: Color32| {
        p.rect_filled(Rect::from_x_y_ranges(from..=to, line - 21.0..=line), 3.0, fill);
    };
    let words = "what the test can show".to_string();
    match form {
        "greater" => {
            zone(reference, rect.right(), red);
            write((reference + rect.right()) / 2.0, line - 10.0, words);
        }
        "two" => {
            zone(rect.left(), reference - 5.0, amber);
            zone(reference + 5.0, rect.right(), amber);
            write((reference + rect.right()) / 2.0, line - 10.0, words + ", on either side");
        }
        _ => {
            let end = if form == "excess" { plus } else { reference };
            zone(rect.left(), end, green);
            write((rect.left() + reference) / 2.0, line - 10.0, words);
        }
    }
    p.hline(rect.x_range(), line, Stroke::new(1.0, ink));
    let mark = |x: f32| p.vline(x, line - 23.0..=line + 5.0, Stroke::new(2.0, ink));
    mark(reference);
    let label = match () {
        () if two => "sample 2".to_string(),
        () if test == Pick::Proportion => match share(&texts[P0]) {
            p0 if p0 == "P0" => p0,
            p0 => format!("P0 = {p0}"),
        },
        () => typed(&texts[ACTION_LEVEL], "action level"),
    };
    write(reference, line + 14.0, label);
    if form == "excess" {
        mark(plus);
        let s = typed(&texts[DIFFERENCE], "S");
        let label = match two {
            true => format!("sample 2 + {s}"),
            false => moved(texts).unwrap_or("+ S".into()),
        };
        write(plus, line + 14.0, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_follows_the_fields() {
        let mut texts = ["excess", "0.95", "1000", "8000", "0.1"].map(String::from);
        assert_eq!(question(Pick::T, false, "excess", &texts), "Does the mean exceed 8000 by less than S?");
        assert!(
            explain(Pick::T, false, &texts).contains("is below 9000. It does not show that it is below 8000")
        );
        assert_eq!(
            question(Pick::Proportion, false, "greater", &texts),
            "Is the share of values above 8000 larger than 10%?"
        );
        texts[ACTION_LEVEL].clear();
        assert_eq!(question(Pick::Sign, false, "less", &texts), "Is the median below the action level?");
        let options = TestOptions { alpha: 0.05, alternative: Alternative::Less, difference: 5.0, p0: None };
        assert_eq!(form_of(options), "excess");
        assert_eq!(form_of(suited(options, Pick::SignedRank, false)), "excess");
        assert_eq!(form_of(suited(options, Pick::Wmw, true)), "greater", "WMW has no S");
    }
}
