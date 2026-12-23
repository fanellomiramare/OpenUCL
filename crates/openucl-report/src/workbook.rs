//! A module's results as one Excel workbook: a summary sheet that links to one sheet per
//! result, each laid out as the window shows it (title, trace, key results, sections).

use std::collections::HashSet;
use std::path::Path;

use rust_xlsxwriter::{Color, Format, FormatBorder, Url, Workbook, Worksheet, XlsxError};

use crate::Report;
use crate::sheet::{Sheet, Tone};

/// One result: a series, or the reason why it has none.
pub struct Entry<'a> {
    /// As in the window's index, such as "Zn · Alluvial Fan".
    pub name: &'a str,
    pub outcome: Result<&'a Report, &'a str>,
}

/// The colours mean what they mean in the window.
pub const BLUE: u32 = 0x0B57D0;
pub const PALE_BLUE: u32 = 0xE8F0FE;
pub const RED: u32 = 0xB3261E;
pub const PALE_RED: u32 = 0xFCE8E6;
pub const GREEN: u32 = 0x1E7B34;
pub const PALE_GREEN: u32 = 0xE6F4EA;
pub const AMBER: u32 = 0x8A5A00;
pub const PALE_AMBER: u32 = 0xFEF3D9;
const GRAY: u32 = 0x5F6368;

struct Styles {
    title: Format,
    bold: Format,
    head: Format,
    gray: Format,
    note: Format,
    value: Format,
    suggested: Format,
    suggested_value: Format,
    failed: Format,
    failed_value: Format,
    passed: Format,
    passed_value: Format,
    notice: Format,
    notice_value: Format,
    pass: Format,
    fail: Format,
    link: Format,
}

impl Styles {
    fn new() -> Self {
        let blue = |f: Format| f.set_font_color(Color::RGB(BLUE)).set_background_color(Color::RGB(PALE_BLUE));
        let red = |f: Format| f.set_font_color(Color::RGB(RED)).set_background_color(Color::RGB(PALE_RED));
        let amber =
            |f: Format| f.set_font_color(Color::RGB(AMBER)).set_background_color(Color::RGB(PALE_AMBER));
        let green =
            |f: Format| f.set_font_color(Color::RGB(GREEN)).set_background_color(Color::RGB(PALE_GREEN));
        Self {
            title: Format::new().set_bold().set_font_size(14),
            bold: Format::new().set_bold(),
            head: Format::new().set_bold().set_border_bottom(FormatBorder::Thin),
            gray: Format::new().set_font_color(Color::RGB(GRAY)),
            note: Format::new().set_italic().set_font_color(Color::RGB(GRAY)),
            value: Format::new().set_bold().set_font_size(12).set_align(rust_xlsxwriter::FormatAlign::Left),
            suggested: blue(Format::new()),
            suggested_value: blue(Format::new().set_bold().set_font_size(12))
                .set_align(rust_xlsxwriter::FormatAlign::Left),
            failed: red(Format::new()),
            failed_value: red(Format::new().set_bold().set_font_size(12))
                .set_align(rust_xlsxwriter::FormatAlign::Left),
            notice: amber(Format::new()),
            notice_value: amber(Format::new().set_bold().set_font_size(12))
                .set_align(rust_xlsxwriter::FormatAlign::Left),
            passed: green(Format::new()),
            passed_value: green(Format::new().set_bold().set_font_size(12))
                .set_align(rust_xlsxwriter::FormatAlign::Left),
            pass: Format::new().set_font_color(Color::RGB(GREEN)),
            fail: Format::new().set_font_color(Color::RGB(RED)),
            link: Format::new()
                .set_font_color(Color::RGB(BLUE))
                .set_underline(rust_xlsxwriter::FormatUnderline::Single),
        }
    }
}

/// The columns of a summary whose cells are names, even when they look like numbers: "001" is not 1,
/// nor is the well "1.10" the well "1.1".
pub(crate) fn holds_names(column: &str) -> bool {
    ["point", "parameter", "comparison"].contains(&column)
}

