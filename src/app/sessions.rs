//! The sessions list: every open chat in the window with its state, most
//! urgent first. The dashboard draws it in the column beside its issues, so
//! each row is stacked and narrow. The window fills in the rows, because a
//! pane cannot see the other panes.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::event::AgentEvent;
use crate::chat::note;
use crate::chat::state::State;
use crate::chat::transcript::Transcript;
use crate::chat::{Agent, Mode};
use crate::kd::protocol as kd;
use crate::shell::layout::{PaneKind, PaneSpec, TabSpec, Tree};
use crate::shell::projects::name_of;
use crate::style::{self, measure, size, space};

use super::chat::marker;
use super::{App, Body, Message, Pinned};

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
    /// Time passed, so the rows' times are drawn again.
    Tick,
    /// Open the form that leaves a note for a chat, or shut it.
    Compose(u64),
    /// The note being written changed.
    Draft(String),
    /// Leave the note that is written for the chat the form is open on.
    Leave,
    /// Set whether a chat takes notes from other chats.
    Refuse(u64, bool),
}

/// The field a note is written in.
pub const NOTE_INPUT: &str = "session-note-input";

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
    /// The chat is held to models on this machine.
    pub local_only: bool,
    /// The person set the chat to take no notes from other chats.
    pub refuses_notes: bool,
}

/// A terminal whose program asked for the person. It needs them until
/// they type or click in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calling {
    pub pane: u64,
    pub project: Option<String>,
    /// The cleaned line the terminal sent. None for a plain bell.
    pub said: Option<String>,
    /// How long ago it asked.
    pub seconds: u64,
}

/// What the dashboard is handed: the rows, sorted, the terminals that
/// wait, and the note the person is writing for one of the rows.
#[derive(Debug, Clone, Default)]
pub struct Board {
    pub rows: Vec<Session>,
    pub draft: Option<(u64, String)>,
    /// Never given to an agent: `listing` reads only the chats.
    pub calls: Vec<Calling>,
}

impl Board {
    /// Sorts by state, most urgent first, then by what happened last.
    pub fn new(mut rows: Vec<Session>) -> Self {
        rows.sort_by_key(|row| (row.state, row.timing.age(), row.pane));
        Self {
            rows,
            draft: None,
            calls: Vec::new(),
        }
    }

