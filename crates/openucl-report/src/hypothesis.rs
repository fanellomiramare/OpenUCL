//! Hypothesis test sheets: one sample against a value, two samples, several groups.

use openucl_core::anova::{Anova, KruskalWallis};
use openucl_core::format::significant;
use openucl_core::one_sample::SIGNED_RANK_EXACT_MAX;
use openucl_core::sample::{mean, standard_deviation};
use openucl_core::{Alternative, Observation, StatError, Test, one_sample, two_sample};
use openucl_data::Series;

use crate::sheet::{Fact, Section, Sheet, Tone};
use crate::ucl::values_fact;
use crate::{
    Pick, Report, Source, cell, identification, nondetects, num, p_value, percent, series_header, yes_no,
};

/// `difference` is the substantial difference S; `p0` and what follows are the proportion test.
#[rustfmt::skip]
pub const ONE_SAMPLE_HEADER: [&str; 21] = [
    "point", "parameter", "n", "nd", "nd_pct", "cs", "form", "difference", "t_statistic", "t_p", "t_reject",
    "sign_statistic", "sign_p", "sign_reject", "wilcoxon_statistic", "wilcoxon_p", "wilcoxon_reject", "p0",
    "above", "proportion_p", "proportion_reject",
];
#[rustfmt::skip]
pub const TWO_SAMPLE_HEADER: [&str; 26] = [
    "comparison", "n1", "nd1", "n2", "nd2", "form", "difference", "t_statistic", "t_df", "t_p", "t_reject",
    "satterthwaite_df", "satterthwaite_p", "satterthwaite_reject", "wmw_z", "wmw_p", "wmw_reject", "gehan_z",
    "gehan_p", "gehan_reject", "tarone_ware_z", "tarone_ware_p", "tarone_ware_reject", "f_statistic", "f_p",
    "f_reject",
];
#[rustfmt::skip]
pub const ANOVA_HEADER: [&str; 9] = [
    "parameter", "groups", "n_observations", "f", "p_anova", "anova_reject", "kw_h", "kw_p", "kw_reject",
];

/// Level and hypothesis of a test.
#[derive(Debug, Clone, Copy)]
pub struct TestOptions {
    pub alpha: f64,
    pub alternative: Alternative,
    /// Substantial difference S, added to the reference of Form 2; 0 without it.
    pub difference: f64,
    /// The proportion of the proportion test, which is left out without it.
    pub p0: Option<f64>,
}

impl TestOptions {
    /// The name of the hypothesis in the TG (section 6.3).
    pub fn form(self) -> &'static str {
        match self.alternative {
            Alternative::Greater => "Form 1",
            Alternative::Less if self.difference > 0.0 => "Form 2 with S",
            Alternative::Less => "Form 2",
            Alternative::TwoSided => "Two-sided",
        }
    }

    /// "Form 1 (HA: mean > Cs)"
    fn hypothesis(self, what: &str, reference: &str) -> String {
        let sign = match self.alternative {
            Alternative::Greater => ">",
            Alternative::Less => "<",
            Alternative::TwoSided => "<>",
        };
        let s = if self.difference > 0.0 { " + S" } else { "" };
        format!("{} (HA: {what} {sign} {reference}{s})", self.form())
    }

    fn p_column(self) -> &'static str {
        if self.alternative == Alternative::TwoSided { "p (two-sided)" } else { "p (one-sided)" }
    }

    /// What the test shows and what it does not, for a value against a reference.
    fn conclusions(self, what: &str, reference: &str) -> [String; 2] {
        match self.alternative {
            Alternative::Greater => {
                [format!("{what} above {reference}"), format!("Not shown above {reference}")]
            }
            Alternative::Less => {
                [format!("{what} below {reference}"), format!("Not shown below {reference}")]
            }
            Alternative::TwoSided => [
                format!("{what} different from {reference}"),
                format!("No difference from {reference} shown"),
            ],
        }
    }

    /// The conclusion in words: red when the data exceed the reference (Form 1), green when they
    /// are shown below it (Form 2), amber when they only differ; `side` says which way.
    fn verdict(self, label: &str, test: &Test, [shown, not_shown]: [String; 2], side: &str) -> Fact {
        let p = p_value(test.p_value);
        let label = format!("{label}, {}", self.form());
        if !test.rejects(self.alpha) {
            return Fact::new(label, not_shown, format!("H0 kept, p = {p}"), Tone::Plain);
        }
        let (tone, detail) = match self.alternative {
            Alternative::Greater => (Tone::Failed, format!("H0 rejected, p = {p}")),
            Alternative::Less => (Tone::Passed, format!("H0 rejected, p = {p}")),
            // Short enough for one line of a card.
            Alternative::TwoSided => (Tone::Notice, format!("p = {p}; {side}")),
        };
        Fact::new(label, shown, detail, tone)
    }

    fn check(self) -> Result<(), String> {
        let valid = self.difference == 0.0
            || (self.difference > 0.0
                && self.difference.is_finite()
                && self.alternative == Alternative::Less);
        if !valid {
            return Err("the substantial difference S is a number above 0, for Form 2".into());
        }
        if self.difference > 0.0 && self.p0.is_some() {
            return Err("the proportion test has no substantial difference S".into());
        }
        Ok(())
    }
}

