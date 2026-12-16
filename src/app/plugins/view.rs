//! How the plugins page looks: the agents' sums, then a row per plugin,
//! the open one with its parts, grants, flags and buttons.

use iced::widget::{Column, Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::plugins::read::Status;
use crate::plugins::{Row, thousands};
use crate::style::{self, size, space};

use super::{Message, PluginsMessage, PluginsPane};

pub(super) fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

pub(super) fn meta<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

pub(super) fn send(id: u64, message: PluginsMessage) -> Message {
    Message::Plugins(id, message)
}

pub(super) fn press<'a>(
    words: &'a str,
    message: Option<Message>,
) -> iced::widget::Button<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::secondary)
        .on_press_maybe(message)
}

fn heading<'a>(name: &'a str, note: String) -> Element<'a, Message> {
    let line = row![
        text(name).size(size::HEADING).font(style::ui_strong()),
        meta(note)
    ]
    .spacing(space::L)
    .align_y(Alignment::End);
    container(line)
        .padding(Padding::default().top(space::XL))
        .into()
}

impl PluginsPane {
    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let read = match (&self.read_at, self.reading.is_empty()) {
            (_, false) => String::from("Reading..."),
            (Some(at), true) => format!("Read at {at}"),
            (None, true) => String::new(),
        };
        let refresh = button(label("Refresh").style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::quiet)
            .on_press_maybe(
                self.reading
                    .is_empty()
                    .then_some(send(id, PluginsMessage::Refresh)),
            );
        let head = row![
            meta(
                "What each agent's CLI says it has installed. Every token figure is that CLI's own."
            ),
            Space::new().width(Length::Fill),
            meta(read),
            refresh
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let mut body = column![head, self.agents()].spacing(space::XS);
        if let Some(refused) = &self.refused {
            body = body.push(meta(format!(
                "[plugins] in settings.toml was not used: {refused}"
            )));
        }
        let (own, rest): (Vec<&Row>, Vec<&Row>) = self.rows.iter().partition(|row| row.own);
        if !own.is_empty() {
            let note = format!("marketplace or author: {}", self.own.join(", "));
            body = body.push(heading("Your own", note));
            body = own
                .into_iter()
                .fold(body, |body, row| self.row(id, body, row));
        }
        if !rest.is_empty() {
            let note = String::from("most tokens each turn first");
            body = body.push(heading("Installed", note));
            body = rest
                .into_iter()
                .fold(body, |body, row| self.row(id, body, row));
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    /// A line per agent: how many plugins, and what switching them off saves.
    fn agents(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(space::S);
        for read in &self.reads {
            let name = label(read.agent.label())
                .font(style::ui_medium())
                .width(140);
            let line: Element<'_, Message> = match &read.status {
                Status::Read => {
                    let sum = self.sums.iter().find(|sum| sum.agent == read.agent);
                    label(sum.map(|sum| sum.words()).unwrap_or_default()).into()
                }
                Status::NotInstalled => meta("Not installed.").into(),
                Status::NoListCommand => {
                    meta("Its CLI has no command that lists plugins, so none are shown.").into()
                }
                Status::Failed(said) => column![
                    label("Could not be read. It said:").style(style::bad),
                    container(text(said.as_str()).size(size::META).font(style::mono()))
                        .padding(Padding::from([space::S, space::L]))
                        .width(Length::Fill)
                        .style(style::well_bad)
                ]
                .spacing(space::XS)
                .into(),
            };
            let mut line = column![line].spacing(space::XXS);
            for note in &read.notes {
                line = line.push(meta(note.as_str()));
            }
            lines = lines.push(row![name, line].spacing(space::L));
        }
        container(lines)
            .padding(Padding::default().top(space::M))
            .into()
    }

    fn row<'a>(&'a self, id: u64, body: Column<'a, Message>, row: &'a Row) -> Column<'a, Message> {
        let open = self.open.as_ref() == Some(&row.key);
        let versions: Vec<String> = row
            .plugins
            .iter()
            .map(|p| {
                format!(
                    "{} {}",
                    p.agent.label(),
                    p.version.as_deref().unwrap_or("(no version)")
                )
            })
            .collect();
        let mut line = row![
            label(row.name()).font(style::ui_medium()),
            meta(versions.join(" · ")),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        if row.versions_differ() {
            line = line.push(text("versions differ").size(size::META).style(style::wait));
        }
        let flags = row.flags();
        if flags > 0 {
            let words = match flags {
                1 => String::from("1 thing to look at"),
                n => format!("{n} things to look at"),
            };
            line = line.push(text(words).size(size::META).style(style::wait));
        }
        let tokens = match row.tokens() {
            Some(tokens) => format!("~{} tokens a turn", thousands(tokens)),
            None => String::from("tokens: not given"),
        };
        let off = row.plugins.iter().all(|p| p.enabled == Some(false));
        line = line
            .push(Space::new().width(Length::Fill))
            .push(meta(tokens).font(style::mono()))
            .push(meta(if off { "off" } else { "on" }));
        let body = body.push(
            button(line)
                .width(Length::Fill)
                .padding(Padding::from([space::S, space::L]))
                .style(style::list_row(open))
                .on_press(send(id, PluginsMessage::Open(row.key.clone()))),
        );
        match open {
            true => body.push(self.opened(id, row)),
            false => body,
        }
    }
}