    /// How many chats are in each state, most urgent first, leaving out
    /// the states no chat is in.
    pub fn counts(&self) -> Vec<(State, usize)> {
        State::ALL
            .into_iter()
            .map(|state| {
                let mut count = self.rows.iter().filter(|row| row.state == state).count();
                if state == State::NeedsInput {
                    count += self.calls.len();
                }
                (state, count)
            })
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    /// The most urgent state of any chat, and how many chats are in it.
    /// None when every chat is idle.
    pub fn headline(&self) -> Option<(State, usize)> {
        self.counts()
            .into_iter()
            .next()
            .filter(|(state, _)| *state != State::Idle)
    }

    /// The pane to jump to: the most urgent chat or waiting terminal that
    /// is not `here`, the pane the person is already in. Among panes that
    /// need the person, the one that has waited least comes first, as in
    /// the list.
    pub fn most_urgent(&self, here: Option<u64>) -> Option<u64> {
        let chats = self
            .rows
            .iter()
            .map(|row| (row.state, row.timing.age(), row.pane));
        let terminals = self
            .calls
            .iter()
            .map(|call| (State::NeedsInput, call.seconds, call.pane));
        chats
            .chain(terminals)
            .filter(|(state, _, pane)| *state != State::Idle && Some(*pane) != here)
            .min()
            .map(|(_, _, pane)| pane)
    }
}

/// What `kd sessions` answers the chat in pane `caller`: every other
/// chat, most urgent first. A hosted agent may be the one asking, so a
/// title and a project are given only for a chat that is not local only
/// and is in the caller's own project. What was said is never given.
pub fn listing(board: &Board, caller: u64, own_project: Option<&str>) -> kd::Sessions {
    let others = board.rows.iter().filter(|row| row.pane != caller);
    let chats = others
        .map(|row| {
            let shown = !row.local_only && row.project.as_deref() == own_project;
            kd::SessionInfo {
                id: kd::pane_name(row.pane),
                title: match shown {
                    true => row.title.clone(),
                    false => String::from(HIDDEN_TITLE),
                },
                agent: row.agent,
                project: row.project.as_deref().filter(|_| shown).map(name_of),
                state: String::from(row.state.word()),
            }
        })
        .collect();
    kd::Sessions { chats }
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
    line.wrap().vertical_spacing(space::XS).into()
}

/// The form under a row: the note, the button that leaves it, and whether
/// the chat takes notes from other chats at all.
fn note_form<'a>(session: &'a Session, draft: &'a str) -> Element<'a, Message> {
    let said = |message: SessionsMessage| Message::Sessions(message);
    let input = text_input("A note for this chat. It waits there as a card.", draft)
        .id(NOTE_INPUT)
        .size(size::BODY)
        .padding(Padding::from([space::S, space::L]))
        .style(style::input)
        .on_input(move |text| said(SessionsMessage::Draft(text)))
        .on_submit(said(SessionsMessage::Leave));
    let leave = button(
        text("Leave note")
            .size(size::LABEL)
            .font(style::ui_strong())
            .style(style::inherit),
    )
    .padding(Padding::from([space::XS, space::XL]))
    .style(style::primary)
    .on_press(said(SessionsMessage::Leave));
    let takes = match session.refuses_notes {
        true => "Refuses notes from other chats",
        false => "Takes notes from other chats",
    };
    let refuse = SessionsMessage::Refuse(session.pane, !session.refuses_notes);
    let toggle = button(text(takes).size(size::META).style(style::inherit))
        .padding(Padding::from([space::XXS, space::M]))
        .style(style::toggle(session.refuses_notes))
        .on_press(said(refuse));
    let length = format!("{} of {}", draft.chars().count(), note::MAX_CHARS);
    let foot = column![
        row![toggle, Space::new().width(Length::Fill), quiet(length)].align_y(Alignment::Center),
        quiet("The agent sees your note only when you press Send on its card."),
    ]
    .spacing(space::S);
    container(
        column![
            row![input, leave]
                .spacing(space::M)
                .align_y(Alignment::Center),
            foot
        ]
        .spacing(space::S),
    )
    .padding(Padding::from([space::S, space::M]).bottom(space::L))
    .into()
}

fn session_row<'a>(session: &'a Session) -> Element<'a, Message> {
    let hidden = session.title == HIDDEN_TITLE;
    let title = text(session.title.as_str())
        .size(size::LABEL)
        .wrapping(text::Wrapping::None)
        .style(if hidden { style::muted } else { style::inherit });
    let lead = row![mark(session.state), title]
        .spacing(space::M)
        .align_y(Alignment::Center);
    let mut facts = row![quiet(session.state.label())].spacing(space::L);
    let timing = session.timing.words();
    if !timing.is_empty() {
        facts = facts.push(quiet(timing));
    }
    facts = facts.push(quiet(session.agent.label()));
    if let Some(project) = &session.project {
        facts = facts.push(quiet(name_of(project)));
    }
    let facts = facts.wrap().vertical_spacing(space::XXS);
    let mut said = column![facts].spacing(space::XXS);
    if let Some(line) = &session.last_line {
        said = said.push(quiet(line.as_str()).wrapping(text::Wrapping::None));
    }
    // Set in as far as the title is, past the marker.
    let said = container(said).padding(Padding::default().left(measure::DOT + space::M));
    let content = container(column![lead, said].spacing(space::XXS)).clip(true);
    let go = button(content)
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::M]))
        .style(style::list_row(false))
        .on_press(Message::Sessions(SessionsMessage::Jump(session.pane)));
    let note = button(text("Note").size(size::META).style(style::inherit))
        .padding(Padding::from([space::XXS, space::M]))
        .style(style::quiet)
        .on_press(Message::Sessions(SessionsMessage::Compose(session.pane)));
    row![go, note]
        .spacing(space::S)
        .align_y(Alignment::Center)
        .into()
}