fn side(higher: bool) -> &'static str {
    if higher { "it is higher" } else { "it is lower" }
}

/// What the rank tests of several samples do with the nondetects, if there are any.
fn censoring(pooled: &[Observation]) -> Option<String> {
    let limit = two_sample::largest_detection_limit(pooled)?;
    let detects = pooled.iter().filter(|o| !o.nondetect && o.value < limit).count();
    Some(format!(
        "all the nondetects and the {detects} detected values below the largest detection limit, {}, are tied \
         (TG section 6.9.1.2)",
        num(limit)
    ))
}

/// Tests of a series against the comparison value `cs`.
pub fn one_sample(
    s: &Series,
    source: &Source,
    cs: f64,
    options: TestOptions,
    pick: Pick,
) -> Result<Report, String> {
    let TestOptions { alpha, alternative, difference, p0 } = options;
    options.check()?;
    let data = &s.observations;
    if data.len() < 2 {
        return Err("fewer than 2 observations".into());
    }
    // Form 2 with S is Form 2 against the comparison value plus S (TG section 6.3).
    // Rounded, so that 0.1 + 0.2 is the 0.3 of the data.
    let reference: f64 = format!("{:.14e}", cs + difference).parse().expect("a number");
    let detects = s.detects();
    let mut warnings = Vec::new();
    let mut title =
        format!("ONE-SAMPLE HYPOTHESIS TESTS (alpha = {}, Cs = {}", significant(alpha, 2), num(cs));
    if difference > 0.0 {
        title += &format!(", S = {}", num(difference));
    }
    if let Some(p0) = p0 {
        title += &format!(", P0 = {}", num(p0));
    }
    let mut sheet = Sheet::new(&(title + ")"), vec![("input", source.to_string()), series_header(s)]);
    let columns = ["test", "form", "statistic", options.p_column(), "reject H0"];
    let section = sheet.section("one-sample tests", &columns);

    let mut cells = identification(s);
    cells.push(cell(cs));
    cells.push(options.form().into());
    cells.push(cell((difference > 0.0).then_some(difference)));
    let above = data.iter().filter(|o| !o.nondetect && o.value > reference).count();
    let below = data.iter().filter(|o| o.value < reference).count();
    let approximation = one_sample::signed_rank_approximation(data, reference, alternative);
    let tests = [
        (
            "Student's t",
            "t-Test",
            "mean",
            Pick::T,
            one_sample::t_test(&detects, reference, alternative),
            mean(&detects) > reference,
        ),
        (
            "sign (exact binomial)",
            "Sign test",
            "median",
            Pick::Sign,
            one_sample::sign_test(data, reference, alternative),
            above > below,
        ),
        (
            "Wilcoxon signed-rank",
            "Wilcoxon signed rank",
            "median",
            Pick::SignedRank,
            one_sample::signed_rank_test(data, reference, alternative),
            approximation.as_ref().is_ok_and(|z| z.statistic > 0.0),
        ),
    ];
    let mut key = vec![values_fact(s)];
    if pick.shows(Pick::T) && detects.len() > 1 {
        let detail = format!("standard deviation {}", num(standard_deviation(&detects)));
        let label = if detects.len() < s.observations.len() { "Mean of the detects" } else { "Mean" };
        key.push(Fact::new(label, num(mean(&detects)), detail, Tone::Plain));
    }
    let ranks = pick.shows(Pick::Sign) || pick.shows(Pick::SignedRank);
    if ranks {
        let label = format!("Above / below {}", num(reference));
        key.push(Fact::new(label, format!("{above} / {below}"), "values", Tone::Plain));
    }
    for (name, short, what, test_pick, test, higher) in tests {
        let shown = pick.shows(test_pick);
        match test {
            Ok(t) => {
                let reject = yes_no(t.rejects(alpha));
                if shown {
                    let form = options.hypothesis(what, "Cs");
                    section.row([name, &form, &num(t.statistic), &p_value(t.p_value), reject]);
                    let what = if what == "mean" { "Mean" } else { "Median" };
                    key.push(options.verdict(
                        short,
                        &t,
                        options.conclusions(what, &num(reference)),
                        side(higher),
                    ));
                }
                cells.extend([cell(t.statistic), cell(t.p_value), reject.to_string()]);
            }
            Err(e) => {
                if shown {
                    section.row([name, "-", "-", "-", &format!("n/a: {e}")]);
                    warnings.push(format!("{name}: {e}"));
                }
                cells.extend([String::new(), String::new(), String::new()]);
            }
        }
    }
    if let (true, Ok(z)) =
        (pick.shows(Pick::SignedRank) && data.len() <= SIGNED_RANK_EXACT_MAX, approximation)
    {
        section.row(["  normal approximation (z)", "", &num(z.statistic), &p_value(z.p_value), ""]);
        section.note(
            "Wilcoxon signed-rank: the exact p decides; the approximation is the one ProUCL prints above 20 \
             values.",
        );
    }
    if difference > 0.0 {
        section.note(format!(
            "with S, rejecting H0 shows a value below {}, that is Cs plus S; it does not show a value below {}.",
            num(reference),
            num(cs)
        ));
    }
    let nd = nondetects(s);
    if nd > 0 && pick.shows(Pick::T) {
        section.note(format!("the t test uses the detected values only: {nd} nondetects are left out."));
    }
    if nd > 0 && ranks {
        section.note(
            "sign: the nondetects below Cs count as below it, the others are left out (TG section 6.6.3.2); \
             signed-rank: half the detection limit replaces the nondetects (TG section 6.6.4.2).",
        );
        let unplaced = data.iter().filter(|o| o.nondetect && o.value >= reference).count();
        if unplaced > 0 {
            let warning = format!(
                "{unplaced} nondetects have a detection limit not below {}, so they may be on either side of \
                 it: the sign test leaves them out, the signed-rank test is unreliable",
                num(reference)
            );
            section.note(format!("{warning}."));
            warnings.push(warning);
        }
    }
    sheet.key = key;
    match p0 {
        Some(p0) => {
            cells.push(cell(p0));
            cells.extend(proportion(&mut sheet, &mut warnings, data, cs, p0, options));
        }
        None => cells.resize(ONE_SAMPLE_HEADER.len(), String::new()),
    }
    Ok(Report { sheet, cells, warnings })
}

