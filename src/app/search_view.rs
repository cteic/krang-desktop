//! How the Search chats panel is drawn: the query, the filters, a line
//! that says what is happening, and the results with their words marked.

use iced::widget::{
    Space, button, column, container, mouse_area, rich_text, row, scrollable, span, text,
    text_input,
};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::chat_search::Marked;
use crate::shell::chat_search::scan::{Hit, SourceFilter, Speaker};
use crate::shell::history;
use crate::shell::ledger;
use crate::style::{self, measure, size, space};

use super::search::{SEARCH_INPUT, SEARCH_LIST, SHOWN, Search, SearchMessage};
use super::sessions::HIDDEN_TITLE;
use super::shortcuts::Action;
use super::{App, Message};

/// When a chat last changed, in words.
pub fn when(updated: u64, now: u64) -> String {
    let entry = history::Entry {
        updated,
        ..history::Entry::default()
    };
    let group = history::grouped(&[entry], now)
        .first()
        .map_or("Older", |(group, _)| *group);
    let days = now.saturating_sub(updated) / 86_400;
    match group {
        "Older" if days >= 365 => String::from("Over a year ago"),
        "Older" => format!("{} months ago", (days / 30).max(1)),
        "This week" | "This month" => format!("{days} days ago"),
        other => String::from(other),
    }
}

/// A result's line with its matches marked.
fn line<'a>(marked: &'a Marked, mode: style::Mode) -> Element<'a, Message> {
    let tokens = mode.tokens();
    let spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = marked
        .parts
        .iter()
        .map(|(part, matched)| match matched {
            true => span(part.as_str())
                .color(tokens.ink)
                .background(tokens.accent_soft)
                .border(iced::border::rounded(style::radius::XS)),
            false => span(part.as_str()),
        })
        .collect();
    rich_text(spans).size(size::LABEL).into()
}

