//! The work timer's rules: three modes, pause and resume, and the break
//! that follows a finished work period.
//!
//! [`transition`] is the whole timer. It holds no timers and reads no
//! clock: every timed event carries its own time, in seconds since 1970.
//! Time worked is always the clock less the saved start and the pauses,
//! never a count of ticks, so a late tick or a restart cannot make it drift.
//! Example: a Pomodoro started at 09:00 that gets its first tick at 09:27
//! is closed at 09:25.

pub mod eye;
pub mod skips;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// 25 minutes of work, then a 5 minute break.
    Pomodoro,
    /// 90 minutes of work, then a 20 minute break.
    Deep,
    /// Counts up until it is stopped. No break.
    #[default]
    Stopwatch,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Stopwatch, Mode::Pomodoro, Mode::Deep];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Pomodoro => "Pomodoro",
            Mode::Deep => "Deep work",
            Mode::Stopwatch => "Stopwatch",
        }
    }

    /// The length of one work period. None counts up until stopped.
    pub fn work(self) -> Option<u64> {
        match self {
            Mode::Pomodoro => Some(25 * 60),
            Mode::Deep => Some(90 * 60),
            Mode::Stopwatch => None,
        }
    }

    /// The length of the break after a finished work period.
    pub fn rest(self) -> Option<u64> {
        match self {
            Mode::Pomodoro => Some(5 * 60),
            Mode::Deep => Some(20 * 60),
            Mode::Stopwatch => None,
        }
    }
}

/// A moment that passed longer ago than this gets no notice, such as after
/// a restart.
pub const STALE: u64 = 60;
/// A block shorter than this is dropped on stop, so a stray press logs
/// nothing.
pub const SHORTEST: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Ask for a look far away every 20 minutes of work.
    pub eye_breaks: bool,
    /// How many breaks may be skipped in one day.
    pub skips_a_day: u32,
    /// How much work a postponed break waits for, in seconds.
    pub postpone: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eye_breaks: false,
            skips_a_day: 3,
            postpone: 5 * 60,
        }
    }
}

/// A work block that is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Running {
    /// The id of the block's entry in the worklog.
    pub id: u64,
    pub mode: Mode,
    #[serde(default)]
    pub project: String,
    pub started: u64,
    /// Set while paused.
    #[serde(default)]
    pub paused_at: Option<u64>,
    /// The total of every finished pause.
    #[serde(default)]
    pub paused: u64,
    /// How many 20 minute marks have been handled, shown or not.
    #[serde(default)]
    pub eye_marks: u64,
    /// Set while an eye rest prompt is showing.
    #[serde(default)]
    pub eye_rest_until: Option<u64>,
    /// A postponed break comes back after this much work in this block.
    #[serde(default)]
    pub owed: Option<u64>,
}

impl Running {
    /// Work time so far: the clock since the start, less every pause.
    pub fn active(&self, at: u64) -> u64 {
        let until = self.paused_at.unwrap_or(at);
        until.saturating_sub(self.started + self.paused)
    }

    /// The work this block runs for before its break. None has no end.
    pub fn limit(&self) -> Option<u64> {
        self.owed.or(self.mode.work())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Break {
    pub mode: Mode,
    #[serde(default)]
    pub project: String,
    pub started: u64,
    pub ends: u64,
    /// This break was put off once already.
    #[serde(default)]
    pub postponed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Running(Running),
    Break(Break),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(flatten)]
    pub phase: Phase,
    /// The local day the skips were counted on, and how many were used.
    #[serde(default)]
    pub skips_day: i64,
    #[serde(default)]
    pub skips: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Open a block. `id` is the id its worklog entry will have.
    Start {
        at: u64,
        mode: Mode,
        id: u64,
        project: String,
    },
    Pause {
        at: u64,
    },
    Resume {
        at: u64,
    },
    Stop {
        at: u64,
    },
    Tick {
        at: u64,
    },
    /// End a break and open the next block, with this id. `day` is the
    /// local day of `at`: a day has only so many skips.
    Skip {
        at: u64,
        day: i64,
        id: u64,
    },
    /// Put a break off, and open a block with this id until it is back.
    Postpone {
        at: u64,
        id: u64,
    },
    /// The emergency exit from a break.
    Exit {
        at: u64,
    },
}

/// A finished work block, as the worklog keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: u64,
    pub mode: Mode,
    pub project: String,
    pub start: u64,
    pub end: u64,
    /// Seconds of `start` to `end` that were paused.
    pub paused: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// The break ran its whole length.
    Taken,
    Skipped,
    Postponed,
    /// Ended by the emergency exit.
    Aborted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    WorkDone,
    BreakDone,
    EyeRest,
}