/// Adds the proportion test to a one-sample sheet; returns its cells after `p0`.
fn proportion(
    sheet: &mut Sheet,
    warnings: &mut Vec<String>,
    data: &[Observation],
    cs: f64,
    p0: f64,
    options: TestOptions,
) -> [String; 3] {
    let share = |count: usize| format!("{}%", significant(100.0 * count as f64 / data.len() as f64, 3));
    let above = data.iter().filter(|o| !o.nondetect && o.value > cs).count();
    let unknown = data.iter().filter(|o| o.nondetect && o.value > cs).count();
    let label = format!("Above {}", num(cs));
    let section = sheet.sections.last_mut().expect("the one-sample tests");
    let test = match one_sample::proportion_test(data, cs, p0, options.alternative) {
        Ok(test) => test,
        Err(e) => {
            section.row(["proportion (exact binomial)", "-", "-", "-", "n/a"]);
            section.note(format!("proportion: {e}"));
            warnings.push(format!("proportion: {e}"));
            let count = format!("{above} to {} of {}", above + unknown, data.len());
            sheet.key.push(Fact::new(label, count, "not known exactly", Tone::Plain));
            let detail = format!("{unknown} nondetects may be above");
            sheet.key.push(Fact::new("Proportion", "Not computed", detail, Tone::Notice));
            return [const { String::new() }; 3];
        }
    };
    let (exact, approximate, limit) = (test.exact, test.approximate, format!("{}%", percent(p0)));
    let reject = yes_no(exact.rejects(options.alpha));
    let form = options.hypothesis("P", "P0");
    let name = "proportion (exact binomial)";
    section.row([name, &form, &num(exact.statistic), &p_value(exact.p_value), reject]);
    let name = "  normal approximation (z)";
    let reliable = test.expected >= 5.0;
    if reliable {
        section.row([name, "", &num(approximate.statistic), &p_value(approximate.p_value), ""]);
        section.note("proportion: the exact p decides; the approximation is the p ProUCL prints.");
    } else {
        section.row([name, "", "-", "-", ""]);
        section.note(format!(
            "proportion: the exact p decides. The normal approximation, the p ProUCL prints, would give {}: it \
             is not reliable here, because the smaller of n P0 and n (1 - P0) is {}, below 5 (TG section 6.6.2).",
            p_value(approximate.p_value),
            num(test.expected)
        ));
    }
    if options.alternative == Alternative::TwoSided {
        section.note("proportion: the two-sided p is twice the smaller tail of the binomial distribution.");
    }
    let count = format!("{above} of {}", test.n);
    sheet.key.push(Fact::new(label, count, share(above), Tone::Plain));
    let words = match options.alternative {
        Alternative::Greater => [format!("More than {limit}"), format!("Not shown above {limit}")],
        Alternative::Less => [format!("Less than {limit}"), format!("Not shown below {limit}")],
        Alternative::TwoSided => {
            [format!("Different from {limit}"), format!("No difference from {limit} shown")]
        }
    };
    let higher = above as f64 > p0 * test.n as f64;
    sheet.key.push(options.verdict("Proportion", &exact, words, side(higher)));
    if approximate.rejects(options.alpha) != exact.rejects(options.alpha) {
        sheet.notice = Some(format!(
            "with its normal approximation, p = {}, ProUCL 5.2 would {} H0.",
            p_value(approximate.p_value),
            if approximate.rejects(options.alpha) { "reject" } else { "keep" }
        ));
    }
    [above.to_string(), cell(exact.p_value), reject.to_string()]
}

