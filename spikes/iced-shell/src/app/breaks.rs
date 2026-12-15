//! The break: the window's own clock for the work timer, and the cover
//! that holds the window while a break is on.
//!
//! The timer runs here and not in the Worklog pane, so a break begins
//! whichever tab is on show, and whether or not that pane is open.
//!
//! **What the cover can do.** It hides every tab of this window, takes
//! the pointer and holds the keys this app would act on. It cannot stop
//! the person using another app, and it does not try: nothing here locks
//! the screen, watches the keyboard outside the app or asks for any
//! permission. The emergency exit always works, and so does quitting.
//!
//! Agents keep running under the cover. A permission request that comes
//! in waits, as it does when the person is away. Nothing answers it.

use std::path::PathBuf;
use std::time::Duration;

use iced::widget::{button, column, container, opaque, row, text, text_input};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger;
use crate::shell::notify;
use crate::shell::worklog::session::{self, Request, Settings, Stored};
use crate::shell::worklog::timer::{self, Mode, Notice, Phase, skips};
use crate::shell::worklog::totals::{project_name, spell};
use crate::shell::worklog::zone::{Zone, clock_text};
use crate::style::{self, measure, size, space};
use crate::term::view::Input;
use crate::work::briefing::{Live, LiveState};

use super::{App, Message};

/// The word that ends a break early. Typing it is the deliberate act.
pub const EXIT_WORD: &str = "exit";
const EXIT_INPUT: &str = "break-exit-input";

#[derive(Debug, Clone)]
pub enum BreakMessage {
    Tick,
    Skip,
    Postpone,
    /// What is typed into the emergency exit's field.
    Typed(String),
    /// Enter in that field: it ends the break when the word is right.
    Exit,
    /// For pictures: a Pomodoro that began long enough ago to be on its
    /// break now.
    Show,
}

pub struct Breaks {
    dir: Option<PathBuf>,
    zone: Zone,
    stored: Stored,
    settings: Settings,
    /// A clock that stands still, for tests.
    fixed: Option<u64>,
    now: u64,
    typed: String,
    problem: Option<String>,
}

/// The title and body of a notice. `enforced` is whether the cover is on.
pub fn words(notice: Notice, mode: Mode, enforced: bool) -> (String, String) {
    match notice {
        Notice::WorkDone => {
            let length = spell(mode.rest().unwrap_or(0));
            let rule = if enforced {
                ""
            } else {
                " Nothing enforces it: the cover is off."
            };
            (
                format!("{} finished", mode.label()),
                format!("Take a {length} break.{rule}"),
            )
        }
        Notice::BreakDone => (
            String::from("Break over"),
            String::from("Start the next block when you are ready."),
        ),
        Notice::EyeRest => (
            String::from("Rest your eyes"),
            String::from("Look at something 20 feet away for 20 seconds."),
        ),
    }
}

/// How many chats are running, and how many wait on the person.
pub fn agents(live: &[Live]) -> (usize, usize) {
    let count = |state: LiveState| live.iter().filter(|chat| chat.state == state).count();
    (count(LiveState::Running), count(LiveState::Waiting))
}

/// What the cover says of the agents under it.
pub fn agents_line((running, waiting): (usize, usize)) -> String {
    let plural = |count: usize| if count == 1 { "agent" } else { "agents" };
    let running = match running {
        0 => String::from("No agent is running."),
        1 => String::from("1 agent is still running."),
        count => format!("{count} agents are still running."),
    };
    match waiting {
        0 => running,
        count => format!(
            "{running} {count} {} for you: nothing answers until the break ends.",
            if count == 1 {
                format!("{} waits", plural(count))
            } else {
                format!("{} wait", plural(count))
            }
        ),
    }
}

impl Breaks {
    pub fn open(dir: Option<PathBuf>, zone: Zone, fixed: Option<u64>) -> Self {
        let mut breaks = Self {
            dir,
            zone,
            stored: Stored::default(),
            settings: Settings::default(),
            fixed,
            now: 0,
            typed: String::new(),
            problem: None,
        };
        breaks.reload();
        breaks
    }

