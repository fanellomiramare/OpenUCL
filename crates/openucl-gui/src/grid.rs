//! The grid of a data document: what the check of the data found, the cells with their
//! selection, and the changes, typed in place. Changes go through [`Document::change`], so
//! that every one can be undone.

use std::ops::Range;
use std::sync::OnceLock;

use eframe::egui::*;
use egui_extras::{Column, TableBuilder};
use openucl_data::{Cell, Table};

use crate::analysis::{DataCheck, Mark};
use crate::document::{Content, Document, display};
use crate::{amber, blue, green, pale_amber, pale_blue, red, shade, size};

/// Always shown, so that a small table has blank cells around it to type in.
const MIN_ROWS: usize = 20;
const MIN_COLUMNS: usize = 8;

/// What the grid does to the data; from the keyboard, the Edit menu or a right click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    CopyWithNames,
    Paste,
    Clear,
    Rename,
    InsertRow,
    InsertColumn,
    DeleteRows,
    DeleteColumns,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Whole {
    #[default]
    Cells,
    /// Selected by the row numbers.
    Rows,
    /// Selected by the column names.
    Columns,
}

/// The cell, or the name of a column, being typed.
struct Editing {
    /// None: the name of the column.
    row: Option<usize>,
    column: usize,
    text: String,
    id: Id,
    /// The text field has the keyboard.
    started: bool,
}

/// The selection and the cell being typed; (row, column), also beyond the end of the data.
#[derive(Default)]
pub struct GridState {
    /// Where the selection starts: the outlined cell, the one that typing changes.
    anchor: (usize, usize),
    /// Where it ends.
    cursor: (usize, usize),
    whole: Whole,
    editing: Option<Editing>,
    /// Why the last change was refused.
    problem: Option<String>,
    dragging: bool,
    /// Bring the cursor into view.
    scroll: bool,
}

/// Rows and columns shown: one more than the data, to type in.
fn extent(table: &Table) -> (usize, usize) {
    ((table.rows.len() + 1).max(MIN_ROWS), (table.columns.len() + 1).max(MIN_COLUMNS))
}

impl GridState {
    fn select(&mut self, from: (usize, usize), to: (usize, usize), whole: Whole) {
        (self.anchor, self.cursor, self.whole) = (from, to, whole);
        self.scroll = true;
    }

    /// The selected rows and columns, also beyond the end of the data.
    fn area(&self, table: &Table) -> (Range<usize>, Range<usize>) {
        let span = |a: usize, b: usize| a.min(b)..a.max(b) + 1;
        let rows = span(self.anchor.0, self.cursor.0);
        let columns = span(self.anchor.1, self.cursor.1);
        match self.whole {
            Whole::Cells => (rows, columns),
            Whole::Rows => (rows, 0..extent(table).1),
            Whole::Columns => (0..extent(table).0, columns),
        }
    }

    /// The selected part of the data.
    fn data(&self, table: &Table) -> (Range<usize>, Range<usize>) {
        let (rows, columns) = self.area(table);
        let clip = |r: Range<usize>, end: usize| r.start.min(end)..r.end.min(end);
        (clip(rows, table.rows.len()), clip(columns, table.columns.len()))
    }

    fn edit(&mut self, row: Option<usize>, column: usize, text: String, ctx: &Context) {
        let id = Id::unique(("grid edit", row, column, ctx.cumulative_pass_nr()));
        self.editing = Some(Editing { row, column, text, id, started: false });
        self.problem = None;
        self.scroll = true;
    }

    fn step(&mut self, (rows, columns): (usize, usize), down: isize, right: isize, extend: bool) {
        let go = |at: usize, by: isize, end: usize| at.saturating_add_signed(by).min(end - 1);
        let from = if extend { self.cursor } else { self.anchor };
        let to = (go(from.0, down, rows), go(from.1, right, columns));
        self.select(if extend { self.anchor } else { to }, to, Whole::Cells);
    }
}

/// The text of the cell or name before typing.
fn present(table: &Table, row: Option<usize>, column: usize) -> String {
    match row {
        None => table.columns.get(column).cloned().unwrap_or_default(),
        Some(row) => table.rows.get(row).and_then(|r| r.get(column)).map(display).unwrap_or_default(),
    }
}

impl Document {
    /// Writes what is being typed, if anything. Returns what to log.
    pub fn settle(&mut self) -> Option<String> {
        let Editing { row, column, text, .. } = self.grid.editing.take()?;
        let before = present(self.table()?, row, column);
        if text.trim() == before.trim() {
            return None;
        }
        let Some(row) = row else {
            let renamed = self.change(|table| {
                table.grow(0, column + 1);
                table.rename(column, &text).map_err(|e| e.0)
            });
            let text = text.trim();
            let and = |status: String| format!(", and its status column {status}");
            return match renamed {
                Ok(status) if before.is_empty() => {
                    Some(format!("Column {text} added{}", status.map(and).unwrap_or_default()))
                }
                Ok(status) => {
                    Some(format!("Column {before} renamed {text}{}", status.map(and).unwrap_or_default()))
                }
                Err(problem) => {
                    self.grid.problem = Some(format!("{problem} The name stays {before}."));
                    None
                }
            };
        };
        let _ = self.change(|table| {
            table.set(row, column, &text);
            Ok(())
        });
        None
    }

