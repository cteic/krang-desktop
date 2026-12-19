//! What the review screen knows: how far the change is read, how the file
//! on show is laid out, and what of it is kept between runs.

use std::collections::HashMap;
use std::path::PathBuf;

use iced::Rectangle;

use crate::review::diff::Sign;
use crate::review::marks::{self, Mark, Record, Seen, Subject, Tally};
use crate::style::{diff as look, size};

use super::sheet::{self, Item, Look, Remark};
use super::{Dock, Entry, Loaded, Page, Screen, Target, Work};

/// What an author wrote, without the notes tools leave in comments.
pub fn plain(body: &str) -> String {
    let mut kept = String::new();
    let mut rest = body;
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        rest = rest[start..]
            .find("-->")
            .map_or("", |end| &rest[start + end + 3..]);
    }
    kept.push_str(rest);
    kept.trim().to_string()
}

/// The line numbers and the sign in front of a line.
pub fn gutter(split: bool) -> f32 {
    let numbers = if split { 1.0 } else { 2.0 };
    look::BAR + look::NUMBER * numbers + look::SIGN
}

impl Screen {
    pub fn new(serial: u64, target: Target, state: Option<PathBuf>) -> Self {
        let loaded = match &state {
            Some(dir) => marks::load(dir, &target.subject),
            None => Ok(Record::new(target.subject.clone())),
        };
        let (mut record, said) = match loaded {
            Ok(record) => (record, None),
            Err(error) => (Record::new(target.subject.clone()), Some(error)),
        };
        // What was read as a local branch is not read again as a pull
        // request: the marks hold for as long as the files say the same.
        if let (true, Work::Pull(pull), Some(dir)) =
            (record.seen.is_empty(), &target.change, &state)
        {
            let branch = Subject::Branch(target.folder.clone(), pull.head.clone());
            if let Ok(before) = marks::load(dir, &branch) {
                record.seen = before.seen;
                if record.notes.is_empty() {
                    record.notes = before.notes;
                }
            }
        }
        let words = match &target.change {
            Work::Pull(pull) => plain(&pull.body),
            Work::Branch(_) => String::new(),
        };
        Self {
            serial,
            target,
            loaded: Loaded::Reading,
            remote: false,
            record,
            entries: Vec::new(),
            local: None,
            at: None,
            page: Page::default(),
            paints: HashMap::new(),
            wholes: HashMap::new(),
            split: None,
            since: false,
            files: true,
            bounds: Rectangle::default(),
            offset: 0.0,
            height: 0.0,
            listed: 0.0,
            dock: Dock::default(),
            posting: None,
            words: iced::widget::markdown::parse(&words).collect(),
            // A review that could not be loaded is not written over.
            state: state.filter(|_| said.is_none()),
            said,
        }
    }

    /// The file on show.
    pub fn entry(&self) -> Option<&Entry> {
        self.entries.get(self.at?)
    }

    pub fn narrow(&self) -> bool {
        self.bounds.width < look::NARROW
    }

    /// How wide the diff is drawn.
    pub fn width(&self) -> f32 {
        let files = self.files && !self.narrow();
        self.bounds.width - if files { look::FILES } else { 0.0 }
    }

    /// Two versions side by side: where each side has room, until the
    /// person chooses. Their choice then holds at any width, and in a
    /// narrow pane each side wraps its lines sooner.
    pub fn splits(&self) -> bool {
        self.split
            .unwrap_or_else(|| self.fits(true) >= look::SIDE_COLUMNS)
    }

    /// How many characters of the data face fit in one line of one side.
    pub fn columns(&self) -> usize {
        self.fits(self.splits()).max(20)
    }

    fn fits(&self, split: bool) -> usize {
        let sides = if split { 2.0 } else { 1.0 };
        let room = self.width() / sides - gutter(split) - crate::style::space::XL;
        (room / (size::MONO * look::ADVANCE)).max(0.0) as usize
    }

