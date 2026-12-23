//! Numbers, commas, quotes and encodings of the text files and of the clipboard.

use std::borrow::Cow;

use crate::Cell;

/// What the comma of "1,234" is: the numbers beside it tell, never the cell alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Commas {
    Decimal,
    Thousands,
    Unknown,
}

/// What the comma of one number can be.
#[derive(PartialEq)]
enum Shape {
    NoComma,
    /// "2.5"
    Point,
    /// "2,5", "0,125"
    Decimal,
    /// "1,234,567", "1,234.5"
    Thousands,
    /// "1,234"
    Either,
}

fn shape(number: &str) -> Shape {
    let digits = number.trim().trim_start_matches(['+', '-']);
    let Some((first, rest)) = digits.split_once(',') else {
        let point = digits.contains('.') && digits.parse::<f64>().is_ok();
        return if point { Shape::Point } else { Shape::NoComma };
    };
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let (groups, decimals) = rest.split_once('.').map_or((rest, None), |(g, d)| (g, Some(d)));
    let grouped = (1..=3).contains(&first.len())
        && !first.starts_with('0')
        && all_digits(first)
        && groups.split(',').all(|g| g.len() == 3 && all_digits(g))
        && decimals.is_none_or(all_digits);
    match (grouped, groups.contains(',') || decimals.is_some()) {
        (true, true) => Shape::Thousands,
        (true, false) => Shape::Either,
        (false, _) => Shape::Decimal,
    }
}

/// Whether the number is like "1,234": 1.234 or 1234. A "<" before it does not count.
pub(crate) fn is_ambiguous(text: &str) -> bool {
    let text = text.trim();
    shape(text.strip_prefix('<').unwrap_or(text)) == Shape::Either
}

impl Commas {
    /// As the other numbers say; `hint` when none of them does.
    pub(crate) fn of<'a>(numbers: impl Iterator<Item = &'a str>, hint: Commas) -> Commas {
        let (mut decimal, mut thousands, mut point) = (false, false, false);
        for number in numbers {
            let number = number.trim();
            let number = number.strip_prefix('<').unwrap_or(number);
            match shape(number) {
                Shape::Decimal => decimal |= parse_number(number).is_some(),
                Shape::Thousands => thousands = true,
                Shape::Point => point = true,
                Shape::NoComma | Shape::Either => {}
            }
        }
        match (decimal, thousands) {
            (true, true) => Commas::Unknown,
            (true, false) => Commas::Decimal,
            (false, true) => Commas::Thousands,
            (false, false) if !point => hint,
            // A point for the decimals leaves the comma to the thousands.
            _ if hint == Commas::Decimal => Commas::Unknown,
            _ => Commas::Thousands,
        }
    }

    /// A finite number, and its text with the point for the decimals and no thousands. "NaN",
    /// "Infinity" and overflowing tokens such as "1e999" are not numbers, nor is an ambiguous
    /// "1,234" when the comma is unknown.
    pub(crate) fn read(self, token: &str) -> Option<(f64, Cow<'_, str>)> {
        let token = token.trim();
        let plain = match (shape(token), self) {
            (Shape::NoComma | Shape::Point, _) => Cow::Borrowed(token),
            (Shape::Decimal, _) | (Shape::Either, Commas::Decimal) => token.replace(',', ".").into(),
            (Shape::Thousands, _) | (Shape::Either, Commas::Thousands) => token.replace(',', "").into(),
            (Shape::Either, Commas::Unknown) => return None,
        };
        let value = plain.parse().ok().filter(|v: &f64| v.is_finite())?;
        Some((value, plain))
    }
}

/// The number of a text by itself.
pub(crate) fn parse_number(token: &str) -> Option<f64> {
    Commas::Unknown.read(token).map(|(value, _)| value)
}

/// What the commas of a column are; unknown when no number of it needs to know.
pub(crate) fn column_commas<'a>(texts: impl Iterator<Item = &'a str> + Clone, hint: Commas) -> Commas {
    if texts.clone().any(is_ambiguous) { Commas::of(texts, hint) } else { Commas::Unknown }
}

/// The cells of rows of texts, each column on its own; the first `names` columns stay as written.
pub(crate) fn cells(rows: &[Vec<String>], hint: Commas, names: usize) -> Vec<Vec<Cell>> {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let column = |c: usize| rows.iter().filter_map(move |row| row.get(c)).map(String::as_str);
    let commas: Vec<Commas> = (0..width).map(|c| column_commas(column(c), hint)).collect();
    let cell = |(c, text): (usize, &String)| match text.trim() {
        name if c < names && !name.is_empty() => Cell::Text(name.to_string()),
        text => Cell::read(text, commas[c]),
    };
    rows.iter().map(|row| row.iter().enumerate().map(cell).collect()).collect()
}

/// The text of a file: UTF-8 or UTF-16 as the byte order mark says, UTF-8 without one, and
/// Windows-1252, as Excel saves a plain CSV, when it is not UTF-8.
pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let (text, _, broken) = encoding_rs::UTF_8.decode(bytes);
    if broken && encoding_rs::Encoding::for_bom(bytes).is_none() {
        return encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0;
    }
    text
}

/// The records of a text and the line where each starts, from 1. A field between quotes may hold
/// the separator and line ends, and `""` in it is a quote; a quote inside a field, or one that
/// never closes, is a character.
pub fn records(text: &str, separator: char) -> Vec<(usize, Vec<String>)> {
    let mut out = vec![(1, vec![String::new()])];
    // Where the open quote is, and what was read before it.
    let mut open: Option<(usize, usize, usize)> = None;
    let mut line = 1;
    let mut literal = usize::MAX;
    let mut at = 0;
    loop {
        let Some(c) = text[at..].chars().next() else {
            let Some((quote, fields, opened)) = open.take() else { break };
            // The quote never closes: again from there, as a character.
            let record = &mut out.last_mut().expect("never empty").1;
            record.truncate(fields);
            record.last_mut().expect("never empty").clear();
            (at, literal, line) = (quote, quote, opened);
            continue;
        };
        let next = at + c.len_utf8();
        let record = &mut out.last_mut().expect("never empty").1;
        let fields = record.len();
        let field = record.last_mut().expect("never empty");
        match c {
            '"' if open.is_some() && text[next..].starts_with('"') => {
                field.push('"');
                at = next + 1;
                continue;
            }
            '"' if open.is_some() => open = None,
            '"' if at != literal && field.trim().is_empty() => {
                field.clear();
                open = Some((at, fields, line));
            }
            '\r' if text[next..].starts_with('\n') => {}
            '\n' => {
                line += 1;
                if open.is_some() { field.push(c) } else { out.push((line, vec![String::new()])) }
            }
            _ if c == separator && open.is_none() => record.push(String::new()),
            _ => field.push(c),
        }
        at = next;
    }
    out
}

/// The fields of one line.
pub(crate) fn split_line(line: &str, separator: char) -> Vec<String> {
    records(line, separator).swap_remove(0).1
}

/// The separator among ';', ',' and tab that gives the most fields, ';' on ties. '|' is
/// left out: it is the recommended separator of packed values.
pub(crate) fn detect_separator(line: &str) -> char {
    [',', '\t']
        .into_iter()
        .fold(';', |best, c| if split_line(line, c).len() > split_line(line, best).len() { c } else { best })
}
