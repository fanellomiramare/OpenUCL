//! Hypothesis test sheets: one sample against a value, two samples, several groups.

use openucl_core::anova::{Anova, KruskalWallis};
use openucl_core::format::significant;
use openucl_core::sample::{mean, standard_deviation};
use openucl_core::{Alternative, Observation, Test, one_sample, two_sample};
use openucl_data::Series;

use crate::sheet::{Fact, Section, Sheet, Tone};
use crate::ucl::values_fact;
use crate::{Pick, Report, Source, cell, identification, nondetects, num, p_value, series_header, yes_no};

#[rustfmt::skip]
pub const ONE_SAMPLE_HEADER: [&str; 15] = [
    "point", "parameter", "n", "nd", "nd_pct", "cs", "t_statistic", "t_p_one_sided", "t_reject",
    "sign_statistic", "sign_p_one_sided", "sign_reject", "wilcoxon_statistic", "wilcoxon_p_one_sided",
    "wilcoxon_reject",
];
#[rustfmt::skip]
pub const TWO_SAMPLE_HEADER: [&str; 24] = [
    "comparison", "n1", "nd1", "n2", "nd2", "t_statistic", "t_df", "t_p_one_sided", "t_reject",
    "satterthwaite_df", "satterthwaite_p_one_sided", "satterthwaite_reject", "wmw_z", "wmw_p_one_sided",
    "wmw_reject", "gehan_z", "gehan_p_one_sided", "gehan_reject", "tarone_ware_z",
    "tarone_ware_p_one_sided", "tarone_ware_reject", "f_statistic", "f_p_two_sided", "f_reject",
];
#[rustfmt::skip]
pub const ANOVA_HEADER: [&str; 9] = [
    "parameter", "groups", "n_observations", "f", "p_anova", "anova_reject", "kw_h", "kw_p", "kw_reject",
];

/// Names of the two forms as the TG defines them (section 6.3).
fn form(alternative: Alternative, what: &str, reference: &str) -> String {
    match alternative {
        Alternative::Greater => format!("Form 1 (HA: {what} > {reference})"),
        Alternative::Less => format!("Form 2 (HA: {what} < {reference})"),
    }
}

/// What the rank tests of several samples do with the nondetects, if there are any.
/// The conclusion of a one-sided test in words: red when the data exceed the reference
/// (Form 1), green when they are shown below it (Form 2).
fn verdict(
    label: &str,
    test: &Test,
    alpha: f64,
    alternative: Alternative,
    what: &str,
    reference: &str,
) -> Fact {
    let rejects = test.rejects(alpha);
    let form = if alternative == Alternative::Greater { "Form 1" } else { "Form 2" };
    let side = if alternative == Alternative::Greater { "above" } else { "below" };
    let (value, tone) = match (rejects, alternative) {
        (true, Alternative::Greater) => (format!("{what} {side} {reference}"), Tone::Failed),
        (true, Alternative::Less) => (format!("{what} {side} {reference}"), Tone::Passed),
        (false, _) => (format!("Not shown {side} {reference}"), Tone::Plain),
    };
    let h0 = if rejects { "H0 rejected" } else { "H0 kept" };
    Fact::new(format!("{label}, {form}"), value, format!("{h0}, p = {}", p_value(test.p_value)), tone)
}

fn censoring(pooled: &[Observation]) -> Option<String> {
    let limit = two_sample::largest_detection_limit(pooled)?;
    let detects = pooled.iter().filter(|o| !o.nondetect && o.value < limit).count();
    Some(format!(
        "all the nondetects and the {detects} detected values below the largest detection limit, {}, are tied \
         (TG section 6.9.1.2)",
        num(limit)
    ))
}

/// Level and direction of a one-sided test.
#[derive(Debug, Clone, Copy)]
pub struct TestOptions {
    pub alpha: f64,
    pub alternative: Alternative,
}

