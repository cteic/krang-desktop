//! How the review screen is drawn: what is read on top, the files at the
//! left, the diff, and the keys along the bottom. Only the rows in view
//! are built.

use iced::widget::{Space, button, center, column, container, row};
use iced::widget::{stack, text};
use iced::{Element, Length, Padding};

use crate::app::probe::probe;
use crate::chat::Agent;
use crate::review::diff::Change;
use crate::review::marks::Mark;
use crate::style::diff::{self as look};
use crate::style::{self, Mode, Tone, size, space};

use super::super::{Message, label, quiet};
use super::fetch::wrap;
use super::keys::NAMED;
use super::{Act, Entry, Loaded, Screen, ScreenMessage};

impl Screen {
    fn switch<'a>(&self, id: u64, words: String, on: bool, act: Act) -> Element<'a, Message> {
        button(text(words).size(size::META).style(style::inherit))
            .padding(Padding::from([space::XXS, space::M]))
            .style(style::toggle(on))
            .on_press(self.send(id, ScreenMessage::Act(act)))
            .into()
    }

    /// What is being read, how far it is read, and how it is shown.
    fn head(&self, id: u64) -> Element<'_, Message> {
        let back = button(label("Queue").style(style::inherit))
            .padding(Padding::from([space::XXS, space::M]))
            .style(style::quiet)
            .on_press(self.send(id, ScreenMessage::Act(Act::Back)));
        let title = text(self.target.title())
            .size(size::HEADING)
            .font(style::ui_strong())
            .wrapping(text::Wrapping::None);
        let mut first = row![back, container(title).width(Length::Fill).clip(true)];
        if let Some((at, of)) = self.target.place {
            first = first.push(quiet(format!("{at} of {of} in its stack")));
        }
        let mut second = row![quiet(self.progress())];
        second = second.push(Space::new().width(Length::Fill));
        let changed = self.entries.iter().any(|entry| entry.mark == Mark::Changed);
        if changed || self.since {
            let words = String::from("Only what is new");
            second = second.push(self.switch(id, words, self.since, Act::Since));
        }
        if self.may_split() {
            let words = String::from("Side by side");
            second = second.push(self.switch(id, words, self.split, Act::Split));
        }
        second = second.push(self.switch(id, String::from("Files"), self.files, Act::Files));
        let first = first.spacing(space::M).align_y(iced::Center);
        let second = second.spacing(space::M).align_y(iced::Center);
        column![first, second].spacing(space::XS).into()
    }

    /// How much is read, as `2 of 5 files, 40 of 210 lines read`.
    pub(super) fn progress(&self) -> String {
        match self.loaded {
            Loaded::Reading => return String::from("Reading the diff..."),
            Loaded::Failed(_) => return String::from("Not read"),
            Loaded::Ready => {}
        }
        let tally = self.tally();
        let folded = self.entries.len() - tally.files;
        let mut words = format!(
            "{} of {} files viewed, {} of {} lines",
            tally.viewed, tally.files, tally.read, tally.lines
        );
        if folded > 0 {
            words.push_str(&format!(" · {folded} folded, not counted"));
        }
        words
    }

    fn keys(&self) -> Element<'_, Message> {
        let named = NAMED.iter().map(|(keys, what)| {
            row![
                text(*keys).size(size::META).font(style::mono()),
                quiet(*what)
            ]
            .spacing(space::XS)
            .into()
        });
        let keys = row(named).spacing(space::XL).wrap();
        match &self.said {
            Some(said) => column![label(said.as_str()).style(style::bad), keys].into(),
            None => keys.into(),
        }
    }

    pub fn view(&self, id: u64, available: &[Agent], mode: Mode) -> Element<'_, Message> {
        let body: Element<'_, Message> = match &self.loaded {
            Loaded::Reading => center(label("Reading the diff...").style(style::muted)).into(),
            Loaded::Failed(error) => center(
                column![
                    label("The diff could not be read.").font(style::ui_strong()),
                    label(error.as_str()).style(style::bad),
                    quiet("Go back to the queue and press Refresh, then open it again."),
                ]
                .spacing(space::M),
            )
            .padding(space::XL)
            .into(),
            Loaded::Ready => self.ready(id, mode),
        };
        let edge = Padding::from([space::S, space::L]);
        let mut page = column![
            container(self.head(id)).padding(edge),
            style::hline(),
            // The probe reports how much room the body has.
            stack![
                probe(move |bounds| wrap(id, self.serial)(ScreenMessage::Bounds(bounds))),
                body
            ]
            .height(Length::Fill),
        ];
        if let Some(dock) = self.dock(id, available) {
            page = page.push(style::hline()).push(dock);
        }
        page.push(style::hline())
            .push(container(self.keys()).padding(edge))
            .into()
    }

    fn ready(&self, id: u64, mode: Mode) -> Element<'_, Message> {
        if let Some(posting) = &self.posting {
            return self.post_page(id, posting);
        }
        let page = match self.entry() {
            Some(entry) => self.file(id, mode, entry),
            None => self.about(id, mode),
        };
        match (self.files, self.narrow()) {
            (true, false) => row![
                container(self.list(id)).width(look::FILES - style::measure::LINE),
                style::vline(),
                container(page).width(Length::Fill)
            ]
            .into(),
            (true, true) => self.list(id),
            (false, _) => page,
        }
    }

    /// One file: its name and its state, then its diff.
    fn file<'a>(&'a self, id: u64, mode: Mode, entry: &'a Entry) -> Element<'a, Message> {
        let name = text(entry.file.path.as_str())
            .size(size::MONO)
            .font(style::mono_strong())
            .wrapping(text::Wrapping::None);
        let viewed = match entry.mark {
            Mark::Viewed => "Viewed",
            _ => "Mark viewed",
        };
        let first = row![
            container(name).width(Length::Fill).clip(true),
            text(format!("+{}", entry.file.added()))
                .size(size::META)
                .style(style::ok),
            text(format!("-{}", entry.file.removed()))
                .size(size::META)
                .style(style::bad),
            self.talks(id),
            self.press(id, viewed, Act::Viewed),
        ];
        let mut head = column![first.spacing(space::M).align_y(iced::Center)];
        let notes = notes(entry, self.since);
        if !notes.is_empty() {
            let notes = notes.into_iter().map(|(words, tone)| {
                text(words)
                    .size(size::META)
                    .style(style::toned(tone))
                    .into()
            });
            head = head.push(row(notes).spacing(space::XL).wrap());
        }
        let body = match entry.folded.filter(|_| !self.page.unfolded) {
            Some(why) => self.folded(id, entry, why),
            None => self.rows(id, mode),
        };
        column![
            container(head).padding(Padding::from([space::XS, space::L])),
            style::hline(),
            body
        ]
        .into()
    }

    /// A file nobody wrote: why it is folded, and a way to read it.
    fn folded<'a>(&self, id: u64, entry: &Entry, why: &'a str) -> Element<'a, Message> {
        let mut words = column![label(why).font(style::ui_strong())]
            .spacing(space::M)
            .align_x(iced::Center);
        words = words.push(quiet(
            "Folded, and not counted as left to read. The name of the file says nobody wrote it by hand.",
        ));
        if !entry.file.hunks.is_empty() {
            words = words.push(self.press(id, "Show it", Act::Open));
        }
        center(words).padding(space::XL).into()
    }
}