/// A terminal that waits. What it sent is quoted and marked as its own.
fn calling_row<'a>(call: &'a Calling) -> Element<'a, Message> {
    let lead = row![
        mark(State::NeedsInput),
        text("Terminal")
            .size(size::LABEL)
            .wrapping(text::Wrapping::None)
    ]
    .spacing(space::M)
    .align_y(Alignment::Center);
    let since = Timing::Ended(call.seconds)
        .words()
        .replace("ended", "asked");
    let mut facts = row![quiet(State::NeedsInput.label()), quiet(since)].spacing(space::L);
    if let Some(project) = &call.project {
        facts = facts.push(quiet(name_of(project)));
    }
    let said = match call.said.as_deref().filter(|said| !said.is_empty()) {
        Some(said) => format!("The terminal says: “{said}”"),
        None => String::from("The terminal rang its bell."),
    };
    let said = column![
        facts.wrap().vertical_spacing(space::XXS),
        quiet(said).wrapping(text::Wrapping::None)
    ]
    .spacing(space::XXS);
    let said = container(said).padding(Padding::default().left(measure::DOT + space::M));
    button(container(column![lead, said].spacing(space::XXS)).clip(true))
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::M]))
        .style(style::list_row(false))
        .on_press(Message::Sessions(SessionsMessage::Jump(call.pane)))
        .into()
}

/// The section: a heading, the count in each state, then a row a chat.
pub fn view<'a>(board: &'a Board) -> Element<'a, Message> {
    let heading = row![
        text("Sessions")
            .size(size::HEADING)
            .font(style::ui_strong()),
        quiet((board.rows.len() + board.calls.len()).to_string()),
        Space::new().width(Length::Fill),
        style::keys("Cmd+J"),
        quiet("goes to the most urgent"),
    ]
    .spacing(space::L)
    .align_y(Alignment::Center);
    let mut body = column![heading].spacing(space::XS);
    if board.rows.is_empty() && board.calls.is_empty() {
        return body
            .push(
                text("No chat is open.")
                    .size(size::LABEL)
                    .style(style::muted),
            )
            .into();
    }
    body = body.push(container(summary(board)).padding(Padding::from([space::XS, space::M])));
    for call in &board.calls {
        body = body.push(calling_row(call));
    }
    for session in &board.rows {
        body = body.push(session_row(session));
        if let Some((_, draft)) = board.draft.as_ref().filter(|(to, _)| *to == session.pane) {
            body = body.push(note_form(session, draft));
        }
    }
    body.into()
}

/// The made-up chats of [`scene`]: the state, the agent, the project,
/// whether the chat is held to local models, what was asked, what the
/// agent last said, and how many seconds ago the state began.
const CAST: [(State, Agent, &str, bool, &str, &str, u64); 5] = [
    (
        State::NeedsInput,
        Agent::Claude,
        "demo-api",
        false,
        "Pick a date format for the export",
        "Two formats would work.\n\nDo you want ISO dates, or the format the old export used?",
        130,
    ),
    (
        State::Blocked,
        Agent::Codex,
        "demo-api",
        false,
        "Port the importer to streams",
        "The reader is ported. Next is the writer.",
        860,
    ),
    (
        State::Ready,
        Agent::Qwen,
        "tide-times",
        false,
        "Name the tide table columns",
        "The columns are renamed and the tests pass.",
        400,
    ),
    (
        State::Running,
        Agent::Claude,
        "demo-api",
        false,
        "Stream the export in pages",
        "Reading the export module first.",
        200,
    ),
    (
        State::Running,
        Agent::Local,
        "ledger-app",
        true,
        "Reconcile the payroll export",
        "Comparing the two files.",
        75,
    ),
];

