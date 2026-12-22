//! The commands with the options they accept, and the help made from them.

const USAGE: &str = include_str!("usage.txt");

pub struct Command {
    pub name: &'static str,
    files: &'static str,
    about: &'static str,
    /// Accepted besides those of the input, by their long name in [`OPTIONS`].
    pub options: &'static [&'static str],
    examples: &'static [&'static str],
}

#[rustfmt::skip]
const COMMANDS: [Command; 11] = [
    Command {
        name: "summary",
        files: "<file>",
        about: "descriptive statistics of every series",
        options: &["--out"],
        examples: &["summary wells.csv", "summary data.xls --group-col Well -o results"],
    },
    Command {
        name: "gof",
        files: "<file>",
        about: "goodness of fit of every series: Shapiro-Wilk and Lilliefors,\nor the gamma tests with --gamma",
        options: &["--lognormal", "--gamma", "--alpha", "--out"],
        examples: &["gof wells.csv", "gof wells.csv --gamma --alpha 0.01"],
    },
    Command {
        name: "ndstats",
        files: "<file>",
        about: "estimates with nondetects: DL/2, Kaplan-Meier, LROS, GROS",
        options: &["--out"],
        examples: &["ndstats data.xls --value-col TCE --nd-flag-col D_TCE"],
    },
    Command {
        name: "ucl",
        files: "<file>",
        about: "UCLs of the mean with the ProUCL 5.2 recommendation",
        options: &["--alpha", "--boot", "--seed", "--out", "--bundle", "--workbook"],
        examples: &["ucl wells.csv -o results", "ucl data.xls --value-col TCE --nd-flag-col D_TCE"],
    },
    Command {
        name: "btv",
        files: "<file>",
        about: "background threshold values: percentiles, UPL, UTL, USL",
        options: &["--alpha", "--coverage", "--k", "--out", "--bundle", "--workbook"],
        examples: &["btv background.csv --coverage 0.9 --k 5"],
    },
    Command {
        name: "outlier",
        files: "<file>",
        about: "Dixon (n <= 25) and Rosner (n >= 25) outlier tests",
        options: &["--max-outliers", "--out", "--bundle", "--workbook"],
        examples: &["outlier wells.csv --max-outliers 5"],
    },
    Command {
        name: "test1",
        files: "<file>",
        about: "one-sample tests against --cs: t, sign, Wilcoxon; with --p0 also the\nproportion test",
        options: &["--cs", "--lower", "--two-sided", "--difference", "--p0", "--alpha", "--out", "--bundle", "--workbook"],
        examples: &["test1 wells.csv --cs 5", "test1 wells.csv --cs 5 --lower", "test1 wells.csv --cs 5 --p0 0.1"],
    },
    Command {
        name: "test2",
        files: "<file> [file]",
        about: "two-sample tests: t, Satterthwaite, WMW, F; Gehan and Tarone-Ware\nwith nondetects. Two files, or one file with --group-a/--group-b,\nor one file with two --value-col",
        options: &["--group-a", "--group-b", "--lower", "--two-sided", "--difference", "--alpha", "--out", "--bundle", "--workbook"],
        examples: &[
            "test2 site.csv background.csv",
            "test2 data.xlsx --value-col Zn --group-col Zone --group-a Site --group-b Background",
            "test2 data.xls --value-col Site --value-col Background",
        ],
    },
    Command {
        name: "anova",
        files: "<file>",
        about: "one-way ANOVA and Kruskal-Wallis across the groups of a parameter",
        options: &["--alpha", "--out", "--bundle", "--workbook"],
        examples: &["anova data.xlsx --value-col Zn --group-col Zone"],
    },
    Command {
        name: "trend",
        files: "<file>",
        about: "Mann-Kendall, Theil-Sen and least squares trend of every series",
        options: &["--time-col", "--alpha", "--out", "--bundle", "--workbook"],
        examples: &["trend wells.csv", "trend data.xlsx --value-col TCE --time-col Year"],
    },
    Command {
        name: "dump",
        files: "<file>",
        about: "the table as it is read",
        options: &[],
        examples: &["dump data.xls --sheet 2"],
    },
];

