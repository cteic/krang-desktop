//! The list of files beside the diff.

use iced::widget::{Space, button, column, container, keyed_column, row, scrollable, text};
use iced::{Element, Length, Padding};

use crate::app::editor::tree::window;
use crate::review::marks::Mark;
use crate::style::diff::FILE_ROW;
use crate::style::{self, Step, Tone, size, space};

use super::super::{Message, quiet};
use super::{Entry, Screen, ScreenMessage};

/// The scrollable the list is in.
pub fn list_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("review-files-{id}"))
}

/// What a file's second line says before its folder.
fn state(entry: &Entry) -> Option<(&'static str, Tone)> {
    match (entry.folded, entry.mark) {
        (_, Mark::Changed) => Some(("changed since", Tone::Wait)),
        (Some(why), _) => Some((why, Tone::Muted)),
        (None, Mark::Viewed) => Some(("viewed", Tone::Muted)),
        (None, Mark::Unread) if !entry.checks.is_empty() => Some(("look twice", Tone::Wait)),
        (None, Mark::Unread) => None,
    }
}

impl Screen {
    pub(super) fn list(&self, id: u64) -> Element<'_, Message> {
        let about = button(
            text("What it is about")
                .size(size::LABEL)
                .style(style::inherit),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::L]))
        .style(style::list_row(self.at.is_none()))
        .on_press(self.send(id, ScreenMessage::Show(None)));
        // Near enough for which rows to build: the button above the list
        // only means that one more is built than can be seen.
        let view = window(
            self.entries.len(),
            FILE_ROW,
            self.listed,
            self.bounds.height,
        );
        let space = |rows: usize| Space::new().height(rows as f32 * FILE_ROW);
        let (before, after) = (view.start, self.entries.len() - view.end);
        let files = keyed_column(view.map(|at| (at, self.listing(id, at))));
        let files = column![space(before), files, space(after)];
        let send = super::fetch::wrap(id, self.serial);
        let list = scrollable(files)
            .id(list_id(id))
            .on_scroll(move |view| send(ScreenMessage::Listed(view.absolute_offset().y)))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill);
        column![about, list]
            .spacing(space::XS)
            .padding(Padding::from([space::S, space::S]))
            .into()
    }

    fn listing(&self, id: u64, at: usize) -> Element<'_, Message> {
        let entry = &self.entries[at];
        let selected = self.at == Some(at);
        let (folder, name) = match entry.file.path.rsplit_once('/') {
            Some((folder, name)) => (folder, name),
            None => ("", entry.file.path.as_str()),
        };
        // On the fill of the chosen row a quiet colour does not read.
        let tone = |tone: Tone| match selected {
            true => style::inherit,
            false => style::toned(tone),
        };
        let step = match (entry.mark, entry.folded) {
            (Mark::Viewed, _) => Step::Done,
            (Mark::Changed, _) => Step::Running,
            (Mark::Unread, _) => Step::Quiet,
        };
        let passed = entry.mark == Mark::Viewed || entry.folded.is_some();
        let title = text(name)
            .size(size::LABEL)
            .font(if passed {
                style::ui()
            } else {
                style::ui_strong()
            })
            .wrapping(text::Wrapping::None)
            .style(match passed {
                true => tone(Tone::Muted),
                false => style::inherit,
            });
        let count = |words: String, colour: Tone| text(words).size(size::META).style(tone(colour));
        let mut second = row![].spacing(space::M);
        if let Some((words, colour)) = state(entry) {
            second = second.push(count(words.to_string(), colour));
        }
        let place = quiet(style::clip_start(folder, 34)).wrapping(text::Wrapping::None);
        second = second.push(place.style(tone(Tone::Muted)));
        let first = row![
            container(title).width(Length::Fill).clip(true),
            count(format!("+{}", entry.file.added()), Tone::Ok),
            count(format!("-{}", entry.file.removed()), Tone::Bad),
        ]
        .spacing(space::S)
        .align_y(iced::Center);
        let words = column![first, container(second).width(Length::Fill).clip(true)];
        let line = row![style::dot(step), words]
            .spacing(space::M)
            .align_y(iced::Center);
        button(container(line).center_y(Length::Fill))
            .width(Length::Fill)
            .height(FILE_ROW)
            .padding(Padding::from([space::NONE, space::M]).right(space::L))
            .style(style::list_row(selected))
            .on_press(self.send(id, ScreenMessage::Show(Some(at))))
            .into()
    }
}