/// `summary_header` names the cells of each report, as in the command line's summaries.
pub fn write(
    path: &Path,
    title: &str,
    info: &[(&str, String)],
    summary_header: &[&str],
    entries: &[Entry],
) -> Result<(), XlsxError> {
    let styles = Styles::new();
    let mut workbook = Workbook::new();
    let mut used = HashSet::from(["summary".to_string()]);
    let names: Vec<String> = entries.iter().map(|e| sheet_name(e.name, &mut used)).collect();

    let summary = workbook.add_worksheet().set_name("Summary")?;
    summary.write_with_format(0, 0, title, &styles.title)?;
    let mut row = 1;
    for (key, value) in info {
        summary.write_with_format(row, 0, *key, &styles.bold)?.write(row, 1, value)?;
        row += 1;
    }
    row += 1;
    let columns = ["result"].iter().chain(summary_header).chain(&["warnings or problem"]);
    for (column, name) in (0u16..).zip(columns) {
        summary.write_with_format(row, column, *name, &styles.head)?;
    }
    summary.set_freeze_panes(row + 1, 1)?;
    for (entry, name) in entries.iter().zip(&names) {
        row += 1;
        let url = Url::new(format!("internal:'{}'!A1", name.replace('\'', "''"))).set_text(entry.name);
        summary.write_url_with_format(row, 0, url, &styles.link)?;
        let last = summary_header.len() as u16 + 1;
        match entry.outcome {
            Ok(report) => {
                for ((column, name), cell) in (1u16..last).zip(summary_header).zip(&report.cells) {
                    write_cell(summary, row, column, cell, holds_names(name), None)?;
                }
                summary.write(row, last, report.warnings.join("; "))?;
            }
            Err(problem) => {
                summary.write_with_format(row, last, problem, &styles.fail)?;
            }
        }
    }
    summary.autofit();
    // The trace values (a long path) spill over the empty cells on their right.
    summary.set_column_width(1, 16)?;

    for (entry, name) in entries.iter().zip(&names) {
        let worksheet = workbook.add_worksheet().set_name(name)?;
        worksheet.set_column_width(0, 36)?.set_column_width(1, 34)?.set_column_width(2, 24)?;
        worksheet.set_column_width(3, 30)?;
        match entry.outcome {
            Ok(report) => write_sheet(worksheet, &report.sheet, &styles)?,
            Err(problem) => {
                worksheet.write_with_format(0, 0, entry.name, &styles.title)?;
                worksheet.write_with_format(2, 0, format!("No result: {problem}"), &styles.fail)?;
            }
        }
    }
    workbook.save(path)
}