    /// The time now: the fixed one, or `KRANG_NOW`, or the clock.
    fn clock(&self) -> u64 {
        let set = std::env::var(super::worklog::ENV_NOW).ok();
        let set = set.and_then(|now| now.trim().parse().ok());
        self.fixed.or(set).unwrap_or_else(ledger::now_seconds)
    }

    /// Reads the timer and the settings again. The Worklog pane may have
    /// started, paused or stopped the timer.
    pub fn reload(&mut self) {
        self.now = self.clock();
        let Some(dir) = self.dir.as_deref() else {
            return;
        };
        self.stored = session::load(dir);
        self.settings = session::settings(dir).0;
    }

    fn on_break(&self) -> bool {
        matches!(self.stored.timer.phase, Phase::Break(_))
    }

    /// Whether the cover is up.
    pub fn blocking(&self) -> bool {
        self.on_break() && self.settings.overlay
    }

    /// How often the timer wants the clock. None when nothing is open.
    pub fn every(&self) -> Option<Duration> {
        match self.stored.timer.phase {
            Phase::Idle => None,
            // A countdown is drawn in seconds.
            Phase::Break(_) => Some(Duration::from_secs(1)),
            Phase::Running(_) => Some(Duration::from_secs(5)),
        }
    }

    /// Whether a message is one the cover holds back: a shortcut, a key
    /// for a list or a terminal, a command. Output from agents, timers and
    /// the window itself goes through.
    pub fn holds(&self, message: &Message) -> bool {
        if !self.blocking() {
            return false;
        }
        match message {
            Message::Terminal(_, input) => !matches!(input, Input::Resize(_)),
            Message::Shortcut(_)
            | Message::Step(_)
            | Message::Nav(_)
            | Message::PaneAction(..)
            | Message::PaletteQuery(_)
            | Message::PaletteRun(_) => true,
            _ => false,
        }
    }

    fn send(&mut self, request: Request, now: u64) -> Vec<(Notice, Mode)> {
        let Some(dir) = self.dir.clone() else {
            return Vec::new();
        };
        let day = self.zone.day(now as i64);
        let sent = session::send(&dir, request, now, day, &self.settings);
        self.reload();
        match sent {
            Ok(notices) => {
                self.problem = None;
                notices
            }
            Err(problem) => {
                self.problem = Some(problem);
                Vec::new()
            }
        }
    }

    /// Does what a message asks and gives the notices to show.
    pub fn update(&mut self, message: BreakMessage) -> Vec<(Notice, Mode)> {
        self.now = self.clock();
        let now = self.now;
        match message {
            BreakMessage::Tick => {
                // Worked out in memory first: most ticks change nothing,
                // and then no file is read.
                let tick = timer::Event::Tick { at: now };
                let step = timer::transition(&self.stored.timer, &tick, &self.settings.timer());
                if step.effects.is_empty() && step.state == self.stored.timer {
                    return Vec::new();
                }
                self.send(Request::Tick, now)
            }
            BreakMessage::Skip => self.send(Request::Skip, now),
            BreakMessage::Postpone => self.send(Request::Postpone, now),
            BreakMessage::Typed(typed) => {
                self.typed = typed;
                Vec::new()
            }
            BreakMessage::Exit if self.typed.trim().eq_ignore_ascii_case(EXIT_WORD) => {
                self.typed.clear();
                self.send(Request::Exit, now)
            }
            BreakMessage::Exit => Vec::new(),
            BreakMessage::Show => {
                let work = Mode::Pomodoro.work().unwrap_or(0);
                let dir = self.dir.as_deref();
                let _ = dir.map(|dir| session::choose(dir, Mode::Pomodoro));
                let projects = dir.map(crate::shell::projects::Projects::load);
                let first = projects.and_then(|projects| projects.list.into_iter().next());
                let project = first.map(|project| project.path).unwrap_or_default();
                self.send(Request::Start { project }, now - work - 48);
                self.send(Request::Tick, now)
            }
        }
    }

