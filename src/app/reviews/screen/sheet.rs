//! One file's diff as a list of rows. Every row's height is known before
//! it is drawn, so the screen draws only the rows in view.

use std::collections::HashSet;
use std::ops::Range;

use crate::review::diff::{Change, File, Sign};

/// The most characters of one line that are drawn.
const LONGEST: usize = 4000;

/// A line as it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub sign: Sign,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
    pub unended: bool,
    /// Its place among the file's changed lines, when it is one.
    pub changed: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// Its lines in [`Sheet::lines`].
    pub lines: Range<usize>,
    /// The unchanged lines before it that the diff leaves out, and the
    /// number before the first of them on each side.
    pub gap: u32,
    pub old: u32,
    pub new: u32,
    pub heading: String,
}

/// A file's lines, ready to draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    pub lines: Vec<Shown>,
    pub hunks: Vec<Head>,
    /// The last line shown on each side, when more of the file may follow.
    pub after: Option<(u32, u32)>,
}

/// Text as it is drawn. A tab becomes spaces. A character that draws
/// nothing, or that turns the text after it around, is written out: code
/// could hide behind one.
pub fn shown(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        if column >= LONGEST {
            line.push_str(" [the rest of this line is too long to show]");
            break;
        }
        let hidden = c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
        match c {
            '\t' => {
                let wide = 4 - column % 4;
                line.extend(std::iter::repeat_n(' ', wide));
                column += wide;
            }
            c if hidden => {
                let name: String = c.escape_default().collect();
                column += name.len();
                line.push_str(&name);
            }
            c => {
                line.push(c);
                column += 1;
            }
        }
    }
    line
}

/// How many columns a character takes. East Asian text and pictures are
/// about twice as wide as a letter.
fn wide(c: char) -> usize {
    match u32::from(c) {
        0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff => 2,
        0xfe30..=0xfe6f | 0xff00..=0xff60 | 0x1f300..=0x1faff | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// A line cut into rows of at most `columns`. There is always one.
pub fn cut(text: &str, columns: usize) -> Vec<Range<usize>> {
    if text.len() <= columns {
        return std::iter::once(0..text.len()).collect();
    }
    let (mut rows, mut start, mut taken) = (Vec::new(), 0, 0);
    for (at, c) in text.char_indices() {
        if taken + wide(c) > columns && at > start {
            rows.push(start..at);
            (start, taken) = (at, 0);
        }
        taken += wide(c);
    }
    rows.push(start..text.len());
    rows
}

/// Words set in rows of at most `columns`, cut between words.
pub fn folded(text: &str, columns: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut row = String::new();
        for word in line.split_whitespace() {
            let length = row.chars().count() + 1 + word.chars().count();
            if !row.is_empty() && length > columns {
                rows.push(std::mem::take(&mut row));
            }
            if !row.is_empty() {
                row.push(' ');
            }
            row.push_str(word);
        }
        let pieces = cut(&row, columns);
        rows.extend(pieces.into_iter().map(|piece| row[piece].to_string()));
    }
    rows
}

impl Sheet {
    pub fn of(file: &File) -> Self {
        let mut sheet = Sheet::default();
        let (mut old, mut new, mut changed) = (0, 0, 0);
        for hunk in &file.hunks {
            let first = sheet.lines.len();
            let gap = hunk.new_start.saturating_sub(new + 1);
            let before = (old, new);
            for line in &hunk.lines {
                let same = line.sign == Sign::Same;
                let text = match line.text.strip_suffix('\r') {
                    Some(text) if same => shown(text),
                    _ => shown(&line.text),
                };
                sheet.lines.push(Shown {
                    sign: line.sign,
                    old: line.old,
                    new: line.new,
                    text,
                    unended: line.unended,
                    changed: (!same).then_some(changed),
                });
                changed += usize::from(!same);
                (old, new) = (line.old.unwrap_or(old), line.new.unwrap_or(new));
            }
            sheet.hunks.push(Head {
                lines: first..sheet.lines.len(),
                gap,
                old: before.0,
                new: before.1,
                heading: hunk.heading.clone(),
            });
        }
        // Git shows three lines after a change. Fewer means the file ended.
        let tail = sheet.lines.iter().rev();
        let tail = tail.take_while(|line| line.sign == Sign::Same && !line.unended);
        let there = !matches!(file.change, Change::Added | Change::Deleted);
        sheet.after = (there && tail.count() >= 3).then_some((old, new));
        sheet
    }
}

/// Something said about a line: a thread on GitHub, or a note of the
/// person's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remark {
    /// A number on the old side. `line` is None when the line is gone.
    pub old: bool,
    pub line: Option<u32>,
    pub who: String,
    pub text: String,
    /// Its place among the person's notes, when it is one.
    pub note: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// Unchanged lines before a hunk, or after the last one.
    Fold(usize),
    /// A line of the diff. Side by side it is the old and the new version.
    Line(Option<usize>, Option<usize>),
    /// An unchanged line of an opened fold: its numbers on each side.
    Open(u32, u32),
    /// Hunks that hold nothing new since the last look.
    Read(usize),
    Remark(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub item: Item,
    /// How many rows are above it, and how many it takes.
    pub top: usize,
    pub rows: usize,
}

/// How a sheet is laid out.
pub struct Look<'a> {
    /// How many characters fit in one line of one side.
    pub columns: usize,
    pub split: bool,
    /// Show only hunks that hold a line marked here, by its place among
    /// the changed lines.
    pub fresh: Option<&'a [bool]>,
    /// The folds that are open, by their hunk.
    pub opened: &'a HashSet<usize>,
    /// The whole file now, when it was read.
    pub whole: Option<&'a [String]>,
    pub remarks: &'a [Remark],
}

