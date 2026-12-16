//! The open file and the file on disk: reading, saving, and what happens
//! when something else changed the file in between.
//!
//! The pane keeps the text it last read or wrote. A save compares that with
//! the disk first. When they differ and there are unsaved edits, nothing is
//! written: the pane says so, and the person chooses.

use iced::widget::{button, column, container, row, text, text_editor};
use iced::{Element, Length, Padding};

use crate::app::Message;
use crate::style::{self, size, space};
use crate::vault::frontmatter;

use super::{Cursor, EditorMessage, EditorPane, Position, history, note_text};

/// Why the edits in the pane are not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// The file holds text this pane has never read.
    Changed,
    /// The file is no longer there.
    Gone,
}

/// The file's text, or `None` when there is no file.
fn read(file: &std::path::Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl EditorPane {
    /// Saves the edits, when there are any and the file is as this pane
    /// last saw it. Returns the file's text when it is new to the index.
    pub fn save_now(&mut self) -> Option<(String, String)> {
        self.close_group();
        if !self.dirty {
            return self.catch_up();
        }
        let path = self.path.clone()?;
        let mine = note_text(&self.content);
        match read(&self.absolute(&path)) {
            // Something else wrote the same text.
            Ok(Some(disk)) if disk == mine => Some(self.settle(path, mine)),
            Ok(disk) if disk == self.disk => self.write(path, mine),
            Ok(disk) => {
                self.conflict = Some(disk.map_or(Conflict::Gone, |_| Conflict::Changed));
                None
            }
            Err(error) => {
                self.error = Some(format!("Could not save {path}: {error}"));
                None
            }
        }
    }

    fn write(&mut self, path: String, text: String) -> Option<(String, String)> {
        match std::fs::write(self.absolute(&path), &text) {
            Ok(()) => Some(self.settle(path, text)),
            Err(error) => {
                self.error = Some(format!("Could not save {path}: {error}"));
                None
            }
        }
    }

    /// The pane and the disk now hold the same text.
    fn settle(&mut self, path: String, text: String) -> (String, String) {
        self.dirty = false;
        self.conflict = None;
        self.error = None;
        self.size = text.len();
        self.front = frontmatter::parse(&text);
        self.refresh_preview(&text);
        self.disk = Some(text.clone());
        (path, text)
    }

    /// Takes a change made on disk since the file was read. With unsaved
    /// edits in the pane it only says that the file changed. Returns the new
    /// text for the index.
    pub fn catch_up(&mut self) -> Option<(String, String)> {
        let path = self.path.clone()?;
        let Ok(disk) = read(&self.absolute(&path)) else {
            return None;
        };
        if disk == self.disk {
            return None;
        }
        match disk {
            _ if self.dirty => {
                let seen = disk.map_or(Conflict::Gone, |_| Conflict::Changed);
                self.conflict = Some(seen);
                None
            }
            Some(text) => {
                self.show_text(&text);
                self.history = history::History::default();
                Some(self.settle(path, text))
            }
            None => {
                self.error = Some(format!("{path} is no longer on disk"));
                None
            }
        }
    }

    /// Puts new text in the editor and keeps the cursor near where it was.
    fn show_text(&mut self, text: &str) {
        let Position { line, column } = self.content.cursor().position;
        self.content = text_editor::Content::with_text(text);
        self.preview_stale = true;
        self.find = None;
        self.completion = None;
        let line = line.min(self.content.line_count().saturating_sub(1));
        let column = self.content.line(line).map_or(0, |found| {
            let mut column = column.min(found.text.len());
            while !found.text.is_char_boundary(column) {
                column -= 1;
            }
            column
        });
        self.content.move_to(Cursor {
            position: Position { line, column },
            selection: None,
        });
    }

    /// The person chose their edits over the file on disk.
    pub(super) fn keep_mine(&mut self) -> Option<(String, String)> {
        self.conflict.take()?;
        self.close_group();
        let path = self.path.clone()?;
        let mine = note_text(&self.content);
        self.write(path, mine)
    }

    /// The person chose the file on disk. Undo brings their edits back.
    pub(super) fn take_disk(&mut self) -> Option<(String, String)> {
        let path = self.path.clone()?;
        self.close_group();
        let text = match read(&self.absolute(&path)) {
            Ok(Some(text)) => text,
            Ok(None) => {
                self.conflict = Some(Conflict::Gone);
                return None;
            }
            Err(error) => {
                self.error = Some(format!("Could not read {path}: {error}"));
                return None;
            }
        };
        if let Some(change) = history::diff(&note_text(&self.content), &text) {
            self.history.record(change);
        }
        self.show_text(&text);
        Some(self.settle(path, text))
    }

    /// The edits that no save has taken, for a copy when the pane closes.
    pub fn unsaved(&self) -> Option<(&str, String)> {
        let path = self.path.as_deref().filter(|_| self.dirty)?;
        Some((path, note_text(&self.content)))
    }

    /// Says that the file changed under unsaved edits, and asks which to keep.
    pub(super) fn conflict_view(&self, id: u64) -> Option<Element<'_, Message>> {
        let (said, keep) = match self.conflict? {
            Conflict::Changed => (
                "This file changed on disk while you were editing. Your edits are not saved.",
                "Keep my edits",
            ),
            Conflict::Gone => (
                "This file is no longer on disk. Your edits are not saved.",
                "Write it again",
            ),
        };
        let act = |label: &'static str, message: EditorMessage| {
            button(text(label).size(size::LABEL).style(style::inherit))
                .padding(Padding::from([space::S, space::L]))
                .style(style::secondary)
                .on_press(Message::Editor(id, message))
        };
        let mut choices = row![act(keep, EditorMessage::KeepMine)].spacing(space::M);
        if self.conflict == Some(Conflict::Changed) {
            choices = choices.push(act("Use the file on disk", EditorMessage::TakeDisk));
        }
        let card = container(column![text(said).size(size::BODY), choices].spacing(space::M))
            .padding(Padding::from([space::L, space::XL]))
            .width(Length::Fill)
            .style(style::notice);
        Some(
            container(card)
                .padding(Padding::from([space::NONE, space::XL]).bottom(space::M))
                .into(),
        )
    }
}

#[cfg(test)]
#[path = "disk_tests.rs"]
mod tests;