/// Tests of a series against the comparison value `cs`.
pub fn one_sample(
    s: &Series,
    source: &Source,
    cs: f64,
    options: TestOptions,
    pick: Pick,
) -> Result<Report, String> {
    let TestOptions { alpha, alternative } = options;
    let data = &s.observations;
    if data.len() < 2 {
        return Err("fewer than 2 observations".into());
    }
    let mut warnings = Vec::new();
    let title = format!("ONE-SAMPLE HYPOTHESIS TESTS (alpha = {}, Cs = {})", significant(alpha, 2), num(cs));
    let mut sheet = Sheet::new(&title, vec![("input", source.to_string()), series_header(s)]);
    let columns = ["test", "form", "statistic", "p (one-sided)", "reject H0"];
    let section = sheet.section("one-sample tests", &columns);

    let mut cells = identification(s);
    cells.push(cell(cs));
    let tests = [
        ("Student's t", "t-Test", "mean", Pick::T, one_sample::t_test(&s.detects(), cs, alternative)),
        (
            "sign (exact binomial)",
            "Sign test",
            "median",
            Pick::Sign,
            one_sample::sign_test(data, cs, alternative),
        ),
        (
            "Wilcoxon signed-rank",
            "Wilcoxon signed rank",
            "median",
            Pick::SignedRank,
            one_sample::signed_rank_test(data, cs, alternative),
        ),
    ];
    let mut key = vec![values_fact(s)];
    for (name, short, what, test_pick, test) in tests {
        let shown = pick.shows(test_pick);
        match test {
            Ok(t) => {
                let reject = yes_no(t.rejects(alpha));
                let form = form(alternative, what, "Cs");
                if shown {
                    section.row([name, &form, &num(t.statistic), &p_value(t.p_value), reject]);
                    let what = if what == "mean" { "Mean" } else { "Median" };
                    key.push(verdict(short, &t, alpha, alternative, what, &num(cs)));
                }
                cells.extend([cell(t.statistic), cell(t.p_value), reject.to_string()]);
            }
            Err(e) => {
                if shown {
                    section.row([name, "-", "-", "-", &format!("n/a: {e}")]);
                }
                cells.extend([String::new(), String::new(), String::new()]);
                warnings.push(format!("{name}: {e}"));
            }
        }
    }
    let nd = nondetects(s);
    if nd > 0 {
        section.note(format!("the t test uses the detected values only: {nd} nondetects are left out."));
        section.note(
            "sign: the nondetects below Cs count as below it, the others are left out (TG section 6.6.3.2); \
             signed-rank: half the detection limit replaces the nondetects (TG section 6.6.4.2).",
        );
        let unplaced = data.iter().filter(|o| o.nondetect && o.value >= cs).count();
        if unplaced > 0 {
            let warning = format!(
                "{unplaced} nondetects have a detection limit not below Cs, so they may be on either side of \
                 it: the sign test leaves them out, the signed-rank test is unreliable"
            );
            section.note(format!("{warning}."));
            warnings.push(warning);
        }
    }
    sheet.key = key;
    Ok(Report { sheet, cells, warnings })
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
    let TestOptions { alpha, alternative } = options;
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
    let title = format!("TWO-SAMPLE HYPOTHESIS TESTS (alpha = {})", significant(alpha, 2));
    let mut sheet = Sheet::new(&title, headers);
    let columns = ["test", "form", "statistic", "df", "p (one-sided)", "reject H0"];
    let section = sheet.section("two-sample tests", &columns);

    let mut cells = vec![format!("{} vs {}", first.name, second.name)];
    cells.extend([n[0], nd[0], n[1], nd[1]].map(|n| n.to_string()));
    let total = |i: usize| format!("{} detected, {} ND", n[i] - nd[i], nd[i]);
    let mut key = vec![
        Fact::new("Sample 1", n[0].to_string(), total(0), Tone::Plain),
        Fact::new("Sample 2", n[1].to_string(), total(1), Tone::Plain),
    ];
    let mut add =
        |section: &mut Section, name: &str, what: &str, shown: Pick, test: openucl_core::Result<Test>| {
            let form = form(alternative, &format!("{what}1"), &format!("{what}2"));
            let shown = pick.shows(shown);
            match test {
                Ok(t) => {
                    let reject = yes_no(t.rejects(alpha));
                    let df = t.df.map_or("normal approx.".into(), num);
                    if shown {
                        section.row([name, &form, &num(t.statistic), &df, &p_value(t.p_value), reject]);
                        key.push(verdict(name, &t, alpha, alternative, "Sample 1", "sample 2"));
                    }
                    [cell(t.statistic), cell(t.df), cell(t.p_value), reject.to_string()]
                }
                Err(e) => {
                    if shown {
                        section.row([name, "-", "-", "-", "-", &format!("n/a: {e}")]);
                    }
                    warnings.push(format!("{name}: {e}"));
                    [const { String::new() }; 4]
                }
            }
        };
    cells.extend(add(
        section,
        "Student's t (pooled)",
        "mean",
        Pick::T,
        two_sample::t_test(x, y, alternative),
    ));
    let [_, df, p, reject] =
        add(section, "Satterthwaite t", "mean", Pick::T, two_sample::satterthwaite_test(x, y, alternative));
    cells.extend([df, p, reject]);
    let [z, _, p, reject] = add(
        section,
        "Wilcoxon-Mann-Whitney",
        "sample",
        Pick::Wmw,
        two_sample::wmw_test(&first.observations, &second.observations, alternative),
    );
    cells.extend([z, p, reject]);
    if nd == [0, 0] {
        cells.resize(cells.len() + 6, String::new());
    } else {
        let (x, y) = (&first.observations, &second.observations);
        let gehan = add(
            section,
            "Gehan (with NDs)",
            "sample",
            Pick::Gehan,
            two_sample::gehan_test(x, y, alternative),
        );
        let name = "Tarone-Ware (with NDs)";
        let tarone_ware =
            add(section, name, "sample", Pick::TaroneWare, two_sample::tarone_ware_test(x, y, alternative));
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
