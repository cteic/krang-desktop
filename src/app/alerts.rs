//! Calling the person: a terminal that asks for them, and the sound, the
//! banner and the Dock for anything that needs them or has finished. The
//! rules are in `shell::alerts`; this is where the window applies them.
//!
//! A terminal asks with a bell or a notification sequence (see
//! `term::alert`). The pane then needs the person: its edge turns the
//! waiting colour, its title bar says "Needs you", and the rail, the tab,
//! the project tab and the dashboard show the waiting ring. It stays until
//! the person types in that terminal or clicks in it. Only showing its tab
//! does not clear it, because a glance at a tab is not an answer.

use std::collections::HashSet;
use std::time::Instant;

use iced::widget::container;
use iced::{Task, Theme, border};

use crate::chat::state::State;
use crate::shell::alerts::{self, Choices, Moment, Source, Spacing, What};
use crate::shell::chime;
use crate::shell::notify;
use crate::style::{self, measure, radius};
use crate::term::alert::Call;
use crate::term::view::Input;

use super::sessions::Calling;
use super::{App, Body, Message, Pane};

/// The setting each agent has for calling from a terminal: the agent, its
/// settings file, and the line. Checked against each agent's own docs on
/// 16 December 2026, see docs/alerts.md. Only these agents document one.
pub const GUIDE: [(&str, &str, &str); 4] = [
    (
        "Claude Code",
        "~/.claude/settings.json",
        r#""preferredNotifChannel": "terminal_bell""#,
    ),
    (
        "Codex",
        "~/.codex/config.toml, under [tui]",
        r#"notifications = true
notification_method = "osc9"
notification_condition = "always""#,
    ),
    (
        "Gemini CLI",
        "~/.gemini/settings.json, under \"general\"",
        r#""enableNotifications": true, "notificationMethod": "osc9""#,
    ),
    (
        "Qwen Code",
        "~/.qwen/settings.json, under \"general\" (on by default)",
        r#""terminalBell": true"#,
    ),
];

/// A terminal that asked for the person and has not had an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    pub at: Instant,
    /// The cleaned line of a notification. None for a plain bell.
    pub said: Option<String>,
}

/// What the window remembers between updates.
#[derive(Debug, Default)]
pub struct Watch {
    /// Chats with a permission request waiting, last time they were seen.
    asking: HashSet<u64>,
    spacing: Spacing,
    /// The count last put on the Dock icon.
    badge: Option<usize>,
}

/// The words a waiting terminal's title bar begins with, as a chat's
/// says its state.
pub const STATUS_WORDS: &str = "Needs you";

/// What a waiting terminal's title bar says before its folder, so it is
/// seen first. What the terminal sent is in quotes after "the terminal
/// says", so it reads as the terminal's own and not the app's. The title
/// is clipped at the pane's edge.
pub fn context_words(called: &Called, place: &str) -> String {
    match called.said.as_deref().filter(|said| !said.is_empty()) {
        Some(said) => format!("{STATUS_WORDS}: the terminal says “{said}”, in {place}"),
        None => format!("{STATUS_WORDS}: the terminal rang its bell, in {place}"),
    }
}

/// A pane, with a wide edge in the waiting colour when it needs the
/// person. The title bar says so in words too, so colour is not the only
/// sign. Nothing moves.
pub fn pane_style(focused: bool, waiting: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut drawn = style::pane(focused)(theme);
        if waiting {
            drawn.border = border::rounded(radius::L)
                .color(style::tokens(theme).wait)
                .width(measure::DOT / 4.0);
        }
        drawn
    }
}

impl App {
    /// The state of a chat, or of a terminal: one that asked for the
    /// person needs them. None for other panes.
    pub(super) fn pane_state(&self, id: u64) -> Option<State> {
        match &self.panes.get(&id)?.body {
            Body::Chat(chat) => Some(chat.state()),
            Body::Terminal(terminal) => Some(match terminal.called {
                Some(_) => State::NeedsInput,
                None => State::Idle,
            }),
            _ => None,
        }
    }

