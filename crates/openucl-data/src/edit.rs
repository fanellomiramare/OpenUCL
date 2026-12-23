//! Changes to a table: what the grid of the window does, and the columns of imputed
//! nondetects. Every row always has one cell per column.

use std::ops::Range;

use openucl_core::Observation;
use openucl_core::censored::{Ros, gros_floor};

use crate::table::unique_names;
use crate::text::{Commas, cells};
use crate::{Cell, DataError, Reading, Result, Table};

/// The regression that imputes the nondetects (ProUCL: Imputed NDs using ROS Methods).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    Normal,
    Gamma,
    Lognormal,
}

impl Model {
    /// "LnROS_" is ProUCL's name for the lognormal columns.
    pub fn prefix(self) -> &'static str {
        match self {
            Model::Normal => "NROS_",
            Model::Gamma => "GROS_",
            Model::Lognormal => "LnROS_",
        }
    }
}

/// A variable with its nondetects imputed.
#[derive(Debug, Clone, PartialEq)]
pub struct Imputed {
    /// One per row of the table: blank where the variable has no value.
    pub cells: Vec<Cell>,
    /// How many nondetects have an imputed value.
    pub count: usize,
    /// What the user must know about them, in words.
    pub notes: Vec<String>,
}

fn hint(decimal_comma: bool) -> Commas {
    if decimal_comma { Commas::Decimal } else { Commas::Unknown }
}

impl Table {
    /// Adds blank rows and columns at the end, up to these sizes.
    pub fn grow(&mut self, rows: usize, columns: usize) {
        while self.columns.len() < columns {
            self.insert_column(self.columns.len());
        }
        let width = self.columns.len();
        self.rows.resize_with(self.rows.len().max(rows), || vec![Cell::Empty; width]);
    }

    /// Writes a cell as if it were read from a file; beyond the end, the table grows.
    /// `decimal_comma`: as numbers are written on this computer.
    pub fn set(&mut self, row: usize, column: usize, text: &str, decimal_comma: bool) {
        self.put(row, column, Cell::read(text, hint(decimal_comma)));
    }

    fn put(&mut self, row: usize, column: usize, cell: Cell) {
        self.grow(row + 1, column + 1);
        self.rows[row][column] = cell;
        self.short_rows.retain(|r| *r != row + 1);
    }

    pub fn insert_row(&mut self, at: usize) {
        self.rows.insert(at, vec![Cell::Empty; self.columns.len()]);
        self.short_rows.iter_mut().filter(|r| **r > at).for_each(|r| *r += 1);
    }

    /// A blank column, named after its position until the user names it.
    pub fn insert_column(&mut self, at: usize) {
        let name = self.free_name(&format!("V{}", at + 1));
        self.columns.insert(at, name);
        self.rows.iter_mut().for_each(|row| row.insert(at, Cell::Empty));
    }

    pub fn remove_rows(&mut self, range: Range<usize>) {
        self.short_rows.retain(|r| !range.contains(&(r - 1)));
        self.short_rows.iter_mut().filter(|r| **r > range.end).for_each(|r| *r -= range.len());
        self.rows.drain(range);
    }

    pub fn remove_columns(&mut self, range: Range<usize>) {
        self.columns.drain(range.clone());
        self.rows.iter_mut().for_each(|row| drop(row.drain(range.clone())));
        if self.columns.is_empty() {
            self.rows.clear();
            self.short_rows.clear();
        }
    }

    /// Adds a column at the end and returns its name: `name`, or "name (2)" when taken.
    pub fn add_column(&mut self, name: &str, cells: Vec<Cell>) -> String {
        let name = self.free_name(name);
        self.columns.push(name.clone());
        for (row, cell) in self.rows.iter_mut().zip(cells) {
            row.push(cell);
        }
        name
    }

    /// Renames a column. Its status column "D_name" follows, or its nondetects would become
    /// detected: returns the new name of that one, if there is one.
    pub fn rename(&mut self, column: usize, name: &str) -> Result<Option<String>> {
        let name = name.trim();
        if name.is_empty() {
            return Err(DataError("The name of a column cannot be empty.".into()));
        }
        let taken = |table: &Self, name: &str, own: usize| match table.column_index(name) {
            Ok(i) if i != own => Err(DataError(format!("Another column is already named {name}."))),
            _ => Ok(()),
        };
        taken(self, name, column)?;
        let status = self.column_index(&format!("D_{}", self.columns[column].trim())).ok();
        let follows = status.map(|s| (s, format!("D_{name}")));
        if let Some((status, name)) = &follows {
            taken(self, name, *status)?;
            self.columns[*status] = name.clone();
        }
        self.columns[column] = name.to_string();
        Ok(follows.map(|(_, name)| name))
    }

