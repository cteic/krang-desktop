//! What each message does to the review screen.

use iced::Task;
use iced::widget::button;
use iced::widget::operation::scroll_to;
use iced::widget::scrollable::AbsoluteOffset;

use crate::review::marks::Mark;
use crate::review::source::Reading;
use crate::style::diff::ROW;
use crate::style::{self, space};

use super::super::{Message, label};
use super::fetch::wrap;
use super::sheet::{Item, Sheet};
use super::{Act, Dock, Entry, Loaded, Page, Screen, ScreenMessage, Then, Work};

/// The scrollable the diff is in.
pub fn diff_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("review-diff-{id}"))
}

impl Screen {
    pub(super) fn send(&self, id: u64, message: ScreenMessage) -> Message {
        wrap(id, self.serial)(message)
    }

    pub(super) fn press<'a>(
        &self,
        id: u64,
        words: &'a str,
        act: Act,
    ) -> iced::widget::Button<'a, Message> {
        button(label(words).style(style::inherit))
            .padding(iced::Padding::from([space::XS, space::L]))
            .style(style::secondary)
            .on_press(self.send(id, ScreenMessage::Act(act)))
    }

    pub fn update(&mut self, id: u64, message: ScreenMessage) -> (Task<Message>, Then) {
        let task = match message {
            ScreenMessage::Read(reading) => {
                let shown = self.arrived(id, &reading);
                match self.loaded {
                    Loaded::Ready => Task::batch([shown, self.ask_git(id)]),
                    _ => shown,
                }
            }
            ScreenMessage::Local(local) => {
                self.local = Some(local);
                Task::none()
            }
            ScreenMessage::Painted(path, paints) => {
                self.paints.insert(path, paints);
                Task::none()
            }
            ScreenMessage::Whole(path, whole) => {
                match (*whole).clone() {
                    Ok(lines) => {
                        self.wholes.insert(path, lines);
                    }
                    Err(error) => {
                        self.page.opened.clear();
                        self.said = Some(format!("The file could not be read: {error}"));
                    }
                }
                self.again(id)
            }
            ScreenMessage::Bounds(bounds) => {
                let columns = (self.columns(), self.splits());
                // Until the diff itself has said how high it is.
                if self.height == 0.0 || self.height > bounds.height {
                    self.height = bounds.height;
                }
                self.bounds = bounds;
                match columns == (self.columns(), self.splits()) {
                    true => Task::none(),
                    false => self.again(id),
                }
            }
            ScreenMessage::Scrolled(offset, height) => {
                (self.offset, self.height) = (offset, height);
                Task::none()
            }
            ScreenMessage::Listed(offset) => {
                self.listed = offset;
                Task::none()
            }
            ScreenMessage::Show(at) => self.show(id, at),
            ScreenMessage::Find(at, line) => {
                self.since = false;
                let shown = self.show(id, Some(at));
                let on = |row: &super::sheet::Row| match row.item {
                    Item::Line(left, right) => left == Some(line) || right == Some(line),
                    _ => false,
                };
                self.page.cursor = self.page.rows.iter().position(on).unwrap_or(0);
                Task::batch([shown, self.reveal(id, true)])
            }
            ScreenMessage::Press(row) => {
                self.page.cursor = row.min(self.page.rows.len().saturating_sub(1));
                match self.page.rows.get(row).map(|row| row.item) {
                    Some(Item::Fold(_)) => self.open(id),
                    _ => Task::none(),
                }
            }
            ScreenMessage::Talk(message) => self.talk(id, message),
            ScreenMessage::Post(message) => self.post(id, message),
            ScreenMessage::Act(act) => return self.act(id, act),
        };
        (task, Then::Stay)
    }

    fn arrived(&mut self, id: u64, reading: &Result<Reading, String>) -> Task<Message> {
        let reading = match reading {
            Ok(reading) => reading.clone(),
            Err(error) => {
                self.loaded = Loaded::Failed(error.clone());
                return Task::none();
            }
        };
        self.remote = reading.remote;
        self.record.head = reading.head;
        let entry = |file| Entry::of(file, &self.record);
        let mut entries: Vec<Entry> = reading.files.into_iter().map(entry).collect();
        // What a person should read comes first, in the order git gave.
        entries.sort_by_key(|entry| entry.folded.is_some());
        self.entries = entries;
        // A diff that was cut short must not pass for the whole change.
        if let Work::Pull(pull) = &self.target.change
            && pull.files > self.entries.len()
        {
            self.said = Some(format!(
                "GitHub says {} files changed, and this diff has only {}. Read the rest on GitHub.",
                pull.files,
                self.entries.len()
            ));
        }
        self.loaded = Loaded::Ready;
        (self.paints, self.wholes) = Default::default();
        // Back to where the person was, or else to what it is about.
        let place = self.record.file.clone();
        let line = self.record.line;
        let at = place.and_then(|path| self.entries.iter().position(|it| it.file.path == path));
        let shown = self.show(id, at);
        if let Some(row) = self.row_of((false, line)).filter(|_| at.is_some()) {
            self.page.cursor = row;
            return Task::batch([shown, self.reveal(id, true)]);
        }
        shown
    }

    /// Shows a file from its first change on, or what the change is about.
    pub(super) fn show(&mut self, id: u64, at: Option<usize>) -> Task<Message> {
        self.at = at.filter(|at| *at < self.entries.len());
        self.page = Page::default();
        self.offset = 0.0;
        let top = scroll_to(
            diff_id(id),
            AbsoluteOffset {
                x: None,
                y: Some(0.),
            },
        );
        let Some(entry) = self.entry() else {
            self.save();
            return top;
        };
        let sheet = Sheet::of(&entry.file);
        let (path, done) = (
            entry.file.path.clone(),
            self.paints.contains_key(&entry.file.path),
        );
        self.page.sheet = sheet.clone();
        self.lay_out();
        self.page.cursor = self.next_change(0, 1).unwrap_or(0);
        self.save();
        let reveal = self.reveal(id, true);
        if done {
            return Task::batch([top, reveal]);
        }
        let paint = self.colour(id, sheet, path);
        Task::batch([top, reveal, paint])
    }

    /// Lays the file out again with the line the keys are on kept where it
    /// is on the screen.
    pub(super) fn again(&mut self, id: u64) -> Task<Message> {
        let top = |screen: &Self| {
            let row = screen.page.rows.get(screen.page.cursor);
            row.map_or(0, |row| row.top) as f32 * ROW
        };
        let before = top(self);
        self.lay_out();
        self.scroll(id, self.offset + top(self) - before)
    }

    fn scroll(&mut self, id: u64, offset: f32) -> Task<Message> {
        let rows = self.page.rows.last().map_or(0, |row| row.top + row.rows);
        let most = (rows as f32 * ROW - self.height).max(0.0);
        self.offset = offset.clamp(0.0, most);
        let to = AbsoluteOffset {
            x: None,
            y: Some(self.offset),
        };
        scroll_to(diff_id(id), to)
    }

    pub fn scroll_by(&mut self, id: u64, by: f32) -> Task<Message> {
        self.scroll(id, self.offset + by)
    }

    /// Scrolls so the line the keys are on is in view. After a `leap` the
    /// line is a third of the way down, with what is around it.
    fn reveal(&mut self, id: u64, leap: bool) -> Task<Message> {
        let Some(row) = self.page.rows.get(self.page.cursor) else {
            return Task::none();
        };
        let (top, height) = (row.top as f32 * ROW, row.rows as f32 * ROW);
        let view = self.height;
        if top >= self.offset && top + height <= self.offset + view {
            return Task::none();
        }
        let target = match (leap, top < self.offset) {
            (true, _) => top - view / 3.0,
            (false, true) => top,
            (false, false) => top + height - view,
        };
        self.scroll(id, target)
    }

    /// The row where the next run of changed lines starts, going down from
    /// `from` (which may be one) or up from before it.
    fn next_change(&self, from: usize, by: i32) -> Option<usize> {
        let starts = |row: &usize| self.changes(*row) && (*row == 0 || !self.changes(*row - 1));
        match by > 0 {
            true => (from..self.page.rows.len()).find(starts),
            false => (0..from).rev().find(starts),
        }
    }

    /// The next file in a direction, without the ones that are passed over.
    fn next_file(&self, by: i32) -> Option<usize> {
        let wanted = |at: &usize| !self.passed(&self.entries[*at]);
        match (self.at, by > 0) {
            (None, true) => (0..self.entries.len()).find(wanted),
            (None, false) => None,
            (Some(at), true) => (at + 1..self.entries.len()).find(wanted),
            (Some(at), false) => (0..at).rev().find(wanted),
        }
    }

    /// The next file to read: after this one, or else from the start.
    pub(super) fn unread(&self) -> Option<usize> {
        let after = self.at.map_or(0, |at| at + 1);
        let order = (after..self.entries.len()).chain(0..after.min(self.entries.len()));
        order.into_iter().find(|at| {
            let entry = &self.entries[*at];
            entry.folded.is_none() && entry.mark != Mark::Viewed
        })
    }

    fn act(&mut self, id: u64, act: Act) -> (Task<Message>, Then) {
        self.said = None;
        if !self.reaches(act) {
            let task = match act {
                Act::Back => self.back(id),
                _ => Task::none(),
            };
            return (task, Then::Stay);
        }
        let last = self.page.rows.len().saturating_sub(1);
        let task = match act {
            Act::Back => {
                self.save();
                return (Task::none(), Then::Leave);
            }
            Act::Pull(by) => {
                self.save();
                return (Task::none(), Then::Move(by));
            }
            Act::Line(by) => {
                let here = self.page.cursor;
                self.page.cursor = here.saturating_add_signed(by as isize).min(last);
                self.reveal(id, false)
            }
            Act::Page(by) => {
                let view = self.height;
                let step = (view - 2.0 * ROW).max(ROW);
                let target = self.offset + step * by as f32;
                let scroll = self.scroll(id, target);
                // The keys go on from what is now in view.
                let top = (self.offset / ROW).ceil() as usize;
                let row = self.page.rows.partition_point(|row| row.top < top);
                self.page.cursor = row.min(last);
                scroll
            }
            Act::Change(by) => {
                let mut from = self.page.cursor;
                while by > 0 && self.changes(from) {
                    from += 1;
                }
                match self.next_change(from, by) {
                    Some(row) => {
                        self.page.cursor = row;
                        self.reveal(id, true)
                    }
                    None => Task::none(),
                }
            }
            Act::File(by) => match self.next_file(by) {
                Some(at) => self.show(id, Some(at)),
                None if by < 0 => self.show(id, None),
                None => Task::none(),
            },
            Act::About => self.show(id, None),
            Act::Viewed => {
                let viewed = self.toggle_viewed();
                match viewed {
                    // With nothing left it goes back to what the change is
                    // about, where the next step is.
                    true => self.show(id, self.unread()),
                    false => {
                        self.save();
                        self.again(id)
                    }
                }
            }
            Act::Since => {
                self.since = !self.since;
                match self.entry().is_some_and(|entry| self.passed(entry)) {
                    true => self.show(id, self.unread()),
                    false => {
                        let kept = self.again(id);
                        let here = self.page.cursor;
                        if self.fresh().is_none() || self.changes(here) {
                            return (kept, Then::Stay);
                        }
                        // The line the keys were on is not new.
                        let next = self.next_change(here, 1);
                        let next = next.or_else(|| self.next_change(here, -1));
                        self.page.cursor = next.unwrap_or(here);
                        Task::batch([kept, self.reveal(id, true)])
                    }
                }
            }
            Act::Split => {
                self.split = Some(!self.splits());
                self.again(id)
            }
            Act::Files => {
                self.files = !self.files;
                self.again(id)
            }
            Act::Open => self.open(id),
            Act::Note => self.write(id),
            Act::Ask => {
                self.dock = match (self.question(), &self.dock) {
                    (Some(_), Dock::Closed) => Dock::Ask,
                    _ => Dock::Closed,
                };
                Task::none()
            }
            Act::Review => {
                self.begin();
                Task::none()
            }
        };
        (task, Then::Stay)
    }

    /// Whether an act reaches the diff. A page or a box that is open over
    /// it takes Escape, and nothing else passes it by.
    fn reaches(&self, act: Act) -> bool {
        let asking = matches!(self.dock, Dock::Ask) && act != Act::Back;
        self.posting.is_none() && (asking || matches!(self.dock, Dock::Closed))
    }

    /// Closes what is open over the diff, when it holds no words.
    fn back(&mut self, id: u64) -> Task<Message> {
        let empty = |content: &iced::widget::text_editor::Content| content.text().trim().is_empty();
        let kept = match (&self.posting, &self.dock) {
            (Some(posting), _) => !empty(&posting.body),
            (None, Dock::Note(_, content, _)) => !empty(content),
            _ => false,
        };
        if kept {
            self.said = Some(String::from("Finish what is open first, or press Cancel."));
            return Task::none();
        }
        self.dock = Dock::Closed;
        match self.posting {
            Some(_) => self.post(id, super::PostMessage::Close),
            None => Task::none(),
        }
    }

    /// Opens the fold the keys are on, or the folded file on show.
    fn open(&mut self, id: u64) -> Task<Message> {
        let Some(entry) = self.entry() else {
            return Task::none();
        };
        if entry.folded.is_some() && !self.page.unfolded {
            self.page.unfolded = true;
            return Task::none();
        }
        let item = self.page.rows.get(self.page.cursor).map(|row| row.item);
        let Some(Item::Fold(at)) = item else {
            return Task::none();
        };
        let path = entry.file.path.clone();
        self.page.opened.insert(at);
        if self.wholes.contains_key(&path) {
            return self.again(id);
        }
        self.fetch(id, path)
    }
}
