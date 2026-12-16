//! What a change is about: what its author wrote, what GitHub says about
//! it, the lines worth a second look, and the next step.

use iced::widget::{Column, button, column, container, markdown, row, scrollable, text};
use iced::{Element, Length, Padding};

use crate::review::rules::{self, Ci};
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

    fn github<'a>(&'a self, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let Work::Pull(pull) = &self.target.change else {
            return body;
        };
        body = body.push(title("On GitHub"));
        body = body.push(match rules::ci(pull) {
            Ci::None => label("No check has reported."),
            Ci::Passed => label("Every check passed."),
            Ci::Pending => label("Checks are running.").style(style::wait),
            Ci::Failed(names) => {
                label(format!("Failed checks: {}", names.join(", "))).style(style::bad)
            }
        });
        if pull.conflicting {
            body = body.push(label("It conflicts with its base.").style(style::bad));
        }
        let open = rules::open_threads(pull);
        if open.is_empty() {
            body = body.push(label("No open thread."));
        }
        for thread in open {
            let line = thread
                .line
                .map_or_else(String::new, |line| format!(":{line}"));
            let who = rules::author(thread);
            let words = thread.excerpt.join(" / ");
            body = body.push(label(format!("{who} on {}{line}: {words}", thread.path)));
        }
        body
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
        body = self.checks(id, body);
        body = self.github(body);
        scrollable(container(body).padding(space::XL))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }
}
