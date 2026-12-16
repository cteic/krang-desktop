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
//! in waits, as it does when the person is away. Nothing answers it. The
//! wait has an end, after which the agent is told no, so the cover steps
//! aside before that for as long as a request waits.

use std::path::PathBuf;
use std::time::Duration;

use iced::widget::{button, column, container, opaque, row, text, text_input};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::state::State;
use crate::kd::protocol::PERMIT_ANSWER_WITHIN;
use crate::shell::ledger;
use crate::shell::notify;
use crate::shell::worklog::Log;
use crate::shell::worklog::dayplan::{self, Plan};
use crate::shell::worklog::session::{self, Request, Settings, Stored};
use crate::shell::worklog::timer::{self, Mode, Notice, Phase, skips};
use crate::shell::worklog::totals::{project_name, spell, totals};
use crate::shell::worklog::zone::{DAY, Zone, clock_text};
use crate::style::{self, measure, size, space};
use crate::term::view::Input;
use crate::web::host::WebEvent;

use super::{App, Body, Message};

/// The word that ends a break early. Typing it is the deliberate act.
pub const EXIT_WORD: &str = "exit";
const EXIT_INPUT: &str = "break-exit-input";

/// How long a permission request may wait before the cover steps aside:
/// five minutes less than the app waits for an answer.
const ASIDE_AFTER: u64 = PERMIT_ANSWER_WITHIN.as_secs() - 5 * 60;
const ASIDE: &str = "The cover is down while a permission request waits: its time to be answered is nearly up. The break goes on.";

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
    /// Today's plan, for the nudge at its stop time.
    plan: Option<Plan>,
    /// A clock that stands still, for tests.
    fixed: Option<u64>,
    now: u64,
    typed: String,
    problem: Option<String>,
    /// When a permission request was first seen to wait, until none does.
    asked: Option<u64>,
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
pub fn agents(live: &[State]) -> (usize, usize) {
    let count = |state: State| live.iter().filter(|chat| **chat == state).count();
    (count(State::Running), count(State::NeedsInput))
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
            plan: None,
            fixed,
            now: 0,
            typed: String::new(),
            problem: None,
            asked: None,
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
        let before = std::mem::take(&mut self.stored);
        self.stored = session::settled(session::load(dir), &Log::read(dir));
        self.problem = session::problem(dir);
        // What was typed was for one break and is not left for the next.
        if before.timer.phase != self.stored.timer.phase {
            self.typed.clear();
        }
        self.settings = session::settings(dir).0;
        self.plan = dayplan::on(dir, self.zone.day(self.now as i64));
    }

    /// The day plan's nudge when its stop time has come: its title and
    /// body. It is given once a day, and only while a block or a break is
    /// open. It stops nothing.
    pub fn nudge(&mut self) -> Option<(String, String)> {
        let (dir, now) = (self.dir.clone()?, self.now);
        let today = self.zone.day(now as i64);
        let of_day = self.zone.wall(now as i64).rem_euclid(DAY) as u64;
        let open = !matches!(self.stored.timer.phase, Phase::Idle);
        let nudged = self.stored.nudged_day == today;
        if !dayplan::nudge_due(self.plan.as_ref(), of_day, open, nudged) {
            return None;
        }
        let plan = self.plan.clone()?;
        let mut log = Log::read(&dir);
        if let Phase::Running(running) = &self.stored.timer.phase {
            let paused = running.paused_at.map_or(0, |at| now.saturating_sub(at));
            log.pause(running.id, running.paused + paused);
        }
        let worked = totals(&log, &self.zone, now).today;
        session::nudged(&dir, today).ok()?;
        self.reload();
        Some(plan.nudge(worked))
    }

    fn on_break(&self) -> bool {
        matches!(self.stored.timer.phase, Phase::Break(_))
    }

    /// Whether a break is on, and whether a Pomodoro or deep work block
    /// runs, for alerts that keep quiet then.
    pub fn quiet_times(&self) -> (bool, bool) {
        let focus = matches!(
            &self.stored.timer.phase,
            Phase::Running(running) if running.mode != Mode::Stopwatch && running.paused_at.is_none()
        );
        (self.on_break(), focus)
    }

    /// Whether the cover is up.
    pub fn blocking(&self) -> bool {
        self.on_break() && self.settings.overlay && !self.aside()
    }

    /// Takes in whether a permission request waits for the person now.
    fn waits(&mut self, waiting: bool) {
        self.asked = waiting.then(|| self.asked.unwrap_or(self.now));
    }

    /// Whether the cover steps aside, so a request can be answered in time.
    fn aside(&self) -> bool {
        self.asked
            .is_some_and(|asked| self.now.saturating_sub(asked) >= ASIDE_AFTER)
    }

    /// How often the timer wants the clock. None when nothing is open.
    pub fn every(&self) -> Option<Duration> {
        match self.stored.timer.phase {
            // A break was left and the files do not say so: try them again.
            Phase::Idle => {
                let owes = self.dir.as_deref().is_some_and(session::owes_a_write);
                owes.then_some(Duration::from_secs(5))
            }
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
            | Message::PaletteRun(_)
            | Message::WebEvent(WebEvent::Shortcut { .. } | WebEvent::Focused(_)) => true,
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
        sent.unwrap_or_default()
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
                let owes = self.dir.as_deref().is_some_and(session::owes_a_write);
                if !owes && step.effects.is_empty() && step.state == self.stored.timer {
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
                let began = now - work - 48;
                self.send(Request::Start { project }, began);
                // The ticks an open app gives, so no gap is left out.
                let ticks = (began..now - 48).step_by(timer::BEAT as usize);
                for at in ticks.skip(1) {
                    self.send(Request::Tick, at);
                }
                self.send(Request::Tick, now)
            }
        }
    }

    /// The cover, when a break is on and the settings ask for it.
    pub fn overlay(&self, live: &[State]) -> Option<Element<'_, Message>> {
        let Phase::Break(rest) = &self.stored.timer.phase else {
            return None;
        };
        if !self.blocking() {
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
            column![meta(how), exit]
                .spacing(space::M)
                .align_x(Alignment::Center),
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
        let (covered, problem) = (self.breaks.blocking(), self.breaks.problem.clone());
        let notices = self.breaks.update(message);
        let waiting = |body: &Body| matches!(body, Body::Chat(chat) if chat.needs_person());
        let waiting =
            !self.commands.is_empty() || self.panes.values().any(|pane| waiting(&pane.body));
        self.breaks.waits(waiting);
        let enforced = self.breaks.settings.overlay;
        let mut tasks = Vec::new();
        if let Some((title, body)) = self.breaks.nudge() {
            tasks.push(self.say(format!("{title}. {body}")));
            let kind = notify::Kind::Done;
            let _ = notify::send(&notify::Note { title, body, kind });
        }
        for (notice, mode) in notices {
            let (title, body) = words(notice, mode, enforced);
            if notice == Notice::EyeRest {
                tasks.push(self.say(format!("{title}: {body}")));
            }
            let kind = notify::Kind::Done;
            let _ = notify::send(&notify::Note { title, body, kind });
        }
        if covered && self.breaks.on_break() && self.breaks.aside() {
            tasks.push(self.say(String::from(ASIDE)));
        }
        if before != self.breaks.stored || problem != self.breaks.problem {
            tasks.push(Task::done(Message::WorklogTick));
        }
        if self.breaks.blocking() {
            // A page has the keyboard outside iced, so it is taken back too.
            for (id, pane) in &self.panes {
                if matches!(pane.body, Body::Web(_)) {
                    self.web.blur(*id);
                }
            }
            tasks.push(iced::widget::operation::focus(EXIT_INPUT));
        } else if covered || before.timer.phase != self.breaks.stored.timer.phase {
            tasks.push(self.focus_task());
        }
        Task::batch(tasks)
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::app::shortcuts::Action;
    use crate::shell::worklog::session::What;

    /// 09:00 UTC on Monday 2 March 2026.
    const MONDAY: u64 = 1_772_442_000;

    /// A timer on a new folder, 48 seconds into the break after a
    /// Pomodoro, as the picture scene makes it.
    fn on_break(name: &str, settings: &str) -> Breaks {
        let dir = std::env::temp_dir().join(format!("krang-breaks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.toml"), settings).unwrap();
        let mut breaks = Breaks::open(Some(dir), Zone::fixed("UTC", 0), Some(MONDAY));
        assert!(breaks.every().is_none() && !breaks.blocking());
        let notices = breaks.update(BreakMessage::Show);
        assert_eq!(notices, [(Notice::WorkDone, Mode::Pomodoro)]);
        breaks
    }

    fn shows(breaks: &Breaks, live: &[State], words: &str) -> bool {
        let cover = breaks.overlay(live).expect("no cover is up");
        simulator(cover).find(words).is_ok()
    }

    fn click(breaks: &mut Breaks, words: &str) -> usize {
        let mut ui = simulator(breaks.overlay(&[]).expect("no cover is up"));
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        let sent: Vec<Message> = ui.into_messages().collect();
        for message in &sent {
            if let Message::Break(message) = message {
                breaks.update(message.clone());
            }
        }
        sent.len()
    }

    fn kept(breaks: &Breaks) -> Vec<What> {
        let (rests, _) = session::rests(breaks.dir.as_deref().unwrap());
        rests.iter().map(|rest| rest.what).collect()
    }

    #[test]
    fn the_cover_counts_down_names_the_agents_and_holds_the_apps_keys() {
        let breaks = on_break("cover", "");
        assert!(breaks.blocking());
        assert_eq!(breaks.every(), Some(Duration::from_secs(1)));
        assert!(shows(&breaks, &[], "04:12"));
        assert!(shows(
            &breaks,
            &[],
            "Pomodoro break on No project, until 09:04. Look away from the screen."
        ));
        assert!(shows(&breaks, &[], "No agent is running."));
        let live = [
            State::Running,
            State::Running,
            State::NeedsInput,
            State::Blocked,
        ];
        assert!(shows(
            &breaks,
            &live,
            "2 agents are still running. 1 agent waits for you: nothing answers until the break ends."
        ));

        // Keys and commands are held. What agents and timers send is not.
        assert!(breaks.holds(&Message::Shortcut(Action::Palette)));
        assert!(breaks.holds(&Message::Step(1)));
        assert!(breaks.holds(&Message::Terminal(1, Input::Bytes(vec![b'x']))));
        let size = crate::term::session::GridSize {
            columns: 80,
            lines: 24,
            cell_width: 8,
            cell_height: 16,
        };
        assert!(!breaks.holds(&Message::Terminal(1, Input::Resize(size))));
        // A page under the cover may still have the keyboard.
        let shortcut = WebEvent::Shortcut {
            pane: 1,
            key: String::from("t"),
            shift: false,
            alt: false,
        };
        assert!(breaks.holds(&Message::WebEvent(shortcut)));
        assert!(!breaks.holds(&Message::WorklogTick));
        assert!(!breaks.holds(&Message::Break(BreakMessage::Tick)));
        assert!(!breaks.holds(&Message::WindowFocus(true)));
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    #[test]
    fn a_skip_and_a_postponement_lift_the_cover_and_are_kept() {
        let mut breaks = on_break("skip", "");
        assert_eq!(click(&mut breaks, "Skip (3 left today)"), 1);
        assert!(breaks.overlay(&[]).is_none() && !breaks.blocking());
        assert_eq!(breaks.every(), Some(Duration::from_secs(5)));
        assert!(!breaks.holds(&Message::Shortcut(Action::Palette)));

        // The next Pomodoro runs out, and its break is postponed once.
        let dir = breaks.dir.clone().unwrap();
        session::tests::pass(&dir, MONDAY + 1500, &breaks.settings);
        breaks.reload();
        breaks.fixed = Some(MONDAY + 1500);
        assert_eq!(breaks.update(BreakMessage::Tick).len(), 1);
        assert!(shows(&breaks, &[], "Skip (2 left today)"));
        assert_eq!(click(&mut breaks, "Postpone 5 min"), 1);
        session::tests::pass(&dir, MONDAY + 1800, &breaks.settings);
        breaks.reload();
        breaks.fixed = Some(MONDAY + 1800);
        breaks.update(BreakMessage::Tick);
        assert!(shows(&breaks, &[], "Postponed once already"));
        assert_eq!(click(&mut breaks, "Postponed once already"), 0);
        assert_eq!(kept(&breaks), [What::Skipped, What::Postponed]);
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    #[test]
    fn the_emergency_exit_needs_its_word_and_always_works() {
        let mut breaks = on_break("exit", "[breaks]\nskips_a_day = 0\n");
        assert!(shows(&breaks, &[], "No skips left today"));
        assert_eq!(click(&mut breaks, "No skips left today"), 0);
        // Enter with the wrong word does nothing.
        breaks.update(BreakMessage::Typed(String::from("exi")));
        breaks.update(BreakMessage::Exit);
        assert!(breaks.blocking());
        breaks.update(BreakMessage::Typed(String::from(" Exit ")));
        breaks.update(BreakMessage::Exit);
        assert!(!breaks.blocking() && breaks.every().is_none());
        assert_eq!(kept(&breaks), [What::Aborted]);
        // The 25 minutes before the break are one entry.
        let log = Log::read(breaks.dir.as_deref().unwrap());
        let lengths: Vec<u64> = log.entries().map(|entry| entry.seconds(0)).collect();
        assert_eq!(lengths, [1500]);
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    #[test]
    fn the_exit_lifts_the_cover_when_the_folder_cannot_be_written() {
        let mut breaks = on_break("stuck", "");
        let dir = breaks.dir.clone().unwrap();
        session::tests::block(&dir.join("timer.json.new"));
        breaks.update(BreakMessage::Typed(String::from("exit")));
        breaks.update(BreakMessage::Exit);
        assert!(!breaks.blocking());
        assert!(breaks.problem.is_some());
        // It stays up no longer, and the app goes on trying the file.
        assert_eq!(breaks.every(), Some(Duration::from_secs(5)));
        breaks.update(BreakMessage::Tick);
        assert!(!breaks.blocking());
        std::fs::remove_dir_all(dir.join("timer.json.new")).unwrap();
        breaks.update(BreakMessage::Tick);
        assert!(breaks.problem.is_none() && breaks.every().is_none());
        assert_eq!(kept(&breaks), [What::Aborted]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn words_left_in_the_exit_field_are_gone_at_the_next_break() {
        let mut breaks = on_break("typed", "");
        breaks.update(BreakMessage::Typed(String::from("exi")));
        breaks.fixed = Some(MONDAY + 5);
        breaks.update(BreakMessage::Tick);
        assert_eq!(breaks.typed, "exi", "a tick clears nothing");
        breaks.fixed = Some(MONDAY + 252);
        breaks.update(BreakMessage::Tick);
        assert!(!breaks.on_break());
        assert_eq!(breaks.typed, "");
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    #[test]
    fn the_cover_steps_aside_before_a_permission_request_runs_out() {
        let mut breaks = on_break("permit", "");
        // It began to wait 19 minutes and 59 seconds ago.
        breaks.now = MONDAY - 1199;
        breaks.waits(true);
        breaks.now = MONDAY;
        breaks.waits(true);
        assert!(breaks.blocking());
        breaks.now = MONDAY + 1;
        breaks.waits(true);
        assert!(!breaks.blocking() && breaks.overlay(&[]).is_none());
        assert!(breaks.on_break(), "the break goes on");
        // Answered: the cover is back. The next request has its own time.
        breaks.waits(false);
        assert!(breaks.blocking());
        breaks.waits(true);
        assert!(breaks.blocking());
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    /// The real window state with a web pane, in a state folder of its own.
    #[test]
    fn a_web_pane_gives_the_keyboard_back_when_the_cover_comes_up() {
        let state = std::env::temp_dir().join(format!("krang-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state).unwrap();
        let layout = state.join("web.toml");
        let source = "title = \"demo-api\"\n[[panes]]\nid = \"web\"\ntype = \"web\"\n\
                      url = \"http://localhost:3000\"\n";
        std::fs::write(&layout, source).unwrap();
        let (mut app, _unrun) = App::boot(crate::app::Options {
            layouts: vec![layout],
            fresh: true,
            state_dir: Some(state.clone()),
            ..crate::app::Options::default()
        });
        app.persist = false;
        let web = |pane: &crate::app::Pane| matches!(pane.body, Body::Web(_));
        let panes = app.panes.iter().filter(|(_, pane)| web(pane));
        let panes: Vec<u64> = panes.map(|(id, _)| *id).collect();
        assert_eq!(panes.len(), 1);
        app.web.blurred.borrow_mut().clear();
        app.breaks = on_break("web", "");
        let _ = app.rest(BreakMessage::Tick);
        assert_eq!(*app.web.blurred.borrow(), panes);
        if let Some(tool) = &app.tool {
            tool.close();
        }
        for dir in [Some(state), app.breaks.dir.clone()].into_iter().flatten() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_break_ends_by_itself_and_no_cover_is_drawn_when_it_is_switched_off() {
        let mut breaks = on_break("off", "[breaks]\noverlay = false\n");
        assert!(!breaks.blocking() && breaks.overlay(&[]).is_none());
        assert!(!breaks.holds(&Message::Shortcut(Action::Palette)));
        assert_eq!(
            breaks.every(),
            Some(Duration::from_secs(1)),
            "it still ends"
        );
        breaks.fixed = Some(MONDAY + 100);
        assert!(breaks.update(BreakMessage::Tick).is_empty());
        breaks.fixed = Some(MONDAY + 252);
        let notices = breaks.update(BreakMessage::Tick);
        assert_eq!(notices, [(Notice::BreakDone, Mode::Pomodoro)]);
        assert_eq!(kept(&breaks), [What::Taken]);
        let _ = std::fs::remove_dir_all(breaks.dir.as_deref().unwrap());
    }

    #[test]
    fn the_day_plan_nudges_once_at_its_stop_time_and_stops_nothing() {
        let dir = std::env::temp_dir().join(format!("krang-breaks-nudge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let zone = Zone::fixed("UTC", 0);
        let today = zone.day(MONDAY as i64);
        let plan = dayplan::typed(today, "7.5", "09:30", None, MONDAY).unwrap();
        dayplan::keep(&dir, &plan).unwrap();
        let mut breaks = Breaks::open(Some(dir.clone()), zone.clone(), Some(MONDAY + 1800));
        assert_eq!(breaks.nudge(), None, "nothing is open");
        let start = Request::Start {
            project: String::new(),
        };
        breaks.send(start, MONDAY);
        breaks.now = MONDAY + 1799;
        assert_eq!(breaks.nudge(), None, "a second early");
        breaks.now = MONDAY + 1800;
        let (title, body) = breaks.nudge().unwrap();
        assert_eq!(title, "It is 09:30, the time you set to stop");
        assert_eq!(body, "30 min worked of 7 h 30 min planned.");
        assert_eq!(breaks.nudge(), None, "once a day");
        // The timer goes on, and a restart does not nudge again.
        let mut breaks = Breaks::open(Some(dir.clone()), zone, Some(MONDAY + 3600));
        assert!(matches!(breaks.stored.timer.phase, Phase::Running(_)));
        assert_eq!(breaks.nudge(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_notice_says_when_nothing_enforces_the_break() {
        let (title, body) = words(Notice::WorkDone, Mode::Deep, true);
        assert_eq!(
            (title.as_str(), body.as_str()),
            ("Deep work finished", "Take a 20 min break.")
        );
        let (_, body) = words(Notice::WorkDone, Mode::Pomodoro, false);
        assert_eq!(
            body,
            "Take a 5 min break. Nothing enforces it: the cover is off."
        );
        assert_eq!(words(Notice::BreakDone, Mode::Deep, true).0, "Break over");
        assert_eq!(
            agents_line((1, 2)),
            "1 agent is still running. 2 agents wait for you: nothing answers until the break ends."
        );
    }
}