/// What is said under a file's name, when there is anything to say.
fn notes(entry: &Entry, since: bool) -> Vec<(String, Tone)> {
    let file = &entry.file;
    let mut notes = Vec::new();
    match (file.change, &file.was) {
        (Change::Added, _) => notes.push((String::from("new file"), Tone::Muted)),
        (Change::Deleted, _) => notes.push((String::from("deleted"), Tone::Bad)),
        (Change::Renamed, Some(was)) => notes.push((format!("moved from {was}"), Tone::Muted)),
        (Change::Copied, Some(was)) => notes.push((format!("copied from {was}"), Tone::Muted)),
        _ => {}
    }
    if let Some((was, now)) = &file.mode {
        notes.push((format!("file mode {was} to {now}"), Tone::Wait));
    }
    if let Some((fresh, gone)) = &entry.fresh {
        let new = fresh.iter().filter(|new| **new).count();
        let mut words = match (new, gone) {
            (0, 0) => {
                String::from("changed since you viewed it: the same lines, around other code")
            }
            _ => format!("changed since you viewed it: {new} new"),
        };
        if *gone > 0 {
            words.push_str(&format!(", {gone} you read are gone"));
        }
        notes.push((words, Tone::Wait));
    } else if since && entry.mark == Mark::Viewed {
        notes.push((String::from("nothing new since you viewed it"), Tone::Muted));
    }
    let mut reasons: Vec<&str> = entry.checks.iter().map(|(_, why)| *why).collect();
    reasons.dedup();
    if !reasons.is_empty() {
        notes.push((format!("look twice: {}", reasons.join(", ")), Tone::Wait));
    }
    notes
}
