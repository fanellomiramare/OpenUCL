//! Command line options and the input they describe.

use std::ops::RangeBounds;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use openucl_data::packed::{self, PackedOptions};
use openucl_data::{Selection, Series, Table, TableOptions};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const FLAGS: [&str; 6] = ["--no-header", "--long", "--bundle", "--lower", "--lognormal", "--gamma"];
/// Accepted by every command.
const INPUT: [&str; 10] = [
    "--col-sep",
    "--value-sep",
    "--no-header",
    "--long",
    "--value-col",
    "--group-col",
    "--nd-flag-col",
    "--nd-flag-value",
    "--dl-col",
    "--time-col",
];

pub struct Options {
    pub files: Vec<PathBuf>,
    given: Vec<(String, String)>,
}

impl Options {
    /// `accepted`: the options of the command, besides those of the input.
    pub fn parse(args: &[String], accepted: &[&str]) -> Result<Self> {
        let mut options = Self { files: Vec::new(), given: Vec::new() };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let name = if arg == "-o" { "--out" } else { arg.as_str() };
            if !name.starts_with("--") {
                options.files.push(arg.into());
                continue;
            }
            if !INPUT.contains(&name) && !accepted.contains(&name) {
                return Err(format!("unexpected option '{arg}' (see openucl --help)").into());
            }
            let value = if FLAGS.contains(&name) {
                String::new()
            } else {
                args.next().ok_or_else(|| format!("{arg} needs a value"))?.clone()
            };
            options.given.push((name.to_string(), value));
        }
        if options.files.is_empty() {
            return Err("no input file given".into());
        }
        for dependent in ["--nd-flag-value", "--dl-col"] {
            if options.has(dependent) && !options.has("--nd-flag-col") {
                return Err(format!("{dependent} requires --nd-flag-col").into());
            }
        }
        if options.has("--bundle") && !options.has("--out") {
            return Err("--bundle requires --out".into());
        }
        Ok(options)
    }

    /// The input of the commands that take one file.
    pub fn file(&self) -> Result<&Path> {
        match self.files.as_slice() {
            [file] => Ok(file),
            files => Err(format!("unexpected argument '{}'", files[1].display()).into()),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| n == name)
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.given.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.all(name).pop()
    }

    pub fn number<T: FromStr + PartialOrd>(
        &self,
        name: &str,
        range: impl RangeBounds<T>,
        expected: &str,
    ) -> Result<Option<T>> {
        let Some(text) = self.text(name) else { return Ok(None) };
        match text.parse().ok().filter(|v| range.contains(v)) {
            Some(value) => Ok(Some(value)),
            None => Err(format!("{name} must be {expected}, got '{text}'").into()),
        }
    }

    fn separator(&self, name: &str) -> Result<Option<char>> {
        let Some(text) = self.text(name) else { return Ok(None) };
        let mut chars = text.chars();
        match (text.as_str(), chars.next(), chars.next()) {
            ("\\t" | "tab", ..) => Ok(Some('\t')),
            (_, Some(c), None) => Ok(Some(c)),
            _ => Err(format!("{name} must be a single character, got '{text}'").into()),
        }
    }

    pub fn table(&self, file: &Path) -> Result<Table> {
        let options =
            TableOptions { separator: self.separator("--col-sep")?, has_header: !self.has("--no-header") };
        Ok(Table::read(file, &options)?)
    }

    /// Every series of `file`; an unreadable row stops the command before any result.
    pub fn series(&self, file: &Path) -> Result<Vec<Series>> {
        let extension = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let long = ["xls", "xlsx", "xlsm"].contains(&extension.as_str())
            || ["--long", "--value-col", "--group-col", "--nd-flag-col"].iter().any(|o| self.has(o));
        if !long {
            let options = PackedOptions {
                separator: self.separator("--col-sep")?,
                value_separator: self.separator("--value-sep")?,
                has_header: !self.has("--no-header"),
            };
            return Ok(packed::read(file, options)?.collect::<std::result::Result<_, _>>()?);
        }
        let table = self.table(file)?;
        let mut selection = Selection {
            value_columns: self.all("--value-col"),
            group_column: self.text("--group-col"),
            nd_flag_columns: self.all("--nd-flag-col"),
            nd_flag_value: self.text("--nd-flag-value"),
            detection_limit_column: self.text("--dl-col"),
            time_column: self.text("--time-col"),
        };
        if selection.value_columns.is_empty() {
            if selection.nd_flag_columns.len() > 1 {
                return Err("several --nd-flag-col need as many --value-col, in the same order".into());
            }
            let others = [&selection.group_column, &selection.detection_limit_column, &selection.time_column];
            let others = others.into_iter().flatten();
            let others: Vec<&str> = others.chain(&selection.nd_flag_columns).map(String::as_str).collect();
            selection.value_columns = table.numeric_columns(&others);
        }
        if selection.value_columns.is_empty() {
            return Err("no numeric value column found; use --value-col to select one".into());
        }
        let flags = &selection.nd_flag_columns;
        for (i, variable) in selection.value_columns.iter().enumerate() {
            let used = flags.get(i).or(flags.first()).map_or("", |f| f.trim());
            let status = table.status_column(variable).filter(|s| !s.eq_ignore_ascii_case(used));
            if let Some(status) = status {
                eprintln!(
                    "warning: {variable}: column {status} marks nondetects but is not used, so they count as \
                     detected values; to use it: --value-col \"{variable}\" --nd-flag-col \"{status}\""
                );
            }
        }
        Ok(table.series(&selection)?)
    }
}