/// What the caller must do after a transition. The timer itself writes
/// nothing and shows nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// A block was opened: the worklog gets a running entry.
    Opened(Block),
    /// A block was finished: its entry gets an end.
    Saved(Block),
    /// A block was too short to keep: its running entry goes.
    Dropped(u64),
    /// A break ended, and how.
    Rest {
        outcome: Outcome,
        mode: Mode,
        project: String,
        start: u64,
        end: u64,
    },
    Notify(Notice, Mode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub state: State,
    pub effects: Vec<Effect>,
}

fn unchanged(state: &State) -> Step {
    Step {
        state: state.clone(),
        effects: Vec::new(),
    }
}

fn step(state: &State, phase: Phase, effects: Vec<Effect>) -> Step {
    Step {
        state: State {
            phase,
            ..state.clone()
        },
        effects,
    }
}

fn block(running: &Running, end: u64) -> Block {
    Block {
        id: running.id,
        mode: running.mode,
        project: running.project.clone(),
        start: running.started,
        end,
        paused: running.paused,
    }
}

/// A new block and the effect that opens its worklog entry.
pub(super) fn open(mode: Mode, id: u64, project: &str, at: u64) -> (Running, Effect) {
    let running = Running {
        id,
        mode,
        project: project.to_string(),
        started: at,
        paused_at: None,
        paused: 0,
        eye_marks: 0,
        eye_rest_until: None,
        owed: None,
    };
    let opened = Effect::Opened(block(&running, at));
    (running, opened)
}

/// The effect that ends a block at a stop: kept, or dropped when too short.
fn closed(running: &Running, at: u64) -> Effect {
    let end = running.started.max(running.paused_at.unwrap_or(at));
    if running.active(at) < SHORTEST {
        return Effect::Dropped(running.id);
    }
    // A pause that is still open ends the block where it began, so it adds
    // nothing to the paused total.
    Effect::Saved(block(running, end))
}

fn tick_break(state: &State, rest: &Break, at: u64, mut effects: Vec<Effect>) -> Step {
    if at < rest.ends {
        return step(state, Phase::Break(rest.clone()), effects);
    }
    effects.push(Effect::Rest {
        outcome: Outcome::Taken,
        mode: rest.mode,
        project: rest.project.clone(),
        start: rest.started,
        end: rest.ends,
    });
    if at - rest.ends <= STALE {
        effects.push(Effect::Notify(Notice::BreakDone, rest.mode));
    }
    step(state, Phase::Idle, effects)
}

fn finish_work(state: &State, running: &Running, at: u64, limit: u64) -> Step {
    // The moment the work period filled up. Never later than `at`, and
    // earlier after a restart.
    let ended = running.started + running.paused + limit;
    let mut effects = vec![Effect::Saved(block(running, ended))];
    let Some(length) = running.mode.rest() else {
        return step(state, Phase::Idle, effects);
    };
    if at - ended <= STALE {
        effects.push(Effect::Notify(Notice::WorkDone, running.mode));
    }
    let rest = Break {
        mode: running.mode,
        project: running.project.clone(),
        started: ended,
        ends: ended + length,
        postponed: running.owed.is_some(),
    };
    tick_break(state, &rest, at, effects)
}

fn tick_running(state: &State, running: &Running, at: u64, settings: &Settings) -> Step {
    if running.paused_at.is_some() {
        return unchanged(state);
    }
    match running.limit() {
        Some(limit) if running.active(at) >= limit => finish_work(state, running, at, limit),
        _ => eye::tick(state, running, at, settings),
    }
}