/// For a picture and for tests: opens a made-up chat in every state, each
/// in a tab of its own, then shows the dashboard. No agent is started.
pub(super) fn scene(app: &mut App) -> iced::Task<Message> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut tasks = Vec::new();
    for (state, agent, project, local_only, asked, said, seconds) in CAST {
        let folder = home.join("src").join(project);
        let folder = folder.to_string_lossy().into_owned();
        let mut transcript = Transcript::default();
        transcript.send(String::from(asked));
        transcript.apply(AgentEvent::Text(String::from(said)));
        transcript.exit(Some(0), "");
        let id = app.next_id;
        let (tab, task) = app.build_tab(TabSpec {
            title: String::from("chat"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Chat {
                    agent,
                    directory: Some(folder.clone()),
                    mode: Mode::ReadOnly,
                    trusted: false,
                    transcript,
                    model: None,
                    local_only: Some(local_only),
                    draft: String::new(),
                },
            }),
            focus: Some(0),
            maximized: false,
            project: Some(folder),
        });
        app.tabs.push(tab);
        tasks.push(task);
        if let Some(Body::Chat(chat)) = app.panes.get_mut(&id).map(|pane| &mut pane.body) {
            chat.pose(state, seconds);
        }
    }
    tasks.push(app.show_pinned(Pinned::Dashboard));
    iced::Task::batch(tasks)
}

/// For a picture: the chats of [`scene`], with a note from one of them
/// waiting as a card in another, which is put on show.
pub(super) fn note_scene(app: &mut App) -> iced::Task<Message> {
    let opened = scene(app);
    let board = app.sessions();
    let from = board.rows.iter().find(|row| row.agent == Agent::Codex);
    let to = board.rows.first().map(|row| row.pane);
    let text = "The reader is ported and its tests pass. The writer still reads the whole \
                file: see [the notes](file:///Users/demo/notes.md) before you pick a format.";
    let _ = app.leave_note(from.map(|row| row.pane), to, text);
    match to {
        Some(to) => iced::Task::batch([opened, app.jump_to(to)]),
        None => opened,
    }
}

#[cfg(test)]
pub mod tests {
    use iced_test::simulator;

    use super::*;

    pub fn session(pane: u64, state: State, title: &str, timing: Timing) -> Session {
        Session {
            pane,
            state,
            title: title.to_string(),
            agent: Agent::Claude,
            project: Some(String::from("/Users/demo/src/demo-api")),
            timing,
            last_line: Some(format!("Last line of {title}.")),
            local_only: false,
            refuses_notes: false,
        }
    }

    /// Made-up chats, one in every state and two that are ready.
    pub fn board() -> Board {
        let mut hidden = session(6, State::Running, HIDDEN_TITLE, Timing::Running(30));
        hidden.last_line = None;
        hidden.agent = Agent::Local;
        Board::new(vec![
            session(1, State::Idle, "Sketch the tide table", Timing::Never),
            session(2, State::Running, "Stream the export", Timing::Running(200)),
            session(3, State::Ready, "Keep blank dates", Timing::Ended(3000)),
            session(4, State::Ready, "Name the columns", Timing::Ended(90)),
            session(5, State::Blocked, "Port the importer", Timing::Ended(8000)),
            hidden,
            session(
                7,
                State::NeedsInput,
                "Pick a date format",
                Timing::Ended(10),
            ),
        ])
    }

    #[test]
    fn rows_sort_by_priority_then_by_what_happened_last() {
        let order: Vec<u64> = board().rows.iter().map(|row| row.pane).collect();
        assert_eq!(order, [7, 5, 4, 3, 6, 2, 1]);
        assert_eq!(
            board().counts(),
            [
                (State::NeedsInput, 1),
                (State::Blocked, 1),
                (State::Ready, 2),
                (State::Running, 2),
                (State::Idle, 1),
            ]
        );
        assert_eq!(board().headline(), Some((State::NeedsInput, 1)));
    }

    #[test]
    fn the_jump_goes_to_the_most_urgent_chat_the_person_is_not_in() {
        let board = board();
        assert_eq!(board.most_urgent(None), Some(7));
        assert_eq!(board.most_urgent(Some(7)), Some(5));
        let idle = Board::new(vec![session(1, State::Idle, "Sketch", Timing::Never)]);
        assert_eq!(idle.most_urgent(None), None);
        assert_eq!(idle.headline(), None);
        let only = Board::new(vec![session(2, State::Ready, "Done", Timing::Ended(5))]);
        assert_eq!(only.most_urgent(Some(2)), None);
    }

