//! A result sheet: sections of aligned tables with notes.

#[derive(Debug, Clone)]
pub struct Sheet {
    pub title: String,
    pub header: Vec<(&'static str, String)>,
    /// The few results read first: shown above the sections in every output.
    pub key: Vec<Fact>,
    /// Why the suggested result is the one suggested.
    pub why: Option<String>,
    /// A caution about the results above, in words, such as data that do not fit the model.
    pub warning: Option<String>,
    /// What to know when a less exact method would conclude otherwise.
    pub notice: Option<String>,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone)]
pub struct Fact {
    pub label: String,
    pub value: String,
    pub detail: String,
    pub tone: Tone,
}

/// How a key result is shown: blue when suggested, red when a check failed or a limit is
/// exceeded, green when a value is shown to be below its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Plain,
    Suggested,
    Failed,
    Passed,
    /// In amber: a result to look at.
    Notice,
}

impl Fact {
    pub fn new(
        label: impl Into<String>,
        value: impl Into<String>,
        detail: impl Into<String>,
        tone: Tone,
    ) -> Self {
        Self { label: label.into(), value: value.into(), detail: detail.into(), tone }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub name: String,
    pub columns: Vec<&'static str>,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub cells: Vec<String>,
    /// The recommended result.
    pub highlighted: bool,
}

const WIDTH: usize = 100;

impl Sheet {
    /// `title` follows the name and version of the program; what the references are to, and the time, close the header.
    pub fn new(title: &str, mut header: Vec<(&'static str, String)>) -> Self {
        let guide = format!("equations and sections of the OpenUCL Technical Guide {}", crate::VERSION);
        header.push(("references", guide));
        header.push(("generated", crate::utc_now()));
        let title = format!("OpenUCL {} - {title}", crate::VERSION);
        Self { title, header, key: Vec::new(), why: None, warning: None, notice: None, sections: Vec::new() }
    }

    pub fn section(&mut self, name: impl Into<String>, columns: &[&'static str]) -> &mut Section {
        self.sections.push(Section { name: name.into(), columns: columns.to_vec(), ..Section::default() });
        self.sections.last_mut().expect("just added")
    }

    /// Fixed-width text.
    pub fn render_text(&self) -> String {
        let line = |c: &str| c.repeat(WIDTH);
        let mut out = vec![line("="), format!(" {}", self.title), line("-")];
        out.extend(self.header.iter().map(|(key, value)| format!(" {key:<12}: {value}")));
        out.push(line("-"));
        if !self.key.is_empty() {
            out.push(" KEY RESULTS".into());
            for fact in &self.key {
                let marker = match fact.tone {
                    Tone::Plain => "   ",
                    Tone::Suggested => " > ",
                    Tone::Failed => " ! ",
                    Tone::Passed => " + ",
                    Tone::Notice => " * ",
                };
                let detail =
                    if fact.detail.is_empty() { String::new() } else { format!(" ({})", fact.detail) };
                out.push(format!("{marker}{}: {}{detail}", fact.label, fact.value));
            }
            out.extend(self.warning.iter().map(|warning| format!("   warning: {warning}")));
            out.extend(self.notice.iter().map(|notice| format!("   note: {notice}")));
            out.extend(self.why.iter().map(|why| format!("   why: {why}")));
            out.push(line("-"));
        }
        for section in &self.sections {
            out.push(format!(" {}", section.name.to_uppercase()));
            section.render_table(&mut out);
            out.extend(section.notes.iter().map(|n| format!("   note: {n}")));
            out.push(line("-"));
        }
        out.join("\n") + "\n"
    }
}

impl Section {
    pub fn row<const N: usize>(&mut self, cells: [&str; N]) {
        self.row_if_suggested(false, cells);
    }

    pub fn row_if_suggested<const N: usize>(&mut self, suggested: bool, cells: [&str; N]) {
        self.rows.push(Row { cells: cells.map(String::from).to_vec(), highlighted: suggested });
    }

    pub fn note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    fn render_table(&self, out: &mut Vec<String>) {
        if self.columns.is_empty() {
            return;
        }
        let width = |(i, name): (usize, &&str)| {
            let cells = self.rows.iter().map(|r| r.cells[i].chars().count());
            cells.max().unwrap_or(0).max(name.chars().count())
        };
        let widths: Vec<usize> = self.columns.iter().enumerate().map(width).collect();
        let layout = |cells: &mut dyn Iterator<Item = &str>| {
            let padded: Vec<String> = cells.zip(&widths).map(|(c, width)| format!("{c:<width$}")).collect();
            padded.join(" ").trim_end().to_string()
        };
        out.push(format!("   {}", layout(&mut self.columns.iter().copied())));
        out.push(format!("   {}", "-".repeat(WIDTH - 6)));
        for row in &self.rows {
            let marker = if row.highlighted { " > " } else { "   " };
            out.push(format!("{marker}{}", layout(&mut row.cells.iter().map(String::as_str))));
        }
    }
}
