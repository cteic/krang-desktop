//! The sessions list: every open chat in the window with its state, most
//! urgent first. The dashboard draws it as its first section. The window
//! fills in the rows, because a pane cannot see the other panes.

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::chat::state::State;
use crate::shell::projects::name_of;
use crate::style::{self, measure, size, space};

use super::Message;
use super::chat::marker;

/// What a row shows in place of a title it must not show.
pub const HIDDEN_TITLE: &str = "Title hidden";
/// The longest last line a row shows, in characters.
pub const LAST_LINE_CHARS: usize = 96;

#[derive(Debug, Clone)]
pub enum SessionsMessage {
    /// Go to a chat: its tab comes to the front and it gets the keyboard.
    Jump(u64),
    /// Go to the most urgent chat the person is not already in.
    Urgent,
}

/// How long a chat's turn has run, or how long ago its last one ended, in
/// seconds. `Never` when no turn ran in this run of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    Running(u64),
    Ended(u64),
    Never,
}

impl Timing {
    /// Seconds since the chat last did something. A chat with no turn in
    /// this run sorts last.
    fn age(self) -> u64 {
        match self {
            Timing::Running(seconds) | Timing::Ended(seconds) => seconds,
            Timing::Never => u64::MAX,
        }
    }

    /// The time as a row shows it, to the minute.
    pub fn words(self) -> String {
        let span = |seconds: u64| match seconds / 60 {
            0 => None,
            minutes @ 1..60 => Some(format!("{minutes} min")),
            minutes => Some(format!("{} h {} min", minutes / 60, minutes % 60)),
        };
        match self {
            Timing::Running(seconds) => match span(seconds) {
                Some(span) => format!("running {span}"),
                None => String::from("running under a minute"),
            },
            Timing::Ended(seconds) => match span(seconds) {
                Some(span) => format!("ended {span} ago"),
                None => String::from("ended just now"),
            },
            Timing::Never => String::new(),
        }
    }
}

/// One open chat, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub pane: u64,
    pub state: State,
    /// The chat's title, or [`HIDDEN_TITLE`].
    pub title: String,
    pub agent: Agent,
    /// The folder of the chat's project, when it has one.
    pub project: Option<String>,
    pub timing: Timing,
    /// The last line of the last reply. None when hidden or nothing is said.
    pub last_line: Option<String>,
}

/// What the dashboard is handed: the rows, sorted.
#[derive(Debug, Clone, Default)]
pub struct Board {
    pub rows: Vec<Session>,
}

impl Board {
    /// Sorts by state, most urgent first, then by what happened last.
    pub fn new(mut rows: Vec<Session>) -> Self {
        rows.sort_by_key(|row| (row.state, row.timing.age(), row.pane));
        Self { rows }
    }

    /// How many chats are in each state, most urgent first, leaving out
    /// the states no chat is in.
    pub fn counts(&self) -> Vec<(State, usize)> {
        State::ALL
            .into_iter()
            .map(|state| {
                let count = self.rows.iter().filter(|row| row.state == state).count();
                (state, count)
            })
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    /// The chat to jump to: the most urgent one with something to report
    /// that is not `here`, the chat the person is already in.
    pub fn most_urgent(&self, here: Option<u64>) -> Option<u64> {
        self.rows
            .iter()
            .find(|row| row.state != State::Idle && Some(row.pane) != here)
            .map(|row| row.pane)
    }
}

fn quiet<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

/// A state's marker in a dot's place. An idle chat has none, and keeps
/// the room so the titles line up.
fn mark<'a>(state: State) -> Element<'a, Message> {
    match marker(state) {
        Some(step) => style::dot(step),
        None => Space::new().width(measure::DOT).into(),
    }
}

/// The count of chats in each state, in words, with each state's marker.
fn summary<'a>(board: &Board) -> Element<'a, Message> {
    let mut line = row![].spacing(space::XL).align_y(Alignment::Center);
    for (state, count) in board.counts() {
        let words = format!("{count} {}", state.label().to_lowercase());
        line = line.push(
            row![mark(state), quiet(words)]
                .spacing(space::S)
                .align_y(Alignment::Center),
        );
    }
    line.into()
}

fn session_row<'a>(session: &'a Session) -> Element<'a, Message> {
    let hidden = session.title == HIDDEN_TITLE;
    let title = text(session.title.as_str())
        .size(size::LABEL)
        .wrapping(text::Wrapping::None)
        .style(if hidden { style::muted } else { style::inherit });
    let mut said = column![title].spacing(space::XXS);
    if let Some(line) = &session.last_line {
        said = said.push(quiet(line.as_str()).wrapping(text::Wrapping::None));
    }
    let lead = row![mark(session.state), quiet(session.state.label())]
        .spacing(space::M)
        .align_y(Alignment::Center);
    let mut notes = row![].spacing(space::L).align_y(Alignment::Center);
    if let Some(project) = &session.project {
        notes = notes.push(quiet(name_of(project)));
    }
    notes = notes.push(
        text(session.agent.label())
            .size(size::LABEL)
            .style(style::inherit),
    );
    let timing = session.timing.words();
    if !timing.is_empty() {
        notes = notes.push(quiet(timing));
    }
    let content = row![
        container(lead).width(measure::PROPERTY_KEY),
        container(said).width(Length::Fill).clip(true),
        notes,
    ]
    .spacing(space::L)
    .align_y(Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::M]))
        .style(style::list_row(false))
        .on_press(Message::Sessions(SessionsMessage::Jump(session.pane)))
        .into()
}

/// The section: a heading, the count in each state, then a row a chat.
pub fn view<'a>(board: &'a Board) -> Element<'a, Message> {
    let heading = row![
        text("Sessions")
            .size(size::HEADING)
            .font(style::ui_strong()),
        quiet(board.rows.len().to_string()),
        Space::new().width(Length::Fill),
        style::keys("Cmd+J"),
        quiet("goes to the most urgent"),
    ]
    .spacing(space::L)
    .align_y(Alignment::Center);
    let mut body = column![heading].spacing(space::XS);
    if board.rows.is_empty() {
        return body
            .push(
                text("No chat is open.")
                    .size(size::LABEL)
                    .style(style::muted),
            )
            .into();
    }
    body = body.push(container(summary(board)).padding(Padding::from([space::XS, space::M])));
    for session in &board.rows {
        body = body.push(session_row(session));
    }
    body.into()
}