/// A sample of a comparison and how to call it.
#[derive(Debug, Clone)]
pub struct Sample {
    pub name: String,
    pub observations: Vec<Observation>,
}

/// Tests of `first` against `second`; `headers` say where they come from.
pub fn two_sample(
    first: &Sample,
    second: &Sample,
    mut headers: Vec<(&'static str, String)>,
    options: TestOptions,
    pick: Pick,
) -> Result<Report, String> {
    let TestOptions { alpha, alternative, difference, .. } = options;
    options.check()?;
    let samples = [first, second];
    let detects = samples
        .map(|s| -> Vec<f64> { s.observations.iter().filter(|o| !o.nondetect).map(|o| o.value).collect() });
    let n = samples.map(|s| s.observations.len());
    let nd = [n[0] - detects[0].len(), n[1] - detects[1].len()];
    if n.iter().any(|n| *n < 2) {
        return Err("each sample needs at least 2 observations".into());
    }
    let [x, y] = &detects;

    let mut warnings = Vec::new();
    for (i, key) in ["sample 1", "sample 2"].into_iter().enumerate() {
        headers.push((key, format!("{}    n = {}    ND = {}", samples[i].name, n[i], nd[i])));
    }
    let mut title = format!("TWO-SAMPLE HYPOTHESIS TESTS (alpha = {}", significant(alpha, 2));
    if difference > 0.0 {
        title += &format!(", S = {}", num(difference));
    }
    let mut sheet = Sheet::new(&(title + ")"), headers);
    let columns = ["test", "form", "statistic", "df", options.p_column(), "reject H0"];
    let section = sheet.section("two-sample tests", &columns);

    let mut cells = vec![format!("{} vs {}", first.name, second.name)];
    cells.extend([n[0], nd[0], n[1], nd[1]].map(|n| n.to_string()));
    cells.extend([options.form().into(), cell((difference > 0.0).then_some(difference))]);
    let total = |i: usize| {
        let mean = if pick.shows(Pick::T) && !detects[i].is_empty() {
            format!(", mean {}", num(mean(&detects[i])))
        } else {
            String::new()
        };
        format!("{} detected, {} ND{mean}", n[i] - nd[i], nd[i])
    };
    let mut key = vec![
        Fact::new("Sample 1", n[0].to_string(), total(0), Tone::Plain),
        Fact::new("Sample 2", n[1].to_string(), total(1), Tone::Plain),
    ];
    let mut add =
        |section: &mut Section, name: &str, what: &str, shown: Pick, test: openucl_core::Result<Test>| {
            let form = options.hypothesis(&format!("{what}1"), &format!("{what}2"));
            let shown = pick.shows(shown);
            match test {
                Ok(t) => {
                    let reject = yes_no(t.rejects(alpha));
                    let df = t.df.map_or("normal approx.".into(), num);
                    if shown {
                        section.row([name, &form, &num(t.statistic), &df, &p_value(t.p_value), reject]);
                        let first =
                            if t.statistic > 0.0 { "sample 1 is higher" } else { "sample 1 is lower" };
                        let words = match (alternative, what) {
                            (Alternative::TwoSided, "mean") => {
                                ["The means differ".into(), "No difference shown".into()]
                            }
                            (Alternative::TwoSided, _) => {
                                ["The samples differ".into(), "No difference shown".into()]
                            }
                            (Alternative::Less, _) if difference > 0.0 => {
                                let s = num(difference);
                                [format!("Excess below {s}"), format!("Excess not shown below {s}")]
                            }
                            _ => options.conclusions("Sample 1", "sample 2"),
                        };
                        key.push(options.verdict(name, &t, words, first));
                    }
                    [cell(t.statistic), cell(t.df), cell(t.p_value), reject.to_string()]
                }
                Err(e) => {
                    if shown {
                        section.row([name, "-", "-", "-", "-", &format!("n/a: {e}")]);
                        warnings.push(format!("{name}: {e}"));
                    }
                    [const { String::new() }; 4]
                }
            }
        };
    // Form 2 with S is Form 2 against the second sample moved up by S (TG section 6.3).
    let moved: Vec<f64> = y.iter().map(|v| v + difference).collect();
    let ranks = |test: fn(&[Observation], &[Observation], Alternative) -> openucl_core::Result<Test>| {
        if difference > 0.0 {
            return Err(StatError("this test has no substantial difference S".into()));
        }
        test(&first.observations, &second.observations, alternative)
    };
    cells.extend(add(
        section,
        "Student's t (pooled)",
        "mean",
        Pick::T,
        two_sample::t_test(x, &moved, alternative),
    ));
    let [_, df, p, reject] = add(
        section,
        "Satterthwaite t",
        "mean",
        Pick::T,
        two_sample::satterthwaite_test(x, &moved, alternative),
    );
    cells.extend([df, p, reject]);
    let [z, _, p, reject] =
        add(section, "Wilcoxon-Mann-Whitney", "sample", Pick::Wmw, ranks(two_sample::wmw_test));
    cells.extend([z, p, reject]);
    if nd == [0, 0] {
        cells.resize(cells.len() + 6, String::new());
    } else {
        let gehan = add(section, "Gehan (with NDs)", "sample", Pick::Gehan, ranks(two_sample::gehan_test));
        let name = "Tarone-Ware (with NDs)";
        let tarone_ware = add(section, name, "sample", Pick::TaroneWare, ranks(two_sample::tarone_ware_test));
        for [z, _, p, reject] in [gehan, tarone_ware] {
            cells.extend([z, p, reject]);
        }
        section.note(
            "Gehan and Tarone-Ware include the nondetects at their detection limits (TG sections 6.9.2-6.9.3); \
             the normal approximation is unreliable below 10 observations per sample.",
        );
        section.note(format!(
            "the t and F tests use the detected values only: {} nondetects are left out.",
            nd[0] + nd[1]
        ));
        let ties = censoring(&[&first.observations[..], &second.observations].concat()).unwrap_or_default();
        section.note(format!("WMW: {ties}; with several detection limits prefer Gehan or Tarone-Ware."));
    }
    let shown = pick.shows(Pick::T);
    match two_sample::f_test(x, y) {
        Ok(f) => {
            let reject = yes_no(f.p_value <= alpha);
            let df = format!("{},{}", num(f.df1), num(f.df2));
            let p = format!("{} (two-sided)", p_value(f.p_value));
            if shown {
                section.row(["F test (variances)", "HA: variances differ", &num(f.f), &df, &p, reject]);
            }
            cells.extend([cell(f.f), cell(f.p_value), reject.to_string()]);
        }
        Err(e) => {
            if shown {
                section.row(["F test (variances)", "-", "-", "-", "-", &format!("n/a: {e}")]);
            }
            warnings.push(format!("F test: {e}"));
        }
    }
    if pick.shows(Pick::Wmw) {
        section.note("WMW uses the normal approximation with continuity and tie corrections.");
    }
    if difference > 0.0 {
        let s = num(difference);
        sheet.sections[0].note(format!(
            "t: the statistic compares mean 1 - mean 2 with S = {s}. Rejecting H0 shows that the excess of \
             sample 1, if any, is below {s}; it does not show sample 1 below sample 2."
        ));
    }
    sheet.key = key;
    Ok(Report { sheet, cells, warnings })
}

/// Compares the groups of one parameter: one series per group.
pub fn anova(groups: &[&Series], source: &Source, alpha: f64, pick: Pick) -> Result<Report, String> {
    let mut warnings = Vec::new();
    let mut used = Vec::new();
    for s in groups {
        if s.observations.len() < 2 {
            warnings.push(format!("group {} left out: fewer than 2 observations", s.point));
        } else {
            used.push(s);
        }
    }
    if used.len() < 2 {
        return Err("ANOVA requires at least 2 groups with 2 or more observations each".into());
    }
    let level = significant(alpha, 2);
    let total: usize = used.iter().map(|s| s.observations.len()).sum();
    let parameter = &groups[0].parameter;
    let headers = vec![
        ("input", source.to_string()),
        ("parameter", format!("{parameter}    {} groups, {total} observations", used.len())),
    ];
    let title = format!("ONE-WAY ANOVA / KRUSKAL-WALLIS (alpha = {level})");
    let mut sheet = Sheet::new(&title, headers);

    let section = sheet.section("groups", &["group", "n", "ND", "mean", "sd"]);
    let mut values = Vec::new();
    for s in &used {
        let (x, n, nd) = (s.detects(), s.observations.len().to_string(), nondetects(s).to_string());
        section.row([&s.point, &n, &nd, &num(mean(&x)), &num(standard_deviation(&x))]);
        if x.len() < 2 {
            warnings.push(format!("ANOVA: group {} left out: fewer than 2 detects", s.point));
        } else {
            values.push(x);
        }
    }
    let nd: usize = used.iter().map(|s| nondetects(s)).sum();
    if nd > 0 {
        section.note("mean and sd are those of the detected values.");
    }
    let outcome = |p: f64| {
        if p <= alpha { format!("REJECTED at {level}") } else { format!("not rejected at {level}") }
    };

    let mut cells = vec![parameter.clone(), used.len().to_string(), total.to_string()];
    let mut key =
        vec![Fact::new("Groups", used.len().to_string(), format!("{total} observations"), Tone::Plain)];
    let differ = |label: &str, what: &str, p: f64| {
        let value = if p <= alpha {
            format!("Group {what} differ")
        } else {
            format!("No difference shown in {what}")
        };
        Fact::new(label, value, format!("p = {}, alpha {level}", p_value(p)), Tone::Plain)
    };
    let columns = ["source", "SS", "df", "MS", "F", "p (upper tail)"];
    let mut hidden = Section::default();
    let section = if pick.shows(Pick::Anova) {
        sheet.section("one-way anova (classical)", &columns)
    } else {
        &mut hidden
    };
    match Anova::compute(&values) {
        Ok(a) => {
            let line = |ss: f64, df: f64| [num(ss), num(df), num(ss / df)];
            let [ss, df, ms] = line(a.ss_between, a.df_between);
            section.row(["between groups", &ss, &df, &ms, &num(a.f), &p_value(a.p_value)]);
            let [ss, df, ms] = line(a.ss_within, a.df_within);
            section.row(["within groups", &ss, &df, &ms, "", ""]);
            section.note(format!("H0: all group means are equal; {}.", outcome(a.p_value)));
            if pick.shows(Pick::Anova) {
                key.push(differ("Classical ANOVA", "means", a.p_value));
            }
            cells.extend([cell(a.f), cell(a.p_value), yes_no(a.p_value <= alpha).to_string()]);
        }
        Err(e) => {
            section.note(format!("not available: {e}"));
            warnings.push(format!("ANOVA: {e}"));
            cells.resize(6, String::new());
        }
    }
    if nd > 0 {
        section.note(format!("ANOVA uses the detected values only: {nd} nondetects are left out."));
    }
    let columns = ["statistic", "value", "df", "p (upper tail)"];
    let mut hidden = Section::default();
    let section = if pick.shows(Pick::KruskalWallis) {
        sheet.section("kruskal-wallis (nonparametric)", &columns)
    } else {
        &mut hidden
    };
    let observations: Vec<_> = used.iter().map(|s| s.observations.clone()).collect();
    match KruskalWallis::compute(&observations) {
        Ok(k) => {
            section.row(["H (tie corrected)", &num(k.h), &num(k.df), &p_value(k.p_value)]);
            section.note(format!("H0: all group locations are equal; {}.", outcome(k.p_value)));
            if pick.shows(Pick::KruskalWallis) {
                key.push(differ("Kruskal-Wallis", "locations", k.p_value));
            }
            cells.extend([cell(k.h), cell(k.p_value), yes_no(k.p_value <= alpha).to_string()]);
        }
        Err(e) => {
            section.note(format!("not available: {e}"));
            warnings.push(format!("Kruskal-Wallis: {e}"));
        }
    }
    if let Some(ties) = censoring(&observations.concat()) {
        section.note(format!("{ties}, as in the Wilcoxon-Mann-Whitney test (TG section 9.3)."));
    }
    sheet.key = key;
    Ok(Report { sheet, cells, warnings })
}