impl App {
    fn result_row<'a>(&self, index: usize, hit: &'a Hit, selected: bool) -> Element<'a, Message> {
        let entry = &hit.entry;
        let title = match hit.hidden() {
            true => HIDDEN_TITLE,
            false => entry.title.as_str(),
        };
        let project = entry.project.as_deref().unwrap_or("Home");
        let about = match &entry.origin {
            Some(origin) => format!(
                "{project} · {}",
                crate::shell::import::imported_from(origin.source, origin.began)
            ),
            None => format!("{project} · {}", entry.agent.label()),
        };
        let head = row![
            container(
                text(title)
                    .size(size::BODY)
                    .font(style::ui_medium())
                    .style(if hit.hidden() {
                        style::muted
                    } else {
                        style::inherit
                    })
                    .wrapping(text::Wrapping::None)
            )
            .width(Length::Fill)
            .clip(true),
            text(when(entry.updated, ledger::now_seconds()))
                .size(size::META)
                .style(style::muted)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        let said: Element<'a, Message> = match &hit.line {
            Some(marked) => line(marked, self.mode),
            None => text("Held to this Mac. Show held chats to read what matched.")
                .size(size::LABEL)
                .style(style::muted)
                .into(),
        };
        button(
            column![head, text(about).size(size::META).style(style::muted), said]
                .spacing(space::XS),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::M, space::L]))
        .style(style::choice(selected))
        .on_press(Message::Search(SearchMessage::Open(Some(index))))
        .into()
    }

    pub(super) fn search_view<'a>(&'a self, search: &'a Search) -> Element<'a, Message> {
        let say = |message| Message::Search(message);
        let query = text_input("Search chats: type words said in one", &search.typed)
            .id(SEARCH_INPUT)
            .size(size::QUERY)
            .padding(space::NONE)
            .style(style::bare_input)
            .on_input(move |typed| say(SearchMessage::Typed(typed)))
            .on_submit(say(SearchMessage::Open(None)));
        let toggle = |label: &'a str, on: bool, message: SearchMessage| {
            button(text(label).size(size::META).style(style::inherit))
                .padding(Padding::from([space::XXS, space::M]))
                .style(style::toggle(on))
                .on_press(say(message))
                .into()
        };
        let mut filters: Vec<Element<'a, Message>> = Vec::new();
        if search.here.is_some() {
            filters.push(toggle(
                "This project",
                search.only_here,
                SearchMessage::OnlyHere(true),
            ));
            filters.push(toggle(
                "Every project",
                !search.only_here,
                SearchMessage::OnlyHere(false),
            ));
            filters.push(Space::new().width(space::L).into());
        }
        filters.push(toggle(
            "Any agent",
            search.agent.is_none(),
            SearchMessage::Agent(None),
        ));
        for agent in &search.agents {
            let on = search.agent == Some(*agent);
            filters.push(toggle(
                agent.label(),
                on,
                SearchMessage::Agent(Some(*agent)),
            ));
        }
        filters.push(Space::new().width(space::L).into());
        for (label, speaker) in [
            ("Anyone", Speaker::Anyone),
            ("Me", Speaker::Me),
            ("The agent", Speaker::Agent),
        ] {
            filters.push(toggle(
                label,
                search.speaker == speaker,
                SearchMessage::Speaker(speaker),
            ));
        }
        if !search.sources.is_empty() {
            filters.push(Space::new().width(space::L).into());
            let mut choices = vec![
                ("Any source", SourceFilter::Anywhere),
                ("Krang Desktop", SourceFilter::Here),
            ];
            choices.extend(
                search
                    .sources
                    .iter()
                    .map(|source| (source.label(), SourceFilter::Imported(*source))),
            );
            for (label, from) in choices {
                filters.push(toggle(
                    label,
                    search.from == from,
                    SearchMessage::From(from),
                ));
            }
        }
        if search.has_noise {
            filters.push(Space::new().width(space::L).into());
            filters.push(toggle(
                "Show noise",
                search.show_noise,
                SearchMessage::Noise(!search.show_noise),
            ));
        }
        let held = search.hits().iter().any(Hit::hidden);
        if held || search.reveal_held {
            filters.push(Space::new().width(space::L).into());
            filters.push(toggle(
                "Show held chats",
                search.reveal_held,
                SearchMessage::Reveal(!search.reveal_held),
            ));
        }
        let rows: Vec<Element<'a, Message>> = search
            .hits()
            .iter()
            .take(SHOWN)
            .enumerate()
            .map(|(index, hit)| self.result_row(index, hit, index == search.selected))
            .collect();
        let mut body = column![
            container(query).padding(Padding::from([space::L, space::XL])),
            container(row(filters).spacing(space::XS).wrap())
                .padding(Padding::from([space::NONE, space::XL]).bottom(space::M)),
            style::hline(),
            container(text(search.status()).size(size::META).style(style::muted))
                .padding(Padding::from([space::M, space::XL])),
        ];
        if !rows.is_empty() {
            body = body.push(
                scrollable(column(rows).spacing(space::XXS).padding(space::S))
                    .id(SEARCH_LIST)
                    .direction(style::scroll_direction())
                    .style(style::scrollbar),
            );
        }
        let footer = [("Enter", "open"), ("Up, Down", "choose"), ("Esc", "close")]
            .into_iter()
            .fold(row![].spacing(space::XL), |footer, (key, action)| {
                footer.push(
                    row![
                        text(key)
                            .font(style::mono())
                            .size(size::META)
                            .style(style::muted),
                        text(action).size(size::META).style(style::muted)
                    ]
                    .spacing(space::S),
                )
            });
        body = body
            .push(style::hline())
            .push(container(footer).padding(Padding::from([space::M, space::XXL])));
        let panel = container(body)
            .width(measure::READING)
            .padding(measure::OUTLINE)
            .style(style::overlay_panel);
        mouse_area(style::overlay(panel.into(), measure::OVERLAY_TOP))
            .on_press(Message::Shortcut(Action::Escape))
            .into()
    }
}
