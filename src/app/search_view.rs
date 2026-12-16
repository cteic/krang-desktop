//! How the Search chats panel is drawn: the query, the filters, a line
//! that says what is happening, and the keys.

use iced::widget::{Space, button, column, container, mouse_area, row, text, text_input};
use iced::{Element, Padding};

use crate::shell::chat_search::scan::Speaker;
use crate::style::{self, measure, size, space};

use super::search::{SEARCH_INPUT, Search, SearchMessage};
use super::shortcuts::Action;
use super::{App, Message};

impl App {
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
        let mut body = column![
            container(query).padding(Padding::from([space::L, space::XL])),
            container(row(filters).spacing(space::XS).wrap())
                .padding(Padding::from([space::NONE, space::XL]).bottom(space::M)),
            style::hline(),
            container(text(search.status()).size(size::META).style(style::muted))
                .padding(Padding::from([space::M, space::XL])),
        ];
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