const OPTIONS: [(&str, &str); 20] = [
    ("--alpha <x>", "significance level, 1 - confidence (default 0.05)"),
    ("--lognormal", "test the lognormal distribution instead of the normal"),
    ("--gamma", "test the gamma distribution instead of the normal"),
    ("--boot <n>", "bootstrap runs (default 2000)"),
    ("--seed <n>", "bootstrap seed (default 381)"),
    ("--coverage <x>", "coverage of percentiles and tolerance limits (default 0.95)"),
    ("--k <n>", "future comparisons of the simultaneous UPL (default 1, as ProUCL)"),
    ("--max-outliers <n>", "suspected outliers of Rosner's test, 1 to 10 (default 1, as ProUCL)"),
    ("--cs <x>", "comparison value (required)"),
    ("--lower", "the alternative is \"less than\" (TG Form 2)"),
    ("--two-sided", "the alternative is \"different from\""),
    (
        "--difference <S>",
        "Form 2 with the substantial difference S, in the units of the data;\nwith two samples only for the t tests",
    ),
    ("--p0 <x>", "also test the share of values above --cs against <x>, such as 0.1"),
    ("--group-a <name>", "first group to compare"),
    ("--group-b <name>", "second group to compare"),
    (
        "--time-col <name>",
        "numbers or dates (2026-01-31) of the observations (default: 1, 2, 3... in file order)",
    ),
    (
        "-o, --out <dir>",
        "write a summary, as CSV and XLSX, in <dir>, and the sheet of\nevery result, where there is one, in <dir>/<command>/",
    ),
    ("--bundle", "with --out: all the sheets in one file"),
    (
        "--workbook",
        "with --out: also one Excel workbook, as the window saves it, with a\nsummary linked to one worksheet per result",
    ),
    ("--version, --help", ""),
];

pub fn command(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// Whether `syntax`, as "-o, --out <dir>", is the option `name`.
fn is(syntax: &str, name: &str) -> bool {
    syntax.split([' ', ',']).any(|word| word == name)
}

/// Two columns, the second one kept aligned over its lines.
fn entry(left: &str, right: &str) -> String {
    let right = right.replace('\n', &format!("\n{:24}", ""));
    format!("{}\n", format!("  {left:<21} {right}").trim_end())
}

pub fn general() -> String {
    let commands: String =
        COMMANDS.iter().map(|c| entry(&format!("{} {}", c.name, c.files), c.about)).collect();
    let option = |(syntax, text): &(&str, &str)| {
        let takes = |c: &&Command| c.options.iter().any(|name| is(syntax, name));
        let users: Vec<&str> = COMMANDS.iter().filter(takes).map(|c| c.name).collect();
        match users.len() {
            1 | 2 => entry(syntax, &format!("{}: {text}", users.join(", "))),
            _ => entry(syntax, text),
        }
    };
    let options: String = OPTIONS.iter().map(option).collect();
    let usage = USAGE.replace("{commands}\n", &commands).replace("{options}\n", &options);
    format!("openucl {}\n{usage}", openucl_report::VERSION)
}

impl Command {
    pub fn help(&self) -> String {
        let mut text = format!("openucl {} {} [options]\n{}\n", self.name, self.files, self.about);
        if !self.options.is_empty() {
            text += "\noptions:\n";
        }
        for name in self.options {
            let found = OPTIONS.iter().find(|(syntax, _)| is(syntax, name));
            text += &found.map(|(syntax, about)| entry(syntax, about)).unwrap_or_default();
        }
        text += "\nexamples:\n";
        for example in self.examples {
            text += &format!("  openucl {example}\n");
        }
        text + "\nInput formats, input options and exit codes: openucl --help\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accepted_option_is_explained_and_every_explained_option_accepted() {
        for c in &COMMANDS {
            for name in c.options {
                assert!(OPTIONS.iter().any(|(syntax, _)| is(syntax, name)), "{}: {name}", c.name);
            }
        }
        for (syntax, _) in &OPTIONS[..OPTIONS.len() - 1] {
            let accepted = COMMANDS.iter().any(|c| c.options.iter().any(|name| is(syntax, name)));
            assert!(accepted, "{syntax}");
        }
    }
}