    /// Runs a command on the selection. Returns what to log.
    pub fn run(&mut self, command: Command, ctx: &Context) -> Option<String> {
        let settled = self.settle();
        self.grid.problem = None;
        let table = self.table()?;
        let (rows, columns) = self.grid.data(table);
        let start = (rows.start, columns.start);
        let mut done = None;
        match command {
            Command::Undo => {
                self.undo();
            }
            Command::Redo => {
                self.redo();
            }
            Command::Copy | Command::CopyWithNames => {
                copy(table, rows, columns, command == Command::CopyWithNames || self.names_selected(), ctx);
            }
            Command::Cut => {
                copy(table, rows, columns, self.names_selected(), ctx);
                return self.run(Command::Clear, ctx).or(settled);
            }
            // The text arrives as an event, taken by `show`.
            Command::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::Clear if self.grid.whole == Whole::Rows => return self.run(Command::DeleteRows, ctx),
            Command::Clear if self.grid.whole == Whole::Columns => {
                return self.run(Command::DeleteColumns, ctx);
            }
            Command::Clear => {
                let _ = self.change(|table| {
                    rows.for_each(|r| columns.clone().for_each(|c| table.set(r, c, "")));
                    Ok(())
                });
            }
            Command::Rename => {
                let column = self.grid.anchor.1;
                let text = present(table, None, column);
                self.grid.select((0, column), (0, column), Whole::Columns);
                self.grid.edit(None, column, text, ctx);
            }
            Command::InsertRow => {
                let _ = self.change(|table| {
                    table.insert_row(start.0);
                    Ok(())
                });
                self.grid.select((start.0, 0), (start.0, 0), Whole::Rows);
            }
            Command::InsertColumn => {
                let _ = self.change(|table| {
                    table.insert_column(start.1);
                    Ok(())
                });
                self.grid.select((0, start.1), (0, start.1), Whole::Columns);
                let text = present(self.table()?, None, start.1);
                self.grid.edit(None, start.1, text, ctx);
            }
            Command::DeleteRows if !rows.is_empty() => {
                done = Some(match rows.len() {
                    1 => format!("Row {} deleted", rows.start + 1),
                    n => format!("{n} rows deleted, {} to {}", rows.start + 1, rows.end),
                });
                let _ = self.change(|table| {
                    table.remove_rows(rows);
                    Ok(())
                });
                self.grid.select(start, start, Whole::Cells);
            }
            Command::DeleteColumns if !columns.is_empty() => {
                done = Some(format!("Deleted: {}", table.columns[columns.clone()].join(", ")));
                let _ = self.change(|table| {
                    table.remove_columns(columns);
                    Ok(())
                });
                self.grid.select(start, start, Whole::Cells);
            }
            Command::DeleteRows | Command::DeleteColumns => {}
        }
        done.map(|d| format!("{}: {d}", self.name)).or(settled)
    }

    fn names_selected(&self) -> bool {
        self.grid.whole == Whole::Columns
    }

    /// Writes the text of the clipboard at the selection. Returns what to log.
    fn paste(&mut self, text: &str, ctx: &Context) -> Option<String> {
        let table = self.table()?;
        let mut block = clipboard_cells(text);
        let (rows, columns) = self.grid.area(table);
        let (row, column) = (rows.start, columns.start);
        // New columns, or whole ones, take their names from the first line when it holds names.
        let takes_names = self.names_selected() || (row == 0 && column >= table.columns.len());
        let named = match copied(ctx).filter(|(copied, _)| copied.trim_end() == lines(text).trim_end()) {
            Some((_, named)) => named,
            None => takes_names && starts_with_names(&block),
        };
        let names = (named && !block.is_empty()).then(|| block.remove(0)).filter(|_| takes_names);
        // One value fills the whole selection, as in a spreadsheet.
        if names.is_none() && block.len() == 1 && block[0].len() == 1 {
            let (rows, columns) = match self.grid.whole {
                Whole::Cells => (rows, columns),
                _ => self.grid.data(table),
            };
            block = vec![vec![block[0][0].clone(); columns.len()]; rows.len()];
        }
        let size = (block.len(), block.iter().chain(&names).map(Vec::len).max().unwrap_or(0));
        if size.1 == 0 {
            return None;
        }
        let _ = self.change(|table| {
            table.paste(row, column, &block, names.as_deref());
            Ok(())
        });
        self.grid.problem = None;
        self.grid.select((row, column), (row + size.0.max(1) - 1, column + size.1 - 1), Whole::Cells);
        // The first cell stays in view.
        self.grid.scroll = false;
        let of = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let mut text = format!("{}: pasted {} × {}", self.name, of(size.0, "row"), of(size.1, "column"));
        if let Some(names) = names {
            text += &format!("; the first line gave the names: {}", names.join(", "));
        }
        Some(text)
    }

    /// Selects the last columns, just added.
    pub fn select_last_columns(&mut self, count: usize) {
        let Some(end) = self.table().map(|t| t.columns.len()) else { return };
        self.grid.select((0, end - count), (0, end - 1), Whole::Columns);
    }
}

/// Whether the first line names the columns: only texts, over a line with a value.
fn starts_with_names(block: &[Vec<String>]) -> bool {
    let value = |t: &String| matches!(Cell::parse(t), Cell::Number(_)) || t.trim().starts_with('<');
    let Some((first, rest)) = block.split_first() else { return false };
    first.iter().all(|t| !t.trim().is_empty() && !value(t)) && rest.iter().flatten().any(value)
}

/// Line ends as the clipboard of any system gives them.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The cells of a tab-separated text, as spreadsheets copy them; a cell with a tab, a line end
/// or a quote is between quotes.
fn clipboard_cells(text: &str) -> Vec<Vec<String>> {
    let text = lines(text);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    let plain = || text.split('\n').map(|l| l.split('\t').map(String::from).collect()).collect();
    let mut rows = vec![vec![String::new()]];
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("never empty");
        let field = row.last_mut().expect("never empty");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            '\t' if !quoted => row.push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            _ => field.push(c),
        }
    }
    // A quote that never closes is only a character.
    if quoted { plain() } else { rows }
}