/// The sheet in the order of the window: title, trace, key results and why, sections.
fn write_sheet(worksheet: &mut Worksheet, sheet: &Sheet, styles: &Styles) -> Result<(), XlsxError> {
    worksheet.write_with_format(0, 0, &sheet.title, &styles.title)?;
    let mut row = 1;
    for (key, value) in &sheet.header {
        worksheet.write_with_format(row, 0, *key, &styles.gray)?.write(row, 1, value)?;
        row += 1;
    }
    if !sheet.key.is_empty() {
        row += 1;
        worksheet.write_with_format(row, 0, "Key results", &styles.bold)?;
        for (column, fact) in (0u16..).zip(&sheet.key) {
            let (label, value) = match fact.tone {
                Tone::Suggested => (&styles.suggested, &styles.suggested_value),
                Tone::Failed => (&styles.failed, &styles.failed_value),
                Tone::Passed => (&styles.passed, &styles.passed_value),
                Tone::Notice => (&styles.notice, &styles.notice_value),
                Tone::Plain => (&styles.gray, &styles.value),
            };
            worksheet.write_with_format(row + 1, column, &fact.label, label)?;
            write_cell(worksheet, row + 2, column, &fact.value, false, Some(value))?;
            worksheet.write_with_format(row + 3, column, &fact.detail, label)?;
        }
        row += 4;
        if let Some(warning) = &sheet.warning {
            worksheet.write_with_format(row, 0, "Warning", &styles.fail)?.write_with_format(
                row,
                1,
                warning,
                &styles.fail,
            )?;
            row += 1;
        }
        if let Some(notice) = &sheet.notice {
            worksheet.write_with_format(row, 0, "Parity", &styles.notice)?.write_with_format(
                row,
                1,
                notice,
                &styles.notice,
            )?;
            row += 1;
        }
        if let Some(why) = &sheet.why {
            worksheet.write_with_format(row, 0, "Why", &styles.gray)?.write(row, 1, why)?;
            row += 1;
        }
    }
    for section in &sheet.sections {
        row += 1;
        worksheet.write_with_format(row, 0, capitalized(&section.name), &styles.bold)?;
        let first = row + 1;
        for (column, name) in (0u16..).zip(&section.columns) {
            worksheet.write_with_format(row + 1, column, *name, &styles.head)?;
        }
        row += 1;
        for line in &section.rows {
            row += 1;
            for (column, cell) in (0u16..).zip(&line.cells) {
                let style = match cell.as_str() {
                    _ if line.highlighted => Some(&styles.suggested),
                    "pass" => Some(&styles.pass),
                    "fail" => Some(&styles.fail),
                    _ => None,
                };
                // The first column names the row.
                write_cell(worksheet, row, column, cell, column == 0, style)?;
            }
        }
        for note in &section.notes {
            row += 1;
            worksheet.write_with_format(row, 0, format!("Note: {note}"), &styles.note)?;
        }
        // Excel's +/- folds the section, as the window does.
        if row > first {
            worksheet.group_rows(first, row)?;
        }
    }
    Ok(())
}

/// A number stays a number, at full precision, unless the column holds names.
fn write_cell(
    worksheet: &mut Worksheet,
    row: u32,
    column: u16,
    cell: &str,
    text: bool,
    style: Option<&Format>,
) -> Result<(), XlsxError> {
    let number = cell.parse::<f64>().ok().filter(|v| !text && v.is_finite());
    match (number, style) {
        (Some(v), Some(style)) => worksheet.write_number_with_format(row, column, v, style).map(|_| ()),
        (Some(v), None) => worksheet.write_number(row, column, v).map(|_| ()),
        (None, Some(style)) => worksheet.write_string_with_format(row, column, cell, style).map(|_| ()),
        (None, None) => worksheet.write_string(row, column, cell).map(|_| ()),
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Excel's rules: at most 31 characters, none of []:*?/\, unique whatever the case.
pub fn sheet_name(name: &str, used: &mut HashSet<String>) -> String {
    let clean: String =
        name.chars().map(|c| if "[]:*?/\\".contains(c) { '_' } else { c }).collect::<String>();
    let clean = clean.trim_matches('\'').trim();
    let clean = if clean.is_empty() { "Result" } else { clean };
    let cut = |text: &str, room: usize| text.chars().take(room).collect::<String>();
    let mut candidate = cut(clean, 31);
    let mut copy = 1;
    while !used.insert(candidate.to_lowercase()) {
        copy += 1;
        let suffix = format!(" ({copy})");
        candidate = cut(clean, 31 - suffix.chars().count()) + &suffix;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names_follow_the_rules_of_excel() {
        let mut used = HashSet::from(["summary".to_string()]);
        assert_eq!(sheet_name("Zn · Alluvial Fan", &mut used), "Zn · Alluvial Fan");
        assert_eq!(sheet_name("zn · alluvial fan", &mut used), "zn · alluvial fan (2)");
        assert_eq!(sheet_name("Summary", &mut used), "Summary (2)");
        assert_eq!(sheet_name("a/b [c]", &mut used), "a_b _c_");
        let long = "Benzo(a)pyrene (w/o) · Basin Trough North";
        let first = sheet_name(long, &mut used);
        let second = sheet_name(long, &mut used);
        assert_eq!(first.chars().count(), 31);
        assert!(second.ends_with(" (2)") && second.chars().count() == 31);
    }
}