impl Look<'_> {
    fn height(&self, text: &str) -> usize {
        cut(text, self.columns).len()
    }

    pub fn remark(&self, remark: &Remark) -> Vec<String> {
        // The text face is narrower than the data face the columns count.
        folded(&remark.text, self.columns.max(20))
    }
}

struct Rows<'a> {
    rows: Vec<Row>,
    top: usize,
    look: &'a Look<'a>,
}

impl Rows<'_> {
    fn push(&mut self, item: Item, rows: usize) {
        let top = self.top;
        self.rows.push(Row { item, top, rows });
        self.top += rows;
    }

    /// The unchanged lines between two hunks, as one row or opened.
    fn gap(&mut self, at: usize, old: u32, new: u32, count: Option<u32>) {
        let whole = self.look.whole.filter(|_| self.look.opened.contains(&at));
        let Some(whole) = whole else {
            return self.push(Item::Fold(at), 1);
        };
        let left = u32::try_from(whole.len()).unwrap_or(u32::MAX);
        let count = count.unwrap_or(left.saturating_sub(new));
        for step in 1..=count {
            let line = new + step;
            let text = whole.get(line as usize - 1).map_or("", String::as_str);
            self.push(Item::Open(old + step, line), self.look.height(text));
        }
    }

    fn remarks(&mut self, old: Option<u32>, new: Option<u32>) {
        for (at, remark) in self.look.remarks.iter().enumerate() {
            let on = if remark.old { old } else { new };
            if remark.line.is_some() && remark.line == on {
                let rows = 1 + self.look.remark(remark).len();
                self.push(Item::Remark(at), rows);
            }
        }
    }

    fn line(&mut self, sheet: &Sheet, left: Option<usize>, right: Option<usize>) {
        let line = |at: Option<usize>| at.and_then(|at| sheet.lines.get(at));
        let height = |at| line(at).map_or(1, |line| self.look.height(&line.text));
        let rows = height(left).max(height(right));
        self.push(Item::Line(left, right), rows);
        let old = line(left).and_then(|line| line.old);
        self.remarks(old, line(right).and_then(|line| line.new));
    }
}

/// A sheet's rows from top to bottom.
pub fn rows(sheet: &Sheet, look: &Look) -> Vec<Row> {
    let mut rows = Rows {
        rows: Vec::new(),
        top: 0,
        look,
    };
    for (at, remark) in look.remarks.iter().enumerate() {
        if remark.line.is_none() {
            rows.push(Item::Remark(at), 1 + look.remark(remark).len());
        }
    }
    let mut read = 0;
    for (at, hunk) in sheet.hunks.iter().enumerate() {
        let lines = &sheet.lines[hunk.lines.clone()];
        let new = |fresh: &[bool]| {
            let mut changed = lines.iter().filter_map(|line| line.changed);
            changed.any(|at| fresh.get(at).copied().unwrap_or(true))
        };
        if look.fresh.is_some_and(|fresh| !new(fresh)) {
            read += 1;
            continue;
        }
        if read > 0 {
            rows.push(Item::Read(std::mem::take(&mut read)), 1);
        }
        if hunk.gap > 0 {
            rows.gap(at, hunk.old, hunk.new, Some(hunk.gap));
        }
        let mut at = hunk.lines.start;
        while at < hunk.lines.end {
            if sheet.lines[at].sign == Sign::Same {
                rows.line(sheet, Some(at), Some(at));
                at += 1;
                continue;
            }
            let run = |from: usize, sign: Sign| {
                let rest = &sheet.lines[from..hunk.lines.end];
                from + rest.iter().take_while(|line| line.sign == sign).count()
            };
            let middle = run(at, Sign::Removed);
            let end = run(middle, Sign::Added);
            let (gone, came) = (at..middle, middle..end);
            if look.split {
                for step in 0..gone.len().max(came.len()) {
                    let left = gone.clone().nth(step);
                    rows.line(sheet, left, came.clone().nth(step));
                }
            } else {
                gone.for_each(|at| rows.line(sheet, Some(at), None));
                came.for_each(|at| rows.line(sheet, None, Some(at)));
            }
            at = end;
        }
    }
    if read > 0 {
        rows.push(Item::Read(read), 1);
    }
    if let (Some((old, new)), None) = (sheet.after, look.fresh) {
        rows.gap(sheet.hunks.len(), old, new, None);
    }
    rows.rows
}

/// The rows that are in view, with a few on each side of them, when the
/// view starts `offset` rows down and is `height` rows high.
pub fn window(rows: &[Row], offset: f32, height: f32) -> Range<usize> {
    const SPARE: f32 = 8.0;
    let (top, bottom) = (offset - SPARE, offset + height + SPARE);
    let start = rows.partition_point(|row| ((row.top + row.rows) as f32) < top);
    let end = rows.partition_point(|row| (row.top as f32) < bottom);
    start..end.max(start)
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