/// Whether numbers have a decimal comma in the spreadsheets of this computer, which would read
/// "8.5" as a date.
// shortcut: Windows only; elsewhere the point, until someone asks for the comma there.
fn decimal_comma() -> bool {
    static COMMA: OnceLock<bool> = OnceLock::new();
    #[cfg(windows)]
    fn read() -> bool {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut reg = std::process::Command::new("reg");
        reg.args(["query", r"HKCU\Control Panel\International", "/v", "sDecimal"]);
        let answer = reg.creation_flags(CREATE_NO_WINDOW).output();
        answer.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim_end().ends_with(','))
    }
    #[cfg(not(windows))]
    fn read() -> bool {
        false
    }
    *COMMA.get_or_init(read)
}

fn clipboard_text(
    table: &Table,
    rows: Range<usize>,
    columns: Range<usize>,
    names: bool,
    comma: bool,
) -> String {
    let quote = |text: String| {
        if text.contains(['\t', '\n', '\r']) || text.starts_with('"') {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text
        }
    };
    let cell = |cell: &Cell| match cell {
        Cell::Number(_) if comma => display(cell).replace('.', ","),
        _ => quote(display(cell)),
    };
    let mut out: Vec<String> = Vec::new();
    if names {
        out.push(table.columns[columns.clone()].iter().cloned().map(quote).collect::<Vec<_>>().join("\t"));
    }
    out.extend(
        table.rows[rows]
            .iter()
            .map(|row| row[columns.clone()].iter().map(cell).collect::<Vec<_>>().join("\t")),
    );
    out.join("\n")
}

/// Copies, and remembers whether the first line holds names: a paste of the same text needs
/// not guess.
fn copy(table: &Table, rows: Range<usize>, columns: Range<usize>, names: bool, ctx: &Context) {
    if columns.is_empty() || (rows.is_empty() && !names) {
        return;
    }
    let text = clipboard_text(table, rows, columns, names, decimal_comma());
    ctx.data_mut(|d| d.insert_temp(Id::unique("copied"), (text.clone(), names)));
    ctx.copy_text(text);
}

fn copied(ctx: &Context) -> Option<(String, bool)> {
    ctx.data(|d| d.get_temp(Id::unique("copied")))
}

/// The commands that fit the selection, for the Edit menu and the right click.
pub fn menu(ui: &mut Ui, document: &Document) -> Option<Command> {
    let table = document.table()?;
    menu_for(ui, table, &document.grid, document.can_undo(), document.can_redo())
}

fn menu_for(ui: &mut Ui, table: &Table, state: &GridState, undo: bool, redo: bool) -> Option<Command> {
    let (rows, columns) = state.data(table);
    let some = !columns.is_empty() && (!rows.is_empty() || state.whole == Whole::Columns);
    let inside = state.anchor.1 < table.columns.len();
    let of =
        |n: usize, what: &str| if n > 1 { format!("Delete {n} {what}s") } else { format!("Delete {what}") };
    let mut chosen = None;
    let mut item = |ui: &mut Ui, enabled: bool, text: &str, keys: &str, command: Command| {
        if ui.add_enabled(enabled, Button::new(text).shortcut_text(keys)).clicked() {
            chosen = Some(command);
        }
    };
    item(ui, undo, "Undo", "Ctrl+Z", Command::Undo);
    item(ui, redo, "Redo", "Ctrl+Y", Command::Redo);
    ui.separator();
    item(ui, some, "Cut", "Ctrl+X", Command::Cut);
    item(ui, some, "Copy", "Ctrl+C", Command::Copy);
    item(ui, some, "Copy with column names", "", Command::CopyWithNames);
    item(ui, true, "Paste", "Ctrl+V", Command::Paste);
    if state.whole == Whole::Cells {
        item(ui, some, "Clear", "Delete", Command::Clear);
    }
    ui.separator();
    // Whole rows get no command on columns, and the other way round.
    let (rows_too, columns_too) = (state.whole != Whole::Columns, state.whole != Whole::Rows);
    let key = |whole| if state.whole == whole { "Delete" } else { "" };
    if columns_too {
        item(ui, inside, "Rename column", "", Command::Rename);
    }
    if rows_too {
        item(ui, !rows.is_empty(), "Insert row above", "", Command::InsertRow);
    }
    if columns_too {
        item(ui, inside, "Insert column before", "", Command::InsertColumn);
    }
    if rows_too {
        item(ui, !rows.is_empty(), &of(rows.len(), "row"), key(Whole::Rows), Command::DeleteRows);
    }
    if columns_too {
        item(ui, inside, &of(columns.len(), "column"), key(Whole::Columns), Command::DeleteColumns);
    }
    chosen
}

/// What the keyboard and the mouse asked, done once the grid is drawn.
enum Act {
    Run(Command),
    Paste(String),
    Settle,
}

