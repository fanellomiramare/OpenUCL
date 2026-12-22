//! The graph of a sample size: what more, or fewer, samples would give.

use openucl_core::Alternative;
use openucl_core::sample_size::{Plan, Test, mean_margin, passes};

use super::trend::dashes;
use super::{LEFT, NARROWEST, Scale, Subject, caption, frame, marker, value_name};
use crate::figure::{Align, Figure, Ink, Point, Shape};
use crate::percent;
use crate::sample_sizes::{Goal, chance, question, rounded, subject};

struct Curve {
    name: String,
    points: Vec<[f64; 2]>,
}

/// A dashed horizontal line with its name, over or under it, at one of the two ends.
struct Level {
    y: f64,
    name: String,
    align: Align,
    under: bool,
}

struct Plot<'a> {
    title: &'a str,
    how: String,
    names: [String; 2],
    reach: [(f64, f64); 2],
    ticks: [&'a dyn Fn(f64) -> String; 2],
    /// The first is the size needed, the second the user's.
    curves: Vec<Curve>,
    levels: Vec<Level>,
    /// A shaded part of the horizontal axis, and what it is.
    zone: Option<(f64, f64, &'a str)>,
    /// Curve, x and y.
    dots: Vec<(usize, f64, f64)>,
    tip: &'a dyn Fn(f64) -> Option<String>,
}

const STEPS: usize = 160;

fn along((low, high): (f64, f64), at: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    let x = |i: usize| low + (high - low) * i as f64 / STEPS as f64;
    (0..=STEPS).map(|i| [x(i), at(x(i))]).collect()
}

/// Fails as [`Goal::answer`] does.
pub fn plan(goal: &Goal, mine: Option<usize>, width: f64) -> Result<Figure, String> {
    let n = goal.size().map_err(|e| e.to_string())?;
    let width = width.max(NARROWEST);
    Ok(match *goal {
        Goal::Mean { confidence, sd, margin } => {
            let error = |n: f64| mean_margin(confidence, sd, n).unwrap_or(f64::INFINITY);
            let most = 3.2 * margin;
            // Where the curve enters the graph.
            let (mut low, mut high) = (0.0, n as f64);
            for _ in 0..60 {
                let middle = (low + high) / 2.0;
                if error(middle) > most { low = middle } else { high = middle }
            }
            let end = (2.5 * n as f64).max(mine.unwrap_or(0) as f64).max(12.0) * 1.05;
            let mut points = along((high, (3.0 * high).min(end)), error);
            points.extend(along(((3.0 * high).min(end), end), error));
            let own = mine.map(|m| m as f64).filter(|m| error(*m) <= most);
            let dots = [Some((0, n as f64)), own.map(|m| (1, m))].into_iter().flatten();
            draw(
                goal,
                width,
                Plot {
                    title: "How the error shrinks with more samples",
                    how: format!("{n} samples needed"),
                    names: ["Number of samples".into(), "Margin of error of the mean".into()],
                    reach: [(0.0, end), (0.0, most)],
                    ticks: [&rounded, &|y| if y == 0.0 { "0".into() } else { format!("±{}", rounded(y)) }],
                    curves: vec![Curve { name: String::new(), points }],
                    levels: vec![Level {
                        y: margin,
                        name: format!("asked for: ±{}", crate::num(margin)),
                        align: Align::End,
                        under: false,
                    }],
                    zone: None,
                    dots: dots.map(|(i, x)| (i, x, error(x))).collect(),
                    tip: &|x| {
                        let m = mean_margin(confidence, sd, x.round())?;
                        Some(format!("{} samples: ±{}", x.round(), rounded(m)))
                    },
                },
            )
        }
        Goal::Lot { confidence, share, allowed } => {
            let end = (3.0 * share).min(1.0);
            let sizes: Vec<usize> = [Some(n), mine].into_iter().flatten().collect();
            let curve = |&n: &usize| Curve {
                name: format!("{n} items"),
                points: along((0.0, end), |x| passes(n, allowed, x)),
            };
            draw(
                goal,
                width,
                Plot {
                    title: "Chance that a lot passes",
                    how: format!("{n} items checked, at most {allowed} non-conforming"),
                    names: [
                        "True share of non-conforming items in the lot".into(),
                        "Chance that the lot passes".into(),
                    ],
                    reach: [(0.0, end), (0.0, 1.0)],
                    ticks: [&|x| format!("{}%", percent(x)), &chance],
                    curves: sizes.iter().map(curve).collect(),
                    levels: vec![Level {
                        y: 1.0 - confidence,
                        name: format!("at most {} from {}% up", chance(1.0 - confidence), percent(share)),
                        align: Align::End,
                        under: false,
                    }],
                    zone: Some((share, end, "lots that should not pass")),
                    dots: vec![(0, share, passes(n, allowed, share))],
                    tip: &|x| {
                        let all = sizes.iter().map(|n| {
                            let name = if sizes.len() > 1 { format!("{n} items: ") } else { String::new() };
                            format!("\n{name}passes {}", chance(passes(*n, allowed, x)))
                        });
                        Some(format!("{}% non-conforming{}", rounded(100.0 * x), all.collect::<String>()))
                    },
                },
            )
        }
        Goal::Test(plan) => test(goal, &plan, n, mine, width),
    })
}

fn test(goal: &Goal, plan: &Plan, n: usize, mine: Option<usize>, width: f64) -> Figure {
    let Plan { test, alternative: side, alpha, beta, delta, .. } = *plan;
    let (null, what) = (plan.null(), subject(test));
    let (share, two) = (test == Test::Proportion, test.two_samples());
    let (before, after) = match side {
        Alternative::Greater => (0.4, 1.9),
        Alternative::Less => (1.9, 0.4),
        Alternative::TwoSided => (1.7, 1.7),
    };
    let mut reach = (null - before * delta, null + after * delta);
    if share {
        reach = (reach.0.max(0.0), reach.1.min(1.0));
    }
    let each = if two { " each" } else { "" };
    let mut tests = vec![(format!("{n} samples{each}"), plan.with(n))];
    tests.extend(mine.map(|m| (format!("your {m}{each}"), plan.with(m))));
    let curve = |(name, power): &(String, openucl_core::sample_size::Power)| Curve {
        name: name.clone(),
        points: along(reach, |x| power.at(x)),
    };
    let away = |x: f64| rounded(x.abs());
    let truth = |x: f64| match () {
        () if share => format!("true share {}%", rounded(100.0 * x)),
        () if two && x == 0.0 => format!("the two {what}s are equal"),
        () if two => {
            format!("true {what} of sample 1 {} {}", away(x), if x > 0.0 { "higher" } else { "lower" })
        }
        () if x == 0.0 => format!("true {what} at the action level"),
        () => format!("true {what} {} {} the level", away(x), if x > 0.0 { "above" } else { "below" }),
    };
    let ends = plan.ends();
    let mut gray = match side {
        Alternative::Greater => (null, null + delta),
        Alternative::Less => (null - delta, null),
        Alternative::TwoSided => (null - delta, null + delta),
    };
    if share {
        gray = (gray.0.max(0.0), gray.1.min(1.0));
    }
    let own = plan.with(n);
    let mut dots: Vec<_> = ends.iter().map(|x| (0, *x, own.at(*x))).collect();
    dots.push((0, null, own.at(null)));
    let (asked, mistake) = match side {
        Alternative::Greater => (Align::Start, Align::End),
        Alternative::Less => (Align::End, Align::Start),
        // The curve is low in the middle and high at both ends.
        Alternative::TwoSided => (Align::Middle, Align::End),
    };
    draw(
        goal,
        width,
        Plot {
            title: "Chance that the test answers yes",
            how: format!("{} · {n} samples{each}", question(test, side)),
            names: [
                match () {
                    () if share => "True share of values above the action level".into(),
                    () if two => format!("True difference between the {what}s, sample 1 − sample 2"),
                    () => format!("True {what}, as distance from the action level"),
                },
                "Chance of a “yes”".into(),
            ],
            reach: [reach, (0.0, 1.0)],
            ticks: [
                &|x| match () {
                    () if share => format!("{}%", percent(x)),
                    () if x == 0.0 => if two { "equal" } else { "level" }.into(),
                    () => format!("{}{}", if x > 0.0 { "+" } else { "−" }, away(x)),
                },
                &chance,
            ],
            curves: tests.iter().map(curve).collect(),
            levels: vec![
                Level {
                    y: 1.0 - beta,
                    name: format!("{} asked for", chance(1.0 - beta)),
                    align: asked,
                    under: true,
                },
                Level {
                    y: alpha,
                    name: format!("{} yes by mistake", chance(alpha)),
                    align: mistake,
                    under: false,
                },
            ],
            zone: Some((gray.0, gray.1, "gray region: too close to call")),
            dots,
            tip: &|x| {
                // The value of the null hypothesis itself, when the mouse is on it.
                let x = if (x - null).abs() < (reach.1 - reach.0) / 200.0 { null } else { x };
                let all = tests.iter().map(|(name, power)| {
                    let name = if tests.len() > 1 { format!("{name}: ") } else { String::new() };
                    format!("\n{name}yes {}", chance(power.at(x)))
                });
                Some(truth(x) + &all.collect::<String>())
            },
        },
    )
}

fn draw(goal: &Goal, width: f64, plot: Plot) -> Figure {
    let file = format!("Sample sizes, {}: {}", goal.group().to_lowercase(), goal.name());
    let subject = Subject { title: plot.title, axis: &plot.names[1], file: &file, ignored: false, width };
    let mut figure = frame(&subject, width, 0.0, &plot.how);
    let right = width - 24.0;
    let mut top = 62.0;
    if plot.curves.len() > 1 {
        let mut x = LEFT;
        for (i, curve) in plot.curves.iter().enumerate() {
            let (from, to, stroke) = ([x, 62.0], [x + 26.0, 62.0], (Ink::Series(i), 2.4));
            match i {
                0 => figure.line(from, to, stroke),
                _ => figure.dashed(from, to, stroke, [7.0, 4.5]),
            }
            figure.text([x + 33.0, 62.0], &curve.name, Ink::Text, Align::Start);
            x += 55.0 + 6.8 * curve.name.chars().count() as f64;
        }
        top = 82.0;
    }
    let bottom = top + 290.0;
    let [(x0, x1), (y0, y1)] = plot.reach;
    let x = Scale { low: x0, high: x1, from: LEFT, to: right, log: false };
    let y = Scale { low: y0, high: y1, from: bottom, to: top, log: false };

    if let Some((from, to, _)) = plot.zone {
        let (min, max) = ([x.at(from), top], [x.at(to), bottom]);
        figure.shapes.push(Shape::Rect { min, max, radius: 0.0, fill: (Ink::Grid, 0.6), stroke: None });
    }
    for tick in y.ticks(5.0) {
        let at = y.at(tick);
        figure.line([LEFT, at], [right, at], (Ink::Grid, 1.0));
        figure.text([LEFT - 8.0, at], (plot.ticks[1])(tick), Ink::Weak, Align::End);
    }
    figure.line([LEFT, bottom], [right, bottom], (Ink::Axis, 1.0));
    for tick in x.ticks(((right - LEFT) / 75.0).min(9.0)) {
        let at = x.at(tick);
        figure.line([at, bottom], [at, bottom + 4.0], (Ink::Axis, 1.0));
        figure.text([at, bottom + 14.0], (plot.ticks[0])(tick), Ink::Weak, Align::Middle);
    }
    for level in &plot.levels {
        let at = y.at(level.y);
        figure.dashed([LEFT, at], [right, at], (Ink::Weak, 1.3), [4.0, 4.0]);
    }
    for (i, curve) in plot.curves.iter().enumerate() {
        let at = |p: &[f64; 2]| [x.at(p[0]), y.at(p[1].clamp(y0, y1))];
        let points: Vec<Point> = curve.points.iter().map(at).collect();
        match i {
            0 => figure.shapes.push(Shape::Curve { points, stroke: (Ink::Series(0), 2.4) }),
            _ => dashes(&mut figure, &points, (Ink::Series(i), 2.4)),
        }
    }
    for &(i, a, b) in &plot.dots {
        marker(&mut figure, [x.at(a), y.at(b)], 5.0, Ink::Series(i), false, 0);
    }
    // The words last, over the lines.
    let mut write = |at: Point, text: &str, align: Align| {
        let text = figure.text(at, text, Ink::Weak, align);
        (text.size, text.halo) = (11.5, true);
    };
    if let Some((from, to, name)) = plot.zone {
        write([(x.at(from) + x.at(to)) / 2.0, top + 12.0], name, Align::Middle);
    }
    for level in &plot.levels {
        let at = match level.align {
            Align::Start => LEFT + 6.0,
            Align::Middle => (LEFT + right) / 2.0,
            Align::End => right - 6.0,
        };
        // Not over the edges of the graph.
        let height = y.at(level.y) + if level.under { 11.0 } else { -10.0 };
        write([at, height.clamp(top + 26.0, bottom - 9.0)], &level.name, level.align);
    }
    let step = (right - LEFT) / STEPS as f64;
    for i in 0..=STEPS {
        let value = x0 + (x1 - x0) * i as f64 / STEPS as f64;
        if let Some(text) = (plot.tip)(value) {
            let at = LEFT + step * i as f64;
            figure.tip([at - step / 2.0, top], [at + step / 2.0, bottom], text);
        }
    }
    value_name(&mut figure, subject.axis, false, (top + bottom) / 2.0);
    figure.text([(LEFT + right) / 2.0, bottom + 35.0], &plot.names[0], Ink::Text, Align::Middle);
    let inputs = goal.inputs();
    let inputs = format!("{}{}.", inputs[..1].to_uppercase(), &inputs[1..]);
    caption(&mut figure, &subject, bottom + 60.0, &[&inputs]);
    figure
}
