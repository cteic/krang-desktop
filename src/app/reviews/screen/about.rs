//! What a change is about: the next step, what is known before a merge,
//! the lines worth a second look, and what its author wrote.

use iced::widget::{Column, button, column, container, markdown, row, scrollable, text};
use iced::{Element, Length, Padding};

use crate::style::diff::PAGE;
use crate::style::{self, Mode, size, space};

use super::super::{Message, ReviewsMessage, label, quiet};
use super::{Act, Screen, ScreenMessage, Work};

/// The most lines worth a second look that are listed.
const CHECKS: usize = 12;

fn title<'a>(words: &'a str) -> Element<'a, Message> {
    container(label(words).font(style::ui_strong()))
        .padding(Padding::default().top(space::M))
        .into()
}

impl Screen {
    /// What to do next, in words.
    fn next(&self, id: u64) -> Element<'_, Message> {
        let left = self.tally();
        match self.unread() {
            Some(at) => {
                let words = match left.viewed {
                    0 => String::from("Start reading"),
                    _ => format!("Go on: {} left", left.files - left.viewed),
                };
                button(label(words).style(style::inherit))
                    .padding(Padding::from([space::XS, space::XL]))
                    .style(style::primary)
                    .on_press(self.send(id, ScreenMessage::Show(Some(at))))
                    .into()
            }
            None => row![
                label("You have viewed every file."),
                self.press(id, "Next review", Act::Pull(1)),
            ]
            .spacing(space::L)
            .align_y(iced::Center)
            .into(),
        }
    }

    fn checks<'a>(&'a self, id: u64, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let mut found = Vec::new();
        for (at, entry) in self.entries.iter().enumerate() {
            found.extend(entry.checks.iter().map(|(line, why)| (at, *line, *why)));
        }
        if found.is_empty() {
            return body;
        }
        body = body.push(title("Worth a second look"));
        body = body.push(quiet(
            "Found by looking for words that switch a check off or hide a failure. Nothing here is proof of a fault, and a clean list is no proof that all is well.",
        ));
        for (at, line, why) in found.iter().take(CHECKS) {
            let file = &self.entries[*at].file;
            let number = file.lines().nth(*line).and_then(|it| it.new.or(it.old));
            let place = format!("{}:{}", file.path, number.unwrap_or_default());
            let words = row![
                text(place)
                    .size(size::META)
                    .font(style::mono())
                    .style(style::inherit),
                text(*why).size(size::META).style(style::inherit)
            ];
            body = body.push(
                button(words.spacing(space::L))
                    .padding(Padding::from([space::XXS, space::S]))
                    .style(style::link)
                    .on_press(self.send(id, ScreenMessage::Find(*at, *line))),
            );
        }
        if found.len() > CHECKS {
            body = body.push(quiet(format!("and {} more", found.len() - CHECKS)));
        }
        body
    }

    pub(super) fn about(&self, id: u64, mode: Mode) -> Element<'_, Message> {
        let (head, base) = self.target.branches();
        let short: String = self.record.head.chars().take(7).collect();
        let from = self.target.origin(self.remote);
        let mut body = column![
            text(self.target.title())
                .size(size::SUBTITLE)
                .font(style::ui_strong()),
            quiet(format!("{head} into {base} · commit {short}, {from}")),
            self.next(id),
        ]
        .spacing(space::M)
        .max_width(PAGE);
        let from = match (&self.target.change, &self.target.read) {
            (Work::Pull(_), Some(at)) => format!("What GitHub says was read at {at}. "),
            _ => String::new(),
        };
        body = body
            .push(title("What is known before a merge"))
            .push(quiet(format!(
                "{from}Press a line to open where it came from.",
            )));
        body = self.known(id, body);
        body = self.checks(id, body);
        if let Work::Pull(pull) = &self.target.change {
            body = body.push(title("What its author wrote"));
            body = match self.words.is_empty() {
                true => body.push(quiet("Nothing.")),
                false => {
                    let settings = style::prose(mode, true, size::BODY);
                    let words = markdown::view(&self.words, settings);
                    body.push(words.map(move |url| {
                        Message::Reviews(id, ReviewsMessage::Open(url.to_string()))
                    }))
                }
            };
            let open = ReviewsMessage::Open(pull.url.clone());
            let open = button(label("Open on GitHub").style(style::inherit))
                .padding(Padding::from([space::XS, space::L]))
                .style(style::secondary)
                .on_press(Message::Reviews(id, open));
            let write = self.press(id, "Write a review", Act::Review);
            body = body.push(row![write, open].spacing(space::M));
        }
        scrollable(container(body).padding(space::XL))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }
}
