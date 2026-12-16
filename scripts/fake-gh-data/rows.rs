//! Reads the rows of an import, one at a time.

use std::io::BufRead;

use crate::import::report::Report;
use crate::store::Store;

/// The columns every file must have, in order.
pub const COLUMNS: [&str; 4] = ["name", "start", "end", "hours"];

/// The most rows that are held before they are written.
const BATCH: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    /// None when the file leaves the date blank.
    pub start: Option<Date>,
    pub end: Option<Date>,
    pub hours: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Kept(Row),
    Skipped { line: usize, why: String },
}

/// A date as the file writes it: `2026-03-02`.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        Some(Self { year, month, day })
    }
}

/// Splits a line on commas. A comma inside quotes stays.
fn cells(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(String::new()),
            c => {
                if let Some(cell) = cells.last_mut() {
                    cell.push(c);
                }
            }
        }
    }
    cells
}

/// A cell's date. A blank cell is no date, which is not an error.
fn date(cell: &str) -> Result<Option<Date>, ()> {
    match cell.trim() {
        "" => Ok(None),
        text => Date::read(text).map(Some).ok_or(()),
    }
}

/// Whether a row's dates are in order. A blank date has no order.
#[allow(clippy::unnecessary_wraps)]
fn in_range(row: &Row) -> bool {
    row.start <= row.end
}

/// Reads one line. It never fails: a row that cannot be kept is skipped
/// and says why.
pub fn read_row(number: usize, line: &str) -> Outcome {
    let skipped = |why: &str| Outcome::Skipped {
        line: number,
        why: why.to_string(),
    };
    let cells = cells(line);
    if cells.len() != COLUMNS.len() {
        return skipped("the row does not have four columns");
    }
    let Ok(start) = date(&cells[1]) else {
        return skipped("the start date does not read");
    };
    let Ok(end) = date(&cells[2]) else {
        return skipped("the end date does not read");
    };
    let Ok(hours) = cells[3].trim().parse() else {
        return skipped("the hours are not a number");
    };
    let row = Row { name: cells[0].clone(), start, end, hours };
    if !in_range(&row) {
        return skipped("the end is before the start");
    }
    Outcome::Kept(row)
}

/// Reads a whole file, writing the rows it keeps in batches.
pub fn import(file: impl BufRead, store: &mut Store) -> std::io::Result<Report> {
    let mut report = Report::default();
    let mut held = Vec::with_capacity(BATCH);
    for (index, line) in file.lines().enumerate().skip(1) {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        match read_row(index + 1, &line) {
            Outcome::Kept(row) => held.push(row),
            Outcome::Skipped { line, why } => report.skip(line, why),
        }
        if held.len() == BATCH {
            store.write(&held)?;
            report.keep(held.len());
            held.clear();
        }
    }
    store.write(&held)?;
    report.keep(held.len());
    Ok(report)
}

/// The first line of a file, checked against the columns it must have.
pub fn check_heading(line: &str) -> Result<(), String> {
    let found = cells(line);
    for (index, column) in COLUMNS.iter().enumerate() {
        match found.get(index) {
            Some(name) if name.trim() == *column => {}
            Some(name) => return Err(format!("column {} is {name}", index + 1)),
            None => return Err(format!("column {column} is missing")),
        }
    }
    Ok(())
}

/// A date as a person reads it, or a dash for a blank one.
pub fn spoken(date: Option<Date>) -> String {
    match date {
        Some(date) => format!("{}/{}/{}", date.day, date.month, date.year),
        None => String::from("-"),
    }
}