    /// How much of it is read. Folded files are not counted.
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for entry in self.entries.iter().filter(|entry| entry.folded.is_none()) {
            let (viewed, lines) = (entry.mark == Mark::Viewed, entry.file.changed());
            tally.files += 1;
            tally.lines += lines;
            if viewed {
                tally.viewed += 1;
                tally.read += lines;
            }
        }
        tally
    }

    /// Whether a file is passed over when going from file to file.
    pub(super) fn passed(&self, entry: &Entry) -> bool {
        self.since && entry.mark == Mark::Viewed
    }

    /// Keeps the marks and the place in the state folder.
    pub(super) fn save(&mut self) {
        if !matches!(self.loaded, Loaded::Ready) {
            return;
        }
        self.record.at = crate::shell::ledger::now_seconds();
        self.record.tally = self.tally();
        self.record.file = self.entry().map(|entry| entry.file.path.clone());
        self.record.line = self.number(self.page.cursor).map_or(0, |(_, line)| line);
        if let Some(dir) = &self.state
            && let Err(error) = marks::save(dir, &self.record)
        {
            self.said = Some(format!("Your marks could not be saved: {error}"));
        }
    }

    /// The number of the line a row shows: in the new file, or in the old
    /// one (true) for a removed line.
    pub fn number(&self, row: usize) -> Option<(bool, u32)> {
        let line = |at: usize| self.page.sheet.lines.get(at);
        match self.page.rows.get(row)?.item {
            Item::Line(left, right) => {
                let new = right.and_then(line).and_then(|line| line.new);
                let old = || left.and_then(line).and_then(|line| line.old);
                new.map(|new| (false, new))
                    .or_else(|| old().map(|old| (true, old)))
            }
            Item::Open(_, new) => Some((false, new)),
            _ => None,
        }
    }

    /// Whether a row shows a changed line, and in the view of what is new
    /// since the last look, one that is new.
    pub(super) fn changes(&self, row: usize) -> bool {
        let Some(Item::Line(left, right)) = self.page.rows.get(row).map(|row| row.item) else {
            return false;
        };
        let fresh = self.fresh();
        let mut lines = [left, right].into_iter().flatten();
        lines.any(|at| {
            let line = self.page.sheet.lines.get(at);
            line.filter(|line| line.sign != Sign::Same)
                .and_then(|line| line.changed)
                .is_some_and(|at| fresh.is_none_or(|fresh| fresh.get(at) == Some(&true)))
        })
    }

    /// Which changed lines of the file on show are new, when only those
    /// are asked for.
    pub fn fresh(&self) -> Option<&[bool]> {
        let fresh = self.entry()?.fresh.as_ref();
        fresh.filter(|_| self.since).map(|fresh| fresh.0.as_slice())
    }

    /// Lays the file on show out again, after the width, the folds or what
    /// is asked for changed. The keys stay on the line they were on.
    pub(super) fn lay_out(&mut self) {
        let here = self.number(self.page.cursor);
        self.page.remarks = self.remarks();
        let path = self.entry().map(|entry| entry.file.path.as_str());
        let look = Look {
            columns: self.columns(),
            split: self.splits(),
            fresh: self.fresh(),
            opened: &self.page.opened,
            whole: path
                .and_then(|path| self.wholes.get(path))
                .map(Vec::as_slice),
            remarks: &self.page.remarks,
        };
        self.page.rows = sheet::rows(&self.page.sheet, &look);
        if let Some(row) = here.and_then(|here| self.row_of(here)) {
            self.page.cursor = row;
        }
        let last = self.page.rows.len().saturating_sub(1);
        self.page.cursor = self.page.cursor.min(last);
    }

    /// The row a line is on.
    pub(super) fn row_of(&self, number: (bool, u32)) -> Option<usize> {
        (0..self.page.rows.len()).find(|row| self.number(*row) == Some(number))
    }

    /// What is said about the file on show: the person's own notes, and
    /// the open threads on GitHub.
    fn remarks(&self) -> Vec<Remark> {
        let Some(entry) = self.entry() else {
            return Vec::new();
        };
        let notes = self.record.notes.iter().enumerate();
        let mut remarks: Vec<Remark> = notes
            .filter(|(_, note)| note.path == entry.file.path)
            .map(|(at, note)| Remark {
                old: note.old,
                line: marks::place(note, &entry.file),
                who: whose(note),
                text: note.text.clone(),
                note: Some(at),
            })
            .collect();
        let Work::Pull(pull) = &self.target.change else {
            return remarks;
        };
        let threads = crate::review::rules::open_threads(pull);
        let here = threads.into_iter().filter(|it| it.path == entry.file.path);
        let remark = |thread: &crate::review::Thread| {
            let numbers = |line: &crate::review::diff::Line| match thread.old {
                true => line.old,
                false => line.new,
            };
            let there = |wanted: &u32| entry.file.lines().any(|it| numbers(it) == Some(*wanted));
            Remark {
                old: thread.old,
                line: thread.line.filter(there),
                who: crate::review::rules::author(thread).to_string(),
                text: thread.excerpt.join("\n"),
                note: None,
            }
        };
        remarks.extend(here.map(remark));
        remarks
    }

    /// Marks the file on show viewed, or takes the mark off.
    pub(super) fn toggle_viewed(&mut self) -> bool {
        let Some(entry) = self.at.and_then(|at| self.entries.get_mut(at)) else {
            return false;
        };
        let path = entry.file.path.clone();
        let viewed = entry.mark != Mark::Viewed;
        if viewed {
            let seen = Seen::of(&entry.file, &self.record.head);
            self.record.seen.insert(path, seen);
            entry.mark = Mark::Viewed;
        } else {
            self.record.seen.remove(&path);
            entry.mark = Mark::Unread;
        }
        entry.fresh = None;
        viewed
    }
}

/// Who wrote a note, with its kind and label when they were chosen.
fn whose(note: &marks::Note) -> String {
    let mut who = String::from("Your note");
    if note.label.kind == crate::review::feedback::Kind::FollowUp {
        who.push_str(" · Follow-up");
    }
    let words = note.label.words();
    if !words.is_empty() {
        who.push_str(&format!(" · {words}"));
    }
    who
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn notes_that_tools_leave_in_comments_are_not_shown() {
        assert_eq!(plain("One.\n<!-- a tool -->\nTwo."), "One.\n\nTwo.");
        assert_eq!(plain("<!-- never closed"), "");
        assert_eq!(plain("  "), "");
    }
}