    /// Writes a block of texts with its first cell at (row, column); `names` are the names of
    /// its columns, when it has them.
    pub fn paste(
        &mut self,
        row: usize,
        column: usize,
        block: &[Vec<String>],
        names: Option<&[String]>,
        decimal_comma: bool,
    ) {
        let width = block.iter().map(Vec::len).chain(names.map(<[_]>::len)).max().unwrap_or(0);
        self.grow(row + block.len(), column + width);
        for (r, cells) in cells(block, hint(decimal_comma), 0).into_iter().enumerate() {
            for (c, cell) in cells.into_iter().enumerate() {
                self.put(row + r, column + c, cell);
            }
        }
        for (c, name) in names.unwrap_or_default().iter().enumerate().filter(|(_, n)| !n.trim().is_empty()) {
            // Its present name must not count as taken.
            self.columns[column + c].clear();
            self.columns[column + c] = self.free_name(name.trim());
        }
    }

    /// `name`, or "name (2)" when another column has it.
    pub fn free_name(&self, name: &str) -> String {
        let mut names = self.columns.clone();
        names.push(name.to_string());
        unique_names(names).pop().expect("just added")
    }

    /// The variable with its nondetects imputed by regression on order statistics, every value
    /// in its own row; the groups, if any, each on its own.
    pub fn impute(&self, variable: &str, group: Option<&str>, model: Model) -> Result<Imputed> {
        let column = self.column_index(variable)?;
        let status = self.status_column(variable).map(|s| self.column_index(s)).transpose()?;
        let group = group.map(|g| self.column_index(g)).transpose()?;
        // The rows of each group with a value, in order of appearance.
        let mut groups: Vec<(String, Vec<usize>, Vec<Observation>)> = Vec::new();
        for row in 0..self.rows.len() {
            let (Reading::Value(value) | Reading::Below(value)) = self.reading(row, column) else { continue };
            let name = group.map_or(String::new(), |g| self.group_of(row, g));
            let at = groups.iter().position(|(n, ..)| *n == name).unwrap_or_else(|| {
                groups.push((name, Vec::new(), Vec::new()));
                groups.len() - 1
            });
            let nondetect = self.is_nondetect(row, column, status);
            groups[at].1.push(row);
            groups[at].2.push(Observation { value, nondetect });
        }

        let mut out = Imputed { cells: vec![Cell::Empty; self.rows.len()], count: 0, notes: Vec::new() };
        let mut done = 0;
        for (name, rows, observations) in &groups {
            let variable = variable.trim();
            let who = if name.is_empty() { variable.to_string() } else { format!("{variable} · {name}") };
            let nondetects = observations.iter().filter(|o| o.nondetect).count();
            let values = if nondetects == 0 {
                observations.iter().map(|o| o.value).collect()
            } else {
                let ros = match model {
                    Model::Normal => Ros::normal(observations),
                    Model::Gamma => Ros::gamma(observations),
                    Model::Lognormal => Ros::lognormal(observations),
                };
                match ros {
                    Ok(ros) => ros.in_order(observations),
                    Err(e) => {
                        out.notes.push(format!("{who}: not imputed, left blank. {e}"));
                        continue;
                    }
                }
            };
            done += 1;
            out.count += nondetects;
            let percent = 100.0 * nondetects as f64 / observations.len() as f64;
            if percent > 50.0 {
                out.notes.push(format!(
                    "{who}: {percent:.0}% of the values are nondetects. ProUCL's User Guide advises against \
                     ROS above 50%."
                ));
            }
            // The floor never exceeds the limit of the nondetect.
            let low = |(o, v): &(&Observation, &f64)| match model {
                _ if !o.nondetect => false,
                Model::Gamma => **v <= gros_floor(o.value),
                _ => **v <= 0.0,
            };
            let low = observations.iter().zip(&values).filter(low).count();
            if low > 0 {
                let are = if low == 1 { "is" } else { "are" };
                let what = match model {
                    Model::Gamma => "raised to the minimum, 1% of the detection limit".to_string(),
                    _ => "zero or negative".to_string(),
                };
                out.notes.push(format!("{who}: {low} of the {nondetects} imputed values {are} {what}."));
            }
            for (row, value) in rows.iter().zip(values) {
                out.cells[*row] = Cell::Number(value);
            }
        }
        if done == 0 {
            return Err(DataError(match out.notes.is_empty() {
                true => format!("{}: no values.", variable.trim()),
                false => out.notes.join(" "),
            }));
        }
        Ok(out)
    }
}