fn running(state: &State, running: &Running, event: &Event, settings: &Settings) -> Step {
    let keep = |running: Running| step(state, Phase::Running(running), Vec::new());
    match *event {
        Event::Pause { at } if running.paused_at.is_none() => keep(Running {
            paused_at: Some(at.max(running.started)),
            eye_rest_until: None,
            ..running.clone()
        }),
        Event::Resume { at } => match running.paused_at {
            Some(paused_at) => keep(Running {
                paused_at: None,
                paused: running.paused + at.saturating_sub(paused_at),
                ..running.clone()
            }),
            None => unchanged(state),
        },
        Event::Stop { at } => {
            let effects = vec![closed(running, at)];
            // A postponed break is still owed: stopping brings it back.
            match (running.owed, running.mode.rest()) {
                (Some(_), Some(length)) => {
                    let rest = Break {
                        mode: running.mode,
                        project: running.project.clone(),
                        started: at,
                        ends: at + length,
                        postponed: true,
                    };
                    step(state, Phase::Break(rest), effects)
                }
                _ => step(state, Phase::Idle, effects),
            }
        }
        Event::Tick { at } => tick_running(state, running, at, settings),
        _ => unchanged(state),
    }
}

/// The whole timer. A pure function: it holds no timers and reads no
/// clock. Every timed event carries its own `at`. An event that changes
/// nothing gives back an equal state and no effects.
pub fn transition(state: &State, event: &Event, settings: &Settings) -> Step {
    match (&state.phase, event) {
        (
            Phase::Idle,
            Event::Start {
                at,
                mode,
                id,
                project,
            },
        ) => {
            let (opened, effect) = open(*mode, *id, project, *at);
            step(state, Phase::Running(opened), vec![effect])
        }
        (Phase::Idle, _) => unchanged(state),
        // A break ends by itself, or by one of the three ways out. Starting
        // or stopping does not end it.
        (Phase::Break(rest), Event::Tick { at }) => tick_break(state, rest, *at, Vec::new()),
        (Phase::Break(rest), Event::Skip { at, day, id }) => {
            skips::skip(state, rest, (*at, *day, *id), settings)
        }
        (Phase::Break(rest), Event::Postpone { at, id }) => {
            skips::postpone(state, rest, (*at, *id), settings)
        }
        (Phase::Break(rest), Event::Exit { at }) => skips::exit(state, rest, *at),
        (Phase::Break(_), _) => unchanged(state),
        (Phase::Running(open), event) => running(state, open, event, settings),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Seconds since 1970 for a time on 18 November 2026, in UTC.
    pub fn at(time: &str) -> u64 {
        let mut parts = time.split(':').map(|part| part.parse::<u64>().unwrap());
        let (hours, minutes) = (parts.next().unwrap(), parts.next().unwrap());
        20_775 * 86_400 + hours * 3600 + minutes * 60 + parts.next().unwrap_or(0)
    }

    pub const MINUTE: u64 = 60;

    /// Feeds events to the timer and keeps every effect, as the host does.
    #[derive(Default)]
    pub struct Harness {
        pub state: State,
        pub effects: Vec<Effect>,
        pub settings: Settings,
    }

    impl Harness {
        pub fn eyes() -> Self {
            let mut harness = Self::default();
            harness.settings.eye_breaks = true;
            harness
        }

        pub fn send(&mut self, event: Event) {
            let step = transition(&self.state, &event, &self.settings);
            self.state = step.state;
            self.effects.extend(step.effects);
        }

        pub fn start(&mut self, time: &str, mode: Mode, id: u64) {
            self.send(Event::Start {
                at: at(time),
                mode,
                id,
                project: String::from("/Users/demo/src/demo-api"),
            });
        }

        /// One tick a second, up to and including `until`.
        pub fn tick_until(&mut self, from: &str, until: &str) {
            for now in at(from)..=at(until) {
                self.send(Event::Tick { at: now });
            }
        }

        pub fn saved(&self) -> Vec<&Block> {
            let mut saved = Vec::new();
            for effect in &self.effects {
                if let Effect::Saved(block) = effect {
                    saved.push(block);
                }
            }
            saved
        }

        pub fn running(&self) -> Option<&Running> {
            match &self.state.phase {
                Phase::Running(running) => Some(running),
                _ => None,
            }
        }
    }

    #[test]
    fn a_stopwatch_block_is_saved_with_its_start_end_and_mode() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Stop { at: at("09:42") });
        assert_eq!(timer.state.phase, Phase::Idle);
        let saved = timer.saved();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            (saved[0].id, saved[0].start, saved[0].end, saved[0].paused),
            (7, at("09:00"), at("09:42"), 0)
        );
        assert_eq!(saved[0].mode, Mode::Stopwatch);
        assert_eq!(saved[0].project, "/Users/demo/src/demo-api");
        assert!(matches!(timer.effects[0], Effect::Opened(_)));
    }

    #[test]
    fn a_block_shorter_than_a_second_is_dropped() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.send(Event::Stop { at: at("09:00") });
        assert_eq!(timer.state.phase, Phase::Idle);
        assert!(timer.saved().is_empty());
        assert_eq!(timer.effects.last(), Some(&Effect::Dropped(7)));
    }

    #[test]
    fn a_second_start_is_ignored_while_a_block_runs() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        let before = timer.state.clone();
        timer.start("09:05", Mode::Deep, 8);
        assert_eq!(timer.state, before);
        assert_eq!(timer.effects.len(), 1);
    }

    #[test]
    fn stop_pause_resume_and_ticks_do_nothing_while_idle() {
        let mut timer = Harness::default();
        let now = at("09:00");
        timer.send(Event::Stop { at: now });
        timer.send(Event::Pause { at: now });
        timer.send(Event::Resume { at: now });
        timer.send(Event::Tick { at: now });
        assert_eq!(timer.state, State::default());
        assert!(timer.effects.is_empty());
    }

    #[test]
    fn paused_time_is_left_out_of_the_length() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Pause { at: at("09:10") });
        timer.send(Event::Resume { at: at("09:25") });
        assert_eq!(timer.running().unwrap().active(at("09:30")), 15 * MINUTE);
        timer.send(Event::Stop { at: at("09:40") });
        let saved = timer.saved()[0];
        assert_eq!(
            (saved.start, saved.end, saved.paused),
            (at("09:00"), at("09:40"), 15 * MINUTE)
        );
    }

    #[test]
    fn a_block_stopped_while_paused_ends_at_the_moment_of_the_pause() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Pause { at: at("09:10") });
        timer.send(Event::Stop { at: at("11:00") });
        let saved = timer.saved()[0];
        assert_eq!((saved.end, saved.paused), (at("09:10"), 0));
    }

    #[test]
    fn a_paused_countdown_does_not_advance_however_long_the_pause() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.send(Event::Pause { at: at("09:10") });
        timer.send(Event::Tick { at: at("13:00") });
        assert!(timer.running().is_some() && timer.saved().is_empty());

        timer.send(Event::Resume { at: at("13:00") });
        timer.tick_until("13:00", "13:15");
        let saved = timer.saved()[0];
        assert_eq!(saved.end, at("13:15"));
        assert_eq!(saved.end - saved.start - saved.paused, 25 * MINUTE);
    }

    #[test]
    fn a_pause_while_paused_and_a_resume_while_running_change_nothing() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        let running = timer.state.clone();
        timer.send(Event::Resume { at: at("09:01") });
        assert_eq!(timer.state, running);
        timer.send(Event::Pause { at: at("09:02") });
        let paused = timer.state.clone();
        timer.send(Event::Pause { at: at("09:03") });
        assert_eq!(timer.state, paused);
    }

    fn notices(timer: &Harness) -> Vec<Notice> {
        let notice = |effect: &Effect| match effect {
            Effect::Notify(notice, _) => Some(*notice),
            _ => None,
        };
        timer.effects.iter().filter_map(notice).collect()
    }

    fn rests(timer: &Harness) -> Vec<(Outcome, u64, u64)> {
        let rest = |effect: &Effect| match effect {
            Effect::Rest {
                outcome,
                start,
                end,
                ..
            } => Some((*outcome, *start, *end)),
            _ => None,
        };
        timer.effects.iter().filter_map(rest).collect()
    }

    #[test]
    fn a_pomodoro_ends_after_25_minutes_and_starts_a_5_minute_break() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:24:59");
        assert!(timer.running().is_some());
        timer.send(Event::Tick { at: at("09:25") });
        let Phase::Break(rest) = &timer.state.phase else {
            panic!("no break began");
        };
        assert_eq!((rest.started, rest.ends), (at("09:25"), at("09:30")));
        assert!(!rest.postponed);
        let saved = timer.saved();
        assert_eq!((saved.len(), saved[0].end), (1, at("09:25")));
        assert_eq!(saved[0].mode, Mode::Pomodoro);
        assert_eq!(notices(&timer), [Notice::WorkDone]);
    }

    #[test]
    fn the_break_ends_after_5_minutes_with_one_notice_and_is_recorded_as_taken() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:30");
        assert_eq!(timer.state.phase, Phase::Idle);
        assert_eq!(notices(&timer), [Notice::WorkDone, Notice::BreakDone]);
        assert_eq!(rests(&timer), [(Outcome::Taken, at("09:25"), at("09:30"))]);
    }

    /// Unlike the menu-bar timer this was ported from, a start does not
    /// skip a break and a stop does not cancel it. A break ends by
    /// running out, by a counted skip, by a postponement or by the exit.
    #[test]
    fn a_start_or_a_stop_does_not_end_a_break() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:26");
        let on_break = timer.state.clone();
        timer.start("09:26", Mode::Pomodoro, 8);
        timer.send(Event::Stop { at: at("09:26") });
        timer.send(Event::Pause { at: at("09:26") });
        assert_eq!(timer.state, on_break);
        assert_eq!(timer.saved().len(), 1);
    }

    #[test]
    fn deep_work_ends_after_90_minutes_and_starts_a_20_minute_break() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Deep, 7);
        timer.tick_until("09:00", "10:30");
        assert!(matches!(&timer.state.phase, Phase::Break(rest) if rest.ends == at("10:50")));
        let saved = timer.saved()[0];
        assert_eq!(
            (saved.end - saved.start, saved.mode),
            (90 * MINUTE, Mode::Deep)
        );
    }

    #[test]
    fn a_stopwatch_runs_until_stopped_with_no_break() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.tick_until("09:00", "12:00");
        assert!(timer.running().is_some());
        assert_eq!(timer.effects.len(), 1, "only the block was opened");
    }

    #[test]
    fn one_tick_gives_the_same_length_as_one_a_second() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Tick { at: at("09:37") });
        timer.send(Event::Stop { at: at("09:37") });
        let saved = timer.saved()[0];
        assert_eq!(saved.end - saved.start, 37 * MINUTE);
    }

    #[test]
    fn a_late_first_tick_closes_a_pomodoro_at_its_25_minute_mark() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.send(Event::Tick { at: at("09:27") });
        assert_eq!(timer.saved()[0].end, at("09:25"));
        assert!(matches!(&timer.state.phase, Phase::Break(rest) if rest.ends == at("09:30")));
        assert!(notices(&timer).is_empty(), "two minutes late is stale");
    }

    #[test]
    fn a_long_gap_saves_the_block_and_the_break_and_stays_quiet() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.send(Event::Tick { at: at("14:00") });
        assert_eq!(timer.state.phase, Phase::Idle);
        assert_eq!(timer.saved().len(), 1);
        assert!(notices(&timer).is_empty());
        // Nobody worked in the app from 09:25 to 09:30, so the break counts.
        assert_eq!(rests(&timer), [(Outcome::Taken, at("09:25"), at("09:30"))]);
    }

    #[test]
    fn a_clock_that_steps_backwards_is_survived() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Tick { at: at("08:59") });
        timer.send(Event::Stop { at: at("08:59") });
        assert_eq!(timer.state.phase, Phase::Idle);
        assert!(timer.saved().is_empty());
    }

    #[test]
    fn a_tick_that_changes_nothing_gives_an_equal_state_and_no_effects() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        let before = timer.state.clone();
        let step = transition(
            &before,
            &Event::Tick {
                at: at("09:00") + 1,
            },
            &timer.settings,
        );
        assert_eq!((step.state, step.effects.len()), (before, 0));
    }

    #[test]
    fn the_state_reads_back_from_what_was_saved() {
        let mut timer = Harness::default();
        assert_eq!(
            serde_json::to_string(&timer.state).unwrap(),
            r#"{"phase":"idle","skips_day":0,"skips":0}"#
        );
        timer.start("09:00", Mode::Deep, 7);
        timer.send(Event::Pause { at: at("09:10") });
        let text = serde_json::to_string(&timer.state).unwrap();
        assert_eq!(serde_json::from_str::<State>(&text).unwrap(), timer.state);
        timer.send(Event::Resume { at: at("09:20") });
        timer.send(Event::Tick { at: at("10:50") });
        assert!(matches!(timer.state.phase, Phase::Break(_)));
        let text = serde_json::to_string(&timer.state).unwrap();
        assert_eq!(serde_json::from_str::<State>(&text).unwrap(), timer.state);
        // An older file without the newer keys still reads.
        let old = r#"{"phase":"running","id":3,"mode":"pomodoro","started":100}"#;
        let state: State = serde_json::from_str(old).unwrap();
        assert!(matches!(state.phase, Phase::Running(running) if running.id == 3));
    }
}