/// The keys of the frame, when the grid has the keyboard.
fn keys(ui: &Ui, table: &Table, state: &mut GridState) -> Vec<Act> {
    let mut acts = Vec::new();
    let extent = extent(table);
    let page = 20;
    for event in ui.input(|i| i.events.clone()) {
        match event {
            // More than one key in a frame: the first one opened the cell.
            Event::Text(text) if state.editing.is_some() => {
                state.editing.iter_mut().for_each(|e| e.text += &text);
            }
            Event::Text(text) if !text.trim().is_empty() => {
                let (row, column) = state.anchor;
                let row = (state.whole != Whole::Columns).then_some(row);
                state.edit(row, column, text, ui.ctx());
            }
            Event::Copy => acts.push(Act::Run(Command::Copy)),
            Event::Cut => acts.push(Act::Run(Command::Cut)),
            Event::Paste(text) => acts.push(Act::Paste(text)),
            Event::Key { key, pressed: true, modifiers, .. } if state.editing.is_none() => {
                let (shift, command) = (modifiers.shift, modifiers.command);
                let (rows, columns) = (table.rows.len().max(1), table.columns.len().max(1));
                let mut step = |down, right| state.step(extent, down, right, shift);
                match key {
                    Key::ArrowUp if command => step(isize::MIN, 0),
                    Key::ArrowDown if command => {
                        let to = (rows - 1, state.cursor.1);
                        state.select(if shift { state.anchor } else { to }, to, Whole::Cells);
                    }
                    Key::ArrowUp => step(-1, 0),
                    Key::ArrowDown => step(1, 0),
                    Key::ArrowLeft => step(0, -1),
                    Key::ArrowRight => step(0, 1),
                    Key::PageUp => step(-page, 0),
                    Key::PageDown => step(page, 0),
                    Key::Enter => state.step(extent, if shift { -1 } else { 1 }, 0, false),
                    Key::Tab => state.step(extent, 0, if shift { -1 } else { 1 }, false),
                    Key::Home | Key::End => {
                        let row = if !command {
                            state.cursor.0
                        } else if key == Key::Home {
                            0
                        } else {
                            rows - 1
                        };
                        let to = (row, if key == Key::Home { 0 } else { columns - 1 });
                        state.select(if shift { state.anchor } else { to }, to, Whole::Cells);
                    }
                    Key::A if command => {
                        (state.anchor, state.cursor) = ((0, 0), (rows - 1, columns - 1));
                        state.whole = Whole::Cells;
                    }
                    Key::Z if command && shift => acts.push(Act::Run(Command::Redo)),
                    Key::Z if command => acts.push(Act::Run(Command::Undo)),
                    Key::Y if command => acts.push(Act::Run(Command::Redo)),
                    Key::Delete | Key::Backspace => acts.push(Act::Run(Command::Clear)),
                    Key::F2 => {
                        let (row, column) = state.anchor;
                        let row = (state.whole != Whole::Columns).then_some(row);
                        state.edit(row, column, present(table, row, column), ui.ctx());
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    acts
}

/// Enter, Tab and Escape while typing; and the end of typing when the keyboard went elsewhere.
fn typing_keys(ui: &Ui, table: &Table, state: &mut GridState) -> Option<Act> {
    let editing = state.editing.as_ref().filter(|e| e.started)?;
    if !ui.memory(|m| m.has_focus(editing.id)) && !ui.input(|i| i.key_pressed(Key::Escape)) {
        return Some(Act::Settle);
    }
    let name = editing.row.is_none();
    let take = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
    if take(Modifiers::NONE, Key::Escape) {
        state.editing = None;
        return None;
    }
    let (down, right) = if take(Modifiers::NONE, Key::Enter) {
        (1, 0)
    } else if take(Modifiers::SHIFT, Key::Tab) {
        (0, -1)
    } else if take(Modifiers::NONE, Key::Tab) {
        (0, 1)
    } else {
        return None;
    };
    // From a name, Enter goes to the first cell under it.
    let down = if name { 0 } else { down };
    state.step(extent(table), down, right, false);
    Some(Act::Settle)
}

/// Background and border of a cell.
fn cell_frame(ui: &Ui, head: bool, selected: bool, mark: Option<Color32>) {
    let rect = ui.max_rect().expand2(vec2(4.0, 2.0));
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else if let Some(mark) = mark {
        mark
    } else if head {
        shade(ui, [0xee, 0xf2, 0xf0], [0x2c, 0x33, 0x30])
    } else {
        shade(ui, [0xff; 3], [0x1e, 0x22, 0x20])
    };
    let line = shade(ui, [0xdd, 0xe3, 0xe0], [0x3c, 0x44, 0x41]);
    ui.painter().rect(rect, 0.0, fill, Stroke::new(1.0, line), StrokeKind::Middle);
}

/// The text field in place of the cell.
fn edit_field(ui: &mut Ui, editing: &mut Editing) {
    let field = TextEdit::singleline(&mut editing.text)
        .id(editing.id)
        .margin(Margin::symmetric(3, 0))
        .desired_width(f32::INFINITY)
        .lock_focus(true);
    ui.add(field);
    if !editing.started {
        editing.started = true;
        ui.memory_mut(|m| m.request_focus(editing.id));
    }
}

/// Up to 7 significant digits for long numbers, such as the imputed ones; whole when edited.
fn shown(cell: &Cell) -> String {
    let text = display(cell);
    match cell {
        Cell::Number(v) if text.len() > 12 => openucl_core::format::significant(*v, 7),
        _ => text,
    }
}

/// What the check of the data found, above the grid; nothing when the data are clean.
fn data_check(ui: &mut Ui, name: &str, check: &DataCheck) {
    if !check.notes.is_empty() {
        Frame::new().fill(pale_amber(ui)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            let title = RichText::new(check.title()).strong().color(amber(ui));
            CollapsingHeader::new(title).id_salt(("check", name)).default_open(true).show(ui, |ui| {
                ScrollArea::vertical().max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                    for note in &check.notes {
                        ui.add(Label::new(RichText::new(note).color(amber(ui))).wrap());
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
    if check.nondetects || check.left_out > 0 {
        ui.horizontal(|ui| {
            let shown = [
                (check.nondetects, pale_blue(ui), blue(ui), "nondetect"),
                (check.left_out > 0, pale_amber(ui), amber(ui), "left out"),
            ];
            for (_, fill, line, text) in shown.into_iter().filter(|s| s.0) {
                let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect(rect, 2.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
                ui.weak(text);
                ui.add_space(8.0);
            }
            ui.weak("·  the reason shows on hover");
        });
        ui.add_space(2.0);
    }
}

/// Whether each row is a series or an observation, when it could be either.
fn layout_choice(ui: &mut Ui, check: &DataCheck) -> Option<bool> {
    if !check.may_be_packed {
        return None;
    }
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.weak("Read as");
        for (packed, text) in [(true, "One series per row"), (false, "Ordinary columns")] {
            let on = check.packed.is_some() == packed;
            if ui.add(Button::selectable(on, text)).clicked() && !on {
                chosen = Some(packed);
            }
        }
        ui.weak(check.packed.as_deref().unwrap_or("one observation per row"));
    });
    ui.add_space(4.0);
    chosen
}

/// The values of a series in one cell, its nondetects in their colour.
fn series_text(ui: &Ui, text: &str) -> text::LayoutJob {
    let font = TextStyle::Body.resolve(ui.style());
    let format = |color| TextFormat::simple(font.clone(), color);
    let mut job = text::LayoutJob::default();
    let mut end = 0;
    for range in openucl_data::packed::nondetect_ranges(text) {
        job.append(&text[end..range.start], 0.0, format(ui.visuals().text_color()));
        job.append(&text[range.clone()], 0.0, format(blue(ui)));
        end = range.end;
    }
    job.append(&text[end..], 0.0, format(ui.visuals().text_color()));
    job
}

/// The name of the document, its size and origin, with Undo and Redo.
fn heading(ui: &mut Ui, document: &Document, table: &Table) -> Option<Command> {
    let mut chosen = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&document.name).strong().color(green(ui)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut button = |enabled, text: &str, keys: &str, command| {
                if ui.add_enabled(enabled, Button::new(text)).on_hover_text(keys).clicked() {
                    chosen = Some(command);
                }
            };
            button(document.can_redo(), "Redo", "Ctrl+Y", Command::Redo);
            button(document.can_undo(), "Undo", "Ctrl+Z", Command::Undo);
        });
    });
    ui.separator();
    let source = document.path.as_ref().map_or_else(String::new, |p| format!("   ·   {}", p.display()));
    let state = match (&document.path, document.modified) {
        (None, _) => "   ·   not saved yet",
        (Some(_), true) => "   ·   changed, not saved yet",
        (Some(_), false) => "",
    };
    ui.weak(format!("{}{source}{state}", size(table)));
    ui.add_space(4.0);
    chosen
}

/// What is selected and what can be done, or why the last change was refused.
fn hint(ui: &mut Ui, table: &Table, state: &GridState) {
    if let Some(problem) = &state.problem {
        ui.colored_label(red(ui), problem);
        return;
    }
    let (rows, columns) = state.data(table);
    let of = |n: usize, what: &str| format!("{n} {what}{} selected", if n == 1 { "" } else { "s" });
    let text = match (&state.editing, state.whole) {
        (Some(Editing { row: None, .. }), _) => {
            "Type the name of the column · Enter to keep it, Esc to leave it as it was".to_string()
        }
        (Some(_), _) => "Enter or Tab to keep it, Esc to leave it as it was".into(),
        _ if table.columns.is_empty() => {
            "Paste data with Ctrl+V, or type. Double-click the head of a column to name it.".into()
        }
        (None, Whole::Rows) => format!("{} · Delete to remove", of(rows.len(), "row")),
        (None, Whole::Columns) => {
            format!("{} · type or double-click to rename, Delete to remove", of(columns.len(), "column"))
        }
        (None, Whole::Cells) if rows.len() * columns.len() > 1 => {
            format!("{} · Delete to clear", of(rows.len() * columns.len(), "cell"))
        }
        (None, Whole::Cells) => "Type to replace, F2 or double-click to edit, Delete to clear".into(),
    };
    ui.weak(text);
}

/// Draws a data document and does what the user asks. `active`: no dialog is open. Returns
/// what to log.
pub fn show(ui: &mut Ui, document: &mut Document, active: bool) -> Vec<String> {
    let id = Id::unique(("grid", &document.name));
    // An open menu has the keyboard: Delete must not reach the cells under it.
    let active = active && !Popup::is_any_open(ui.ctx());
    ui.interact(ui.max_rect(), id, Sense::focusable_noninteractive());
    ui.memory_mut(|m| match (active, m.focused()) {
        (true, None) => m.request_focus(id),
        (false, Some(focused)) if focused == id => m.surrender_focus(id),
        _ => {}
    });
    let mut acts = Vec::new();
    if let Content::Data(table) = &document.content {
        let state = &mut document.grid;
        let (rows, columns) = extent(table);
        for at in [&mut state.anchor, &mut state.cursor] {
            *at = (at.0.min(rows - 1), at.1.min(columns - 1));
        }
        acts.extend(typing_keys(ui, table, state));
        if active && ui.memory(|m| m.has_focus(id)) {
            let filter =
                EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            acts.extend(keys(ui, table, state));
        }
    }
    // Before drawing, so that the grid shows the result at once.
    let mut log: Vec<String> = acts.into_iter().filter_map(|act| document.act(act, ui.ctx())).collect();

    let Some(table) = document.table() else { return log };
    let mut command = heading(ui, document, table);
    let read_as = layout_choice(ui, &document.check);
    data_check(ui, &document.name, &document.check);
    let (undo, redo) = (document.can_undo(), document.can_redo());
    if let Document { content: Content::Data(table), check, grid, name, .. } = document {
        Panel::bottom("grid hint").show_separator_line(false).show(ui, |ui| hint(ui, table, grid));
        let chosen = cells(ui, name, table, check, grid, (undo, redo));
        command = command.or(chosen);
    }
    if let Some(packed) = read_as {
        document.read_as(packed);
    }
    if let Some(command) = command {
        // Back to the grid, which takes the text of a paste.
        ui.memory_mut(|m| m.request_focus(id));
        log.extend(document.run(command, ui.ctx()));
    }
    log
}

impl Document {
    fn act(&mut self, act: Act, ctx: &Context) -> Option<String> {
        match act {
            Act::Run(command) => self.run(command, ctx),
            Act::Paste(text) => self.paste(&text, ctx),
            Act::Settle => self.settle(),
        }
    }
}

fn cells(
    ui: &mut Ui,
    name: &str,
    table: &Table,
    check: &DataCheck,
    state: &mut GridState,
    (undo, redo): (bool, bool),
) -> Option<Command> {
    let mut command = None;
    if !ui.input(|i| i.pointer.primary_down()) {
        state.dragging = false;
    }
    let (row_count, column_count) = extent(table);
    let (selected_rows, selected_columns) = state.area(table);
    let scroll = std::mem::take(&mut state.scroll);
    // Wide enough for the header and the first rows; truncated text shows whole on hover.
    let width = |column: usize| {
        let cells =
            table.rows.iter().take(100).filter_map(|row| row.get(column)).map(|c| shown(c).chars().count());
        let head = table.columns.get(column).map_or(0, |c| c.chars().count());
        let chars = cells.chain([head]).max().unwrap_or(0);
        (chars as f32 * 7.5 + 24.0).clamp(60.0, 360.0)
    };
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    ScrollArea::horizontal().id_salt(("columns", name)).show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .id_salt(("rows", name))
            .striped(false)
            .resizable(true)
            .sense(Sense::click_and_drag())
            .column(Column::exact(48.0));
        if scroll && state.whole != Whole::Columns {
            builder = builder.scroll_to_row(state.cursor.0, None);
        }
        for column in 0..column_count {
            builder = builder.column(Column::initial(width(column)).at_least(40.0).clip(true));
        }
        // What a press, a drag or a click on a cell does; `at` is the cell, or its row or column.
        let mut pointer = |response: &Response, at: (usize, usize), whole: Whole, state: &mut GridState| {
            let (pressed, down, shift) = response
                .ctx
                .input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.shift));
            let inside = || {
                let (rows, columns) = state.area(table);
                rows.contains(&at.0) && columns.contains(&at.1)
            };
            // A fast click is pressed and released within one frame.
            if pressed && (response.is_pointer_button_down_on() || response.clicked()) {
                let from = if shift && state.whole == whole { state.anchor } else { at };
                (state.anchor, state.cursor, state.whole) = (from, at, whole);
                (state.dragging, state.problem) = (down, None);
                // Typing ends at the press: a long one, or a drag, is not a click for egui.
                if let Some(editing) = &state.editing {
                    response.ctx.memory_mut(|m| m.surrender_focus(editing.id));
                }
            } else if state.dragging && state.whole == whole && response.contains_pointer() {
                state.cursor = at;
            } else if response.secondary_clicked() && !(state.whole == whole && inside()) {
                (state.anchor, state.cursor, state.whole) = (at, at, whole);
            }
            if response.double_clicked() && whole != Whole::Rows {
                let row = (whole == Whole::Cells).then_some(at.0);
                state.edit(row, at.1, present(table, row, at.1), &response.ctx);
            }
            response.context_menu(|ui| {
                command = command.or(menu_for(ui, table, state, undo, redo));
            });
        };
        builder
            .header(24.0, |mut header| {
                header.col(|ui| cell_frame(ui, true, false, None));
                for column in 0..column_count {
                    let editing = state.editing.as_mut().filter(|e| e.row.is_none() && e.column == column);
                    let typing = editing.is_some();
                    let (_, response) = header.col(|ui| {
                        cell_frame(ui, true, selected_columns.contains(&column), None);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            match (editing, table.columns.get(column)) {
                                (Some(editing), _) => edit_field(ui, editing),
                                (None, Some(name)) => {
                                    let name = RichText::new(name).strong();
                                    ui.add(Label::new(name).truncate().selectable(false));
                                }
                                (None, None) => {}
                            }
                        });
                    });
                    if scroll && column == state.cursor.1 {
                        response.scroll_to_me(None);
                    }
                    if !typing {
                        pointer(&response, (0, column), Whole::Columns, state);
                    }
                }
            })
            .body(|body| {
                body.rows(22.0, row_count, |mut row| {
                    let index = row.index();
                    let beyond = index >= table.rows.len();
                    let (_, response) = row.col(|ui| {
                        cell_frame(ui, true, selected_rows.contains(&index), None);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(6.0);
                            let number = RichText::new((index + 1).to_string()).weak();
                            let number = if beyond { number.color(Color32::TRANSPARENT) } else { number };
                            ui.add(Label::new(number).selectable(false));
                        });
                    });
                    pointer(&response, (index, 0), Whole::Rows, state);
                    for column in 0..column_count {
                        let cell = table.rows.get(index).and_then(|r| r.get(column)).unwrap_or(&Cell::Empty);
                        let mark = if beyond { None } else { check.mark(table, index, column) };
                        let selected = selected_rows.contains(&index) && selected_columns.contains(&column);
                        let cursor = state.anchor == (index, column) && state.whole == Whole::Cells;
                        let editing =
                            state.editing.as_mut().filter(|e| e.row == Some(index) && e.column == column);
                        let typing = editing.is_some();
                        let (_, response) = row.col(|ui| {
                            let color = mark.as_ref().and_then(|(mark, _)| match mark {
                                Mark::Nondetect => Some((pale_blue(ui), blue(ui))),
                                Mark::LeftOut => Some((pale_amber(ui), amber(ui))),
                                Mark::Series => None,
                            });
                            cell_frame(ui, false, selected && !cursor, color.map(|(fill, _)| fill));
                            if cursor {
                                let rect = ui.max_rect().expand2(vec2(2.5, 0.5));
                                ui.painter().rect_stroke(
                                    rect,
                                    0.0,
                                    Stroke::new(2.0, green(ui)),
                                    StrokeKind::Inside,
                                );
                            }
                            if let Some(editing) = editing {
                                return edit_field(ui, editing);
                            }
                            let text: WidgetText = match (color, &mark) {
                                (Some((_, color)), _) => RichText::new(shown(cell)).color(color).into(),
                                (None, Some((Mark::Series, _))) => series_text(ui, &shown(cell)).into(),
                                (None, _) => shown(cell).into(),
                            };
                            let align = if matches!(cell, Cell::Number(_)) { Align::Max } else { Align::Min };
                            let layout = Layout::left_to_right(Align::Center)
                                .with_main_align(align)
                                .with_main_justify(true);
                            ui.with_layout(layout, |ui| {
                                ui.add(Label::new(text).truncate().selectable(false));
                            });
                        });
                        if !typing {
                            pointer(&response, (index, column), Whole::Cells, state);
                        }
                        if let Some((_, reason)) = mark {
                            response.on_hover_text(reason);
                        }
                    }
                });
            });
    });
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grid without a window: each frame takes events and gives back the texts drawn.
    struct Screen {
        ctx: Context,
        time: f64,
        /// Between frames; over 0.8 s a press and a release are no click.
        step: f64,
        document: Document,
        log: Vec<String>,
    }

    impl Screen {
        fn new(columns: &[&str], rows: &[&[&str]]) -> Self {
            let rows = rows.iter().map(|r| r.iter().map(|t| Cell::parse(t)).collect()).collect();
            let columns = columns.iter().map(|c| c.to_string()).collect();
            let content = Content::Data(Table { columns, rows, short_rows: vec![] });
            let document = Document::new("a.csv".into(), None, None, content, false);
            let mut screen = Self { ctx: Context::default(), time: 0.0, step: 1.0, document, log: vec![] };
            screen.frame(vec![]);
            screen.frame(vec![]);
            screen
        }

        fn frame_with(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> Vec<(String, Pos2)> {
            events.insert(0, Event::ModifiersChanged(modifiers));
            self.time += self.step;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0)));
            let input = RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
            let (document, log) = (&mut self.document, &mut self.log);
            let output = self.ctx.run_ui(input, |ui| log.extend(show(ui, document, true)));
            let texts = output.shapes.into_iter().filter_map(|s| match s.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            });
            texts.collect()
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
            self.frame_with(events, Modifiers::NONE)
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            self.frame_with(vec![event(true), event(false)], modifiers);
            self.frame(vec![]);
        }

        fn text(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())]);
            self.frame(vec![]);
        }

        fn at(&mut self, text: &str) -> Pos2 {
            let shown = self.frame(vec![]);
            shown.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text} in {shown:?}")).1
                + vec2(3.0, 4.0)
        }

        fn button(&mut self, pos: Pos2, pressed: bool, modifiers: Modifiers) {
            let event = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
            self.frame_with(vec![Event::PointerMoved(pos), event], modifiers);
        }

        fn click(&mut self, pos: Pos2, modifiers: Modifiers) {
            self.button(pos, true, modifiers);
            self.button(pos, false, modifiers);
        }

        fn table(&self) -> &Table {
            self.document.table().unwrap()
        }

        fn row(&self, row: usize) -> String {
            self.table().rows[row].iter().map(display).collect::<Vec<_>>().join(" ")
        }
    }

    #[test]
    fn the_reason_of_a_mark_shows_on_hover() {
        let mut screen = Screen::new(&["Zn"], &[&["1"], &["3.2 J"]]);
        let cell = screen.at("3.2 J");
        screen.frame(vec![Event::PointerMoved(cell)]);
        screen.frame(vec![]);
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(text, _)| text == "Left out: not a number"), "{shown:?}");
    }

    #[test]
    fn typing_changes_the_cell_and_undo_takes_it_back() {
        let mut screen = Screen::new(&["Zn", "D_Zn"], &[&["1", "1"], &["2", "0"]]);
        // The first key opens the cell and the next ones go on; Enter keeps it and goes down.
        screen.text("4");
        screen.text(",5");
        screen.key(Key::Enter, Modifiers::NONE);
        assert_eq!((screen.row(0), screen.document.grid.cursor), ("4.5 1".into(), (1, 0)));
        assert!(screen.document.modified && screen.document.check.nondetects);
        // Escape leaves the cell as it was; F2 goes on from what is there; Tab goes right.
        screen.text("9");
        screen.key(Key::Escape, Modifiers::NONE);
        assert_eq!(screen.row(1), "2 0");
        screen.key(Key::F2, Modifiers::NONE);
        screen.text("5");
        screen.key(Key::Tab, Modifiers::NONE);
        assert_eq!((screen.row(1), screen.document.grid.cursor), ("25 0".into(), (1, 1)));
        // Two keys in one frame, and a click elsewhere to finish.
        screen.frame(vec![Event::Text("0".into()), Event::Text("1".into())]);
        screen.frame(vec![]);
        let away = screen.at("4.5");
        screen.click(away, Modifiers::NONE);
        screen.frame(vec![]);
        assert_eq!((screen.row(1), screen.document.grid.cursor), ("25 1".into(), (0, 0)));
        assert!(!screen.document.check.nondetects);
        for _ in 0..3 {
            screen.key(Key::Z, Modifiers::COMMAND);
        }
        assert_eq!((screen.row(0), screen.row(1)), ("1 1".into(), "2 0".into()));
        assert!(!screen.document.modified && !screen.document.can_undo());
        screen.key(Key::Y, Modifiers::COMMAND);
        assert_eq!(screen.row(0), "4.5 1");
        // Saved now: going back is a change.
        screen.document.saved("a.csv".into(), "a.csv".into());
        screen.key(Key::Z, Modifiers::COMMAND);
        assert!(screen.document.modified);
    }

    #[test]
    fn a_selection_is_cleared_and_whole_rows_and_columns_are_removed() {
        let rows: [&[&str]; 3] = [&["11", "12", "a"], &["21", "22", "b"], &["31", "32", "c"]];
        let mut screen = Screen::new(&["Zn", "D_Zn", "Zone"], &rows);
        let (from, to) = (screen.at("11"), screen.at("22"));
        screen.button(from, true, Modifiers::NONE);
        screen.frame(vec![Event::PointerMoved(to)]);
        screen.button(to, false, Modifiers::NONE);
        // Once the button is up the pointer selects nothing.
        screen.frame(vec![Event::PointerMoved(pos2(899.0, 699.0))]);
        assert_eq!(screen.document.grid.area(screen.table()), (0..2, 0..2));
        screen.key(Key::Delete, Modifiers::NONE);
        assert_eq!([0, 1, 2].map(|r| screen.row(r)), ["  a", "  b", "31 32 c"]);
        // By the row number, with press and release in one frame, and by the name.
        let pos = screen.at("2");
        let event = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        screen.frame(vec![Event::PointerMoved(pos), event(true), event(false)]);
        screen.key(Key::Delete, Modifiers::NONE);
        assert_eq!((screen.table().rows.len(), screen.row(1)), (2, "31 32 c".into()));
        let name = screen.at("D_Zn");
        screen.click(name, Modifiers::NONE);
        screen.key(Key::Delete, Modifiers::NONE);
        assert_eq!(screen.table().columns, ["Zn", "Zone"]);
        assert_eq!(screen.log, ["a.csv: Row 2 deleted", "a.csv: Deleted: D_Zn"]);
    }

    #[test]
    fn a_right_click_selects_and_offers_what_fits() {
        for one_frame in [false, true] {
            let mut screen = Screen::new(&["Zn", "Zone"], &[&["11", "a"], &["21", "b"]]);
            screen.step = 0.1;
            let mut right_click = |text: &str| {
                let pos = screen.at(text);
                let event = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                if one_frame {
                    screen.frame(vec![Event::PointerMoved(pos), event(true), event(false)]);
                } else {
                    screen.frame(vec![Event::PointerMoved(pos), event(true)]);
                    screen.frame(vec![event(false)]);
                }
                screen.frame(vec![]);
                let shown = screen.frame(vec![]).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
                screen.key(Key::Delete, Modifiers::NONE);
                assert!(!screen.document.modified, "the open menu has the keyboard");
                screen.key(Key::Escape, Modifiers::NONE);
                (shown, screen.document.grid.cursor)
            };
            let has = |shown: &[String], text: &str| shown.iter().any(|t| t == text);
            let (cell, cursor) = right_click("b");
            assert_eq!(cursor, (1, 1));
            assert!(has(&cell, "Delete row") && has(&cell, "Delete column"), "{one_frame} {cell:?}");
            let (row, _) = right_click("2");
            assert!(has(&row, "Delete row") && !has(&row, "Delete 2 columns"), "{one_frame} {row:?}");
            let (column, _) = right_click("Zone");
            assert!(has(&column, "Rename column") && !has(&column, "Insert row above"), "{column:?}");
        }
    }

    #[test]
    fn a_column_is_renamed_in_place_with_its_status_column() {
        let mut screen = Screen::new(&["Zn", "D_Zn", "Zone"], &[&["1", "0", "a"]]);
        let name = screen.at("Zn");
        screen.click(name, Modifiers::NONE);
        screen.text("Zinc");
        screen.key(Key::Enter, Modifiers::NONE);
        assert_eq!(screen.table().columns, ["Zinc", "D_Zinc", "Zone"]);
        assert_eq!(screen.log, ["Column Zn renamed Zinc, and its status column D_Zinc"]);
        assert!(screen.document.check.nondetects);
        let name = screen.at("Zinc");
        screen.click(name, Modifiers::NONE);
        screen.text("Zone");
        screen.key(Key::Enter, Modifiers::NONE);
        assert_eq!(screen.table().columns[0], "Zinc");
        let shown = screen.frame(vec![]);
        let refused = "Another column is already named Zone. The name stays Zinc.";
        assert!(shown.iter().any(|(t, _)| t == refused), "{shown:?}");
        screen.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(screen.table().columns, ["Zn", "D_Zn", "Zone"]);
    }

    #[test]
    fn a_paste_in_a_new_document_takes_the_names_from_the_first_line() {
        let mut screen = Screen::new(&[], &[]);
        screen.frame(vec![Event::Paste("Zn\tZone, \"A\"\r\n1,5\t\"x\ty\"\r\n<0,5\t\"\"\r\n".into())]);
        assert_eq!(screen.table().columns, ["Zn", "Zone, \"A\""]);
        assert_eq!((screen.row(0), screen.row(1)), ("1.5 x\ty".into(), "<0,5 ".into()));
        assert!(screen.document.check.nondetects);
        // Over data the first line is data; one value fills the selection.
        screen.document.grid.select((0, 0), (1, 0), Whole::Cells);
        screen.frame(vec![Event::Paste("7".into())]);
        assert_eq!((screen.row(0), screen.row(1)), ("7 x\ty".into(), "7 ".into()));
        screen.document.grid.select((1, 1), (1, 1), Whole::Cells);
        screen.frame(vec![Event::Paste("p\tq\n3\t4".into())]);
        assert_eq!((screen.row(1), screen.row(2)), ("7 p q".into(), " 3 4".into()));
        assert_eq!(screen.table().columns[2], "V3");
    }

    #[test]
    fn copied_cells_paste_back_the_same_with_a_decimal_comma_too() {
        let rows: [&[&str]; 2] = [&["8.5", "a\tb"], &["<0.5", "\"q\" r"]];
        let screen = Screen::new(&["Zn", "Zone"], &rows);
        for comma in [false, true] {
            let text = clipboard_text(screen.table(), 0..2, 0..2, true, comma);
            assert!(text.contains(if comma { "8,5\t" } else { "8.5\t" }));
            let mut block = clipboard_cells(&text);
            assert_eq!(block.remove(0), ["Zn", "Zone"]);
            let read: Vec<Vec<Cell>> =
                block.iter().map(|r| r.iter().map(|t| Cell::parse(t)).collect()).collect();
            assert_eq!(read, screen.table().rows);
        }
        // An inch mark is not the start of a quoted cell.
        assert_eq!(clipboard_cells("\"3 pipe\t1\n2\t3"), [["\"3 pipe", "1"], ["2", "3"]]);
        assert!(!starts_with_names(&clipboard_cells("a\nb")) && !starts_with_names(&clipboard_cells("1\n2")));
    }
}