    /// The cover, when a break is on and the settings ask for it.
    pub fn overlay(&self, live: &[Live]) -> Option<Element<'_, Message>> {
        let Phase::Break(rest) = &self.stored.timer.phase else {
            return None;
        };
        if !self.settings.overlay {
            return None;
        }
        let day = self.zone.day(self.now as i64);
        let offer = skips::offer(&self.stored.timer, self.now, day, &self.settings.timer())?;
        let left = offer.seconds_left;
        let countdown = format!("{:02}:{:02}", left / 60, left % 60);
        let until = clock_text(self.zone.wall(rest.ends as i64));
        let what = format!(
            "{} break on {}, until {until}. Look away from the screen.",
            rest.mode.label(),
            project_name(&rest.project)
        );
        let label = |words: String| text(words).size(size::LABEL).style(style::inherit);
        let choice = |words: String, message: Option<BreakMessage>| {
            button(label(words))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press_maybe(message.map(Message::Break))
        };
        let skip = match offer.skips_left {
            0 => String::from("No skips left today"),
            left => format!("Skip ({left} left today)"),
        };
        let postpone = if offer.can_postpone {
            format!("Postpone {}", spell(self.settings.timer().postpone))
        } else {
            String::from("Postponed once already")
        };
        let choices = row![
            choice(skip, (offer.skips_left > 0).then_some(BreakMessage::Skip)),
            choice(
                postpone,
                offer.can_postpone.then_some(BreakMessage::Postpone)
            ),
        ]
        .spacing(space::L);
        let meta = |words: String| text(words).size(size::META).style(style::muted);
        let exit = text_input("exit", &self.typed)
            .id(EXIT_INPUT)
            .on_input(|typed| Message::Break(BreakMessage::Typed(typed)))
            .on_submit(Message::Break(BreakMessage::Exit))
            .size(size::BODY)
            .padding(Padding::from([space::XS, space::M]))
            .width(measure::RAIL / 2.0)
            .style(style::input);
        let how = format!(
            "Emergency exit: type {EXIT_WORD} and press Enter. It ends the break as aborted and uses no skip."
        );
        let mut panel = column![
            text("Break").size(size::SUBTITLE).font(style::ui_strong()),
            text(countdown).size(size::TITLE).font(style::mono()),
            text(what).size(size::BODY),
            meta(agents_line(agents(live))),
            choices,
            row![exit, meta(how)].spacing(space::L).align_y(Alignment::Center),
            meta(String::from(
                "Each skip, postponement and exit is kept in the day's record. Quitting the app always works."
            )),
        ]
        .spacing(space::XL)
        .align_x(Alignment::Center);
        if let Some(problem) = &self.problem {
            panel = panel.push(text(problem.as_str()).size(size::META).style(style::bad));
        }
        let panel = container(panel)
            .padding(space::HUGE)
            .max_width(measure::READING)
            .style(style::overlay_panel);
        let cover = container(panel)
            .center(Length::Fill)
            .padding(space::HUGE)
            .style(style::window);
        Some(opaque(cover))
    }
}

impl App {
    /// A message for the timer: it is done, then said. The Worklog panes
    /// are told when something changed, and the cover's field is given
    /// the keyboard so no pane under it has it.
    pub(super) fn rest(&mut self, message: BreakMessage) -> Task<Message> {
        let before = self.breaks.stored.clone();
        let notices = self.breaks.update(message);
        let enforced = self.breaks.settings.overlay;
        let mut tasks = Vec::new();
        for (notice, mode) in notices {
            let (title, body) = words(notice, mode, enforced);
            if notice == Notice::EyeRest {
                tasks.push(self.say(format!("{title}: {body}")));
            }
            let kind = notify::Kind::Done;
            let _ = notify::send(&notify::Note { title, body, kind });
        }
        if before != self.breaks.stored {
            tasks.push(Task::done(Message::WorklogTick));
        }
        if self.breaks.blocking() {
            tasks.push(iced::widget::operation::focus(EXIT_INPUT));
        } else if before.timer.phase != self.breaks.stored.timer.phase {
            tasks.push(self.focus_task());
        }
        Task::batch(tasks)
    }
}