    pub(super) fn terminal_waits(&self, id: u64) -> bool {
        matches!(
            self.panes.get(&id).map(|pane| &pane.body),
            Some(Body::Terminal(terminal)) if terminal.called.is_some()
        )
    }

    /// The terminals that wait, for the dashboard and Cmd+J.
    pub(super) fn terminal_calls(&self) -> Vec<Calling> {
        let mut calls = Vec::new();
        for tab in &self.tabs {
            for (_, id) in tab.grid.iter() {
                let Some(Body::Terminal(terminal)) = self.panes.get(id).map(|pane| &pane.body)
                else {
                    continue;
                };
                let Some(called) = &terminal.called else {
                    continue;
                };
                calls.push(Calling {
                    pane: *id,
                    project: tab.project.clone(),
                    said: called.said.clone(),
                    seconds: called.at.elapsed().as_secs(),
                });
            }
        }
        calls
    }

    fn moment(&self, id: u64) -> Moment {
        let (on_break, in_focus) = self.breaks.quiet_times();
        Moment {
            looking: self.looking_at(id),
            window_focused: self.window_focused,
            on_break,
            in_focus,
        }
    }

    /// A terminal asked for the person. Nothing happens for the terminal
    /// they are typing in. Otherwise it is marked, and it may sound and
    /// post, as often as its gate lets it.
    pub(super) fn terminal_called(&mut self, id: u64, call: Option<Call>) -> Task<Message> {
        let looking = self.looking_at(id);
        let folder = self
            .tab_of(id)
            .and_then(|index| self.tabs[index].project.clone());
        let Some(Pane {
            body: Body::Terminal(terminal),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        if let Some(session) = &terminal.session {
            session.call_taken();
        }
        if looking {
            return Task::none();
        }
        let now = Instant::now();
        let (said, from) = match call.unwrap_or(Call::Bell) {
            Call::Bell => (None, Source::TerminalBell),
            Call::Message(said) => (Some(said), Source::TerminalMessage),
        };
        // A message is not replaced by a later bell.
        let kept = terminal.called.take().and_then(|called| called.said);
        let said = said.or(kept);
        terminal.called = Some(Called { at: now, said });
        if terminal.gate.allow(now) {
            let note = notify::terminal_note(folder.as_deref());
            self.raise(id, What::NeedsYou, from, Some(note), 0.0);
        }
        Task::none()
    }

    /// Typing in a terminal or clicking in it answers its call.
    pub(super) fn terminal_answered(&mut self, id: u64, input: &Input) {
        if !matches!(
            input,
            Input::Bytes(_) | Input::Paste(_) | Input::Focus | Input::Select { .. }
        ) {
            return;
        }
        if let Some(Body::Terminal(terminal)) = self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            terminal.called = None;
        }
    }

    /// Sounds, posts and bounces for one pane, as the person chose. A
    /// banner passes the `[notifications]` rules of `settings.toml` too.
    pub(super) fn raise(
        &mut self,
        id: u64,
        what: What,
        from: Source,
        note: Option<notify::Note>,
        turn_seconds: f32,
    ) {
        let choices = self.prefs.alerts;
        let plan = alerts::plan(what, from, &choices, self.moment(id));
        let visible = self.tab_of(id) == Some(self.active);
        if let Some(note) = note.filter(|_| plan.banner) {
            let settings = notify::settings();
            if notify::should_notify(
                note.kind,
                self.window_focused,
                visible,
                turn_seconds,
                &settings,
            ) {
                let _ = notify::send(&note);
            }
        }
        if let Some(sound) = plan.sound
            && self.alerts.spacing.allow(Instant::now())
        {
            chime::play(sound);
        }
        if plan.bounce {
            chime::bounce();
        }
    }

    /// Run after every update: a permission request that has just come
    /// in calls the person, and the Dock shows how many wait.
    pub(super) fn watch_alerts(&mut self) {
        let asking: HashSet<u64> = self
            .panes
            .iter()
            .filter(|(_, pane)| matches!(&pane.body, Body::Chat(chat) if chat.needs_person()))
            .map(|(id, _)| *id)
            .collect();
        let new: Vec<u64> = asking.difference(&self.alerts.asking).copied().collect();
        self.alerts.asking = asking;
        for id in new {
            let Some(Body::Chat(chat)) = self.panes.get(&id).map(|pane| &pane.body) else {
                continue;
            };
            let title = self.pane_title(id).unwrap_or_default();
            let note = notify::chat_note(
                notify::Kind::NeedsYou,
                chat.agent,
                &title,
                chat.directory.as_deref(),
                None,
                chat.local_only,
            );
            self.raise(id, What::NeedsYou, Source::Chat, Some(note), 0.0);
        }
        let waiting = match self.prefs.alerts.needs_dock && self.persist {
            true => {
                let chats = self.live.rows.iter();
                chats.filter(|row| row.state == State::NeedsInput).count() + self.live.calls.len()
            }
            false => 0,
        };
        if self.alerts.badge != Some(waiting) {
            self.alerts.badge = Some(waiting);
            chime::badge(waiting);
        }
    }

    /// The Test button in Settings: the sound and a banner, as a call
    /// would make them, whatever the window is doing.
    pub(super) fn test_alerts(&mut self) {
        let choices: Choices = self.prefs.alerts;
        if choices.needs_sound {
            chime::play(alerts::NEEDS_SOUND);
        }
        if choices.needs_banner && notify::settings().enabled {
            let _ = notify::send(&notify::Note {
                title: String::from(notify::APP_NAME),
                body: String::from("This is how an alert looks."),
                kind: notify::Kind::NeedsYou,
            });
        }
        if choices.needs_dock {
            chime::bounce();
        }
    }
}

/// For pictures: a tab of two terminals with the left one typed in and
/// the right one waiting on a line it sent, and a tab behind whose
/// terminal rang its bell. `list` then shows the dashboard, and
/// `settings` the Alerts settings.
pub(super) fn scene(app: &mut App, show: &str) -> Task<Message> {
    use crate::shell::layout::{Axis, PaneKind, PaneSpec, TabSpec, Tree};
    let home = dirs::home_dir().unwrap_or_default();
    let folder = home.join("src").join("demo-api");
    let folder = folder.to_string_lossy().into_owned();
    let terminal = || {
        Box::new(Tree::Pane(PaneSpec {
            title: None,
            kind: PaneKind::Terminal {
                directory: Some(folder.clone()),
                // A prompt that names no person and no machine.
                commands: vec![String::from("PROMPT='%1~ %# '; clear")],
            },
        }))
    };
    let mut tasks = Vec::new();
    let mut waiting = Vec::new();
    for (title, split) in [("Tests", false), ("Build", true)] {
        let tree = match split {
            true => Tree::Split {
                axis: Axis::Vertical,
                ratio: 0.5,
                a: terminal(),
                b: terminal(),
            },
            false => *terminal(),
        };
        let leaves = tree.leaves().len() as u64;
        // The last pane of each tab is the one that asks.
        waiting.push(app.next_id + leaves - 1);
        let (tab, task) = app.build_tab(TabSpec {
            title: String::from(title),
            named: true,
            tree,
            focus: Some(0),
            maximized: false,
            project: Some(folder.clone()),
        });
        app.tabs.push(tab);
        app.active = app.tabs.len() - 1;
        tasks.push(task);
    }
    let said = String::from("Build finished, 3 tests failed");
    tasks.push(app.terminal_called(waiting[0], Some(Call::Bell)));
    tasks.push(app.terminal_called(waiting[1], Some(Call::Message(said))));
    match show {
        "list" => tasks.push(app.show_pinned(super::Pinned::Dashboard)),
        "settings" => {
            app.bar.settings = super::settings::Page::Alerts;
            let open = super::shortcuts::Action::Settings;
            tasks.push(Task::done(Message::Shortcut(open)));
        }
        _ => tasks.push(app.show_tab()),
    }
    Task::batch(tasks)
}