    #[test]
    fn a_calling_agent_learns_states_but_no_hidden_title_and_nothing_said() {
        let mut rows = board().rows;
        rows[0].project = Some(String::from("/Users/demo/src/tide-times"));
        rows[1].local_only = true;
        let board = Board::new(rows);
        let own = Some("/Users/demo/src/demo-api");
        let listed = listing(&board, 4, own);
        let ids: Vec<&str> = listed.chats.iter().map(|chat| chat.id.as_str()).collect();
        assert_eq!(
            ids,
            ["p7", "p5", "p3", "p6", "p2", "p1"],
            "the caller is left out"
        );
        // Another project's chat: no title and no project name.
        assert_eq!(listed.chats[0].title, HIDDEN_TITLE);
        assert_eq!(listed.chats[0].project, None);
        assert_eq!(listed.chats[0].state, "needs_input");
        // A local-only chat in the same project: no title.
        assert_eq!(listed.chats[1].title, HIDDEN_TITLE);
        assert_eq!(listed.chats[2].title, "Keep blank dates");
        assert_eq!(listed.chats[2].project.as_deref(), Some("demo-api"));
        let json = serde_json::to_string(&listed).unwrap_or_default();
        assert!(!json.contains("Last line"), "{json}");
        assert!(!json.contains("/Users/demo"), "{json}");
        assert!(!json.contains("Pick a date format") && !json.contains("Port the importer"));
    }

    #[test]
    fn a_time_is_written_to_the_minute() {
        assert_eq!(Timing::Running(59).words(), "running under a minute");
        assert_eq!(Timing::Running(200).words(), "running 3 min");
        assert_eq!(Timing::Ended(10).words(), "ended just now");
        assert_eq!(Timing::Ended(3000).words(), "ended 50 min ago");
        assert_eq!(Timing::Ended(8000).words(), "ended 2 h 13 min ago");
        assert_eq!(Timing::Never.words(), "");
    }

    #[test]
    fn the_list_shows_every_chat_its_state_and_a_count_of_each() {
        let board = board();
        let mut ui = simulator(view(&board));
        for words in [
            "Sessions",
            "1 needs you",
            "1 blocked",
            "2 ready",
            "2 running",
            "1 idle",
            "Pick a date format",
            "Last line of Pick a date format.",
            "Needs you",
            "Blocked",
            "demo-api",
            "Claude Code",
            "running 3 min",
            "ended 50 min ago",
            HIDDEN_TITLE,
        ] {
            assert!(ui.find(words).is_ok(), "the list does not show {words:?}");
        }
        // A hidden chat shows no line of what was said in it.
        assert!(ui.find("Last line of Title hidden.").is_err());
        let empty = Board::default();
        assert!(simulator(view(&empty)).find("No chat is open.").is_ok());
    }

    #[test]
    fn the_person_writes_a_note_for_a_chat_from_its_row() {
        let mut board = board();
        let mut ui = simulator(view(&board));
        assert!(ui.find("Leave note").is_err(), "a form nobody opened");
        assert!(ui.click("Note").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [Message::Sessions(SessionsMessage::Compose(7))]
        ));
        board.draft = Some((7, String::from("Use ISO dates.")));
        let mut ui = simulator(view(&board));
        assert!(ui.find("14 of 500").is_ok());
        assert!(ui.click("Takes notes from other chats").is_ok());
        assert!(ui.click("Leave note").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Sessions(SessionsMessage::Refuse(7, true)),
                Message::Sessions(SessionsMessage::Leave)
            ]
        ));
        board.rows[0].refuses_notes = true;
        let mut ui = simulator(view(&board));
        assert!(ui.click("Refuses notes from other chats").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [Message::Sessions(SessionsMessage::Refuse(7, false))]
        ));
    }

    #[test]
    fn a_click_on_a_row_asks_the_window_to_go_to_that_chat() {
        let board = board();
        let mut ui = simulator(view(&board));
        assert!(ui.click("Port the importer").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [Message::Sessions(SessionsMessage::Jump(5))]
        ));
    }
}
