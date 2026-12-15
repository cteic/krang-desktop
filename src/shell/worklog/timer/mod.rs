//! The work timer's rules: three modes, pause and resume, and the break
//! that follows a finished work period.
//!
//! [`transition`] is the whole timer. It holds no timers and reads no
//! clock: every timed event carries its own time, in seconds since 1970.
//! Time worked is always the clock less the saved start and the pauses,
//! never a count of ticks, so a late tick or a restart cannot make it drift.
//! Example: a Pomodoro started at 09:00 that gets its first tick at 09:27
//! is closed at 09:25.
//!
//! A tick that comes more than [`GAP`] after the one before means the Mac
//! slept or the app was closed. Nobody can say whether that was work, so
//! it is left out as a pause and kept in [`State::left`], and the person
//! can count it after all.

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
/// Longer than this with no tick is a gap: asleep, or closed.
pub const GAP: u64 = 5 * 60;
/// How often an open block keeps that it was seen. A gap is measured from
/// the last time kept, so it may begin this much early.
pub const BEAT: u64 = 60;
/// How many gaps are offered at once, newest first, and for how long.
const GAPS: usize = 3;
const GAP_OFFERED: u64 = 24 * 3600;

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
    /// The last tick that was kept. None is a block from an older build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
}

/// A time with no tick while a block was open, left out of its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    /// The block's entry in the worklog.
    pub id: u64,
    pub from: u64,
    pub to: u64,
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
    /// The gaps left out lately that can still be counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<Gap>,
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
    /// Count the gap that began at this time after all.
    Count {
        from: u64,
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
    /// A gap counts after all, and its block is closed: its entry changes.
    Counted(Gap),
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
        seen: Some(at),
    };
    let opened = Effect::Opened(block(&running, at));
    (running, opened)
}

/// The effect that ends a block at a stop: kept, or dropped when too short.
/// A block stopped straight after a gap ends where the gap began, so its
/// time stays on the day it was worked.
fn closed(state: &State, running: &Running, at: u64) -> Effect {
    let end = running.started.max(running.paused_at.unwrap_or(at));
    let last = state.left.last().filter(|gap| gap.id == running.id);
    if let Some(gap) = last.filter(|gap| end.saturating_sub(gap.to) < BEAT) {
        let mut kept = block(running, gap.from);
        kept.paused = running.paused.saturating_sub(gap.to - gap.from);
        return match gap.from.saturating_sub(running.started + kept.paused) {
            0 => Effect::Dropped(running.id),
            _ => Effect::Saved(kept),
        };
    }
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

/// The open block as it is at `at`: a gap since it was last seen is left
/// out of it, and is kept to be offered.
fn caught_up(state: &State, running: &Running, at: u64) -> (State, Running) {
    let (mut state, mut running) = (state.clone(), running.clone());
    match running.seen {
        _ if running.paused_at.is_some() => {}
        Some(from) if at.saturating_sub(from) > GAP => {
            running.paused += at - from;
            running.seen = Some(at);
            state.left.push(Gap {
                id: running.id,
                from,
                to: at,
            });
            let extra = state.left.len().saturating_sub(GAPS);
            state.left.drain(..extra);
        }
        Some(seen) if (seen..seen + BEAT).contains(&at) => {}
        _ => running.seen = Some(at),
    }
    state.phase = Phase::Running(running.clone());
    (state, running)
}

fn tick_running(state: &State, running: &Running, at: u64, settings: &Settings) -> Step {
    if running.paused_at.is_some() {
        return unchanged(state);
    }
    let (state, running) = caught_up(state, running, at);
    match running.limit() {
        Some(limit) if running.active(at) >= limit => finish_work(&state, &running, at, limit),
        _ => eye::tick(&state, &running, at, settings),
    }
}

/// Counts a gap after all: in the block when it is still open, or in its
/// entry when it is closed.
fn count(state: &State, from: u64) -> Step {
    let Some(at) = state.left.iter().position(|gap| gap.from == from) else {
        return unchanged(state);
    };
    let mut state = state.clone();
    let gap = state.left.remove(at);
    let mut effects = Vec::new();
    match &mut state.phase {
        Phase::Running(running) if running.id == gap.id => {
            running.paused = running.paused.saturating_sub(gap.to - gap.from);
        }
        _ => effects.push(Effect::Counted(gap)),
    }
    Step { state, effects }
}

fn running(state: &State, running: &Running, event: &Event, settings: &Settings) -> Step {
    // The person may press before the first tick after a sleep or a start
    // of the app. The block is brought up to date first, and a block whose
    // time was up is closed at its own end and not at the press.
    let caught = match *event {
        Event::Pause { at } | Event::Stop { at } => caught_up(state, running, at),
        _ => (state.clone(), running.clone()),
    };
    let (state, running) = (&caught.0, &caught.1);
    if let Event::Pause { at } | Event::Stop { at } = *event
        && running.paused_at.is_none()
        && let Some(limit) = running.limit()
        && running.active(at) >= limit
    {
        return finish_work(state, running, at, limit);
    }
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
                seen: Some(at),
                ..running.clone()
            }),
            None => unchanged(state),
        },
        Event::Stop { at } => {
            let effects = vec![closed(state, running, at)];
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
        (_, Event::Count { from }) => count(state, *from),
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
            let mut state = state.clone();
            let offered = |gap: &Gap| at.saturating_sub(gap.to) < GAP_OFFERED;
            state.left.retain(offered);
            step(&state, Phase::Running(opened), vec![effect])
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

        /// Sends an event after the ticks an open app gives before it.
        pub fn send(&mut self, event: Event) {
            let at = match event {
                Event::Pause { at } | Event::Stop { at } | Event::Tick { at } => at,
                _ => 0,
            };
            while let Some(running) = self.running().filter(|block| block.paused_at.is_none()) {
                let next = running.seen.unwrap_or(at) + BEAT;
                if next >= at {
                    break;
                }
                self.raw(Event::Tick { at: next });
            }
            self.raw(event);
        }

        /// Sends an event with no tick before it, as after a sleep.
        pub fn raw(&mut self, event: Event) {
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
        timer.tick_until("09:00", "09:24");
        timer.raw(Event::Tick { at: at("09:27") });
        assert_eq!(timer.saved()[0].end, at("09:25"));
        assert!(matches!(&timer.state.phase, Phase::Break(rest) if rest.ends == at("09:30")));
        assert!(notices(&timer).is_empty(), "two minutes late is stale");
    }

    #[test]
    fn a_gap_in_a_break_ends_it_quietly_at_its_own_end() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:26");
        timer.raw(Event::Tick { at: at("14:00") });
        assert_eq!(timer.state.phase, Phase::Idle);
        assert_eq!(notices(&timer), [Notice::WorkDone]);
        assert_eq!(rests(&timer), [(Outcome::Taken, at("09:25"), at("09:30"))]);
        assert!(timer.state.left.is_empty());
    }

    #[test]
    fn a_sleep_is_left_out_of_the_block_and_can_be_counted_after_all() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:20");
        timer.raw(Event::Tick { at: at("17:00") });
        let gap = Gap {
            id: 7,
            from: at("09:20"),
            to: at("17:00"),
        };
        assert_eq!(timer.state.left, [gap]);
        assert_eq!(timer.running().unwrap().active(at("17:00")), 20 * MINUTE);
        // It reads back, so the offer is there after a restart.
        let text = serde_json::to_string(&timer.state).unwrap();
        assert_eq!(serde_json::from_str::<State>(&text).unwrap(), timer.state);
        // Five minutes late is not a gap.
        timer.raw(Event::Tick { at: at("17:05") });
        assert_eq!(timer.saved()[0].paused, 460 * MINUTE);
        assert_eq!(timer.saved()[0].end, at("17:05"));

        // The block is closed, so counting it changes its entry. Once.
        timer.raw(Event::Count { from: gap.from });
        timer.raw(Event::Count { from: gap.from });
        let counted = |effect: &&Effect| matches!(effect, Effect::Counted(_));
        assert_eq!(timer.effects.iter().filter(counted).count(), 1);
        assert!(timer.state.left.is_empty());

        // In an open block it is taken off the pause.
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 8);
        timer.raw(Event::Tick { at: at("12:00") });
        assert_eq!(timer.running().unwrap().active(at("12:00")), 0);
        timer.raw(Event::Count { from: at("09:00") });
        assert_eq!(timer.running().unwrap().active(at("12:00")), 180 * MINUTE);
    }

    #[test]
    fn a_stop_or_a_pause_before_the_first_tick_never_takes_in_the_gap() {
        // The app was closed at 09:10. It opens at 23:00 and the person
        // presses before any tick.
        let late = |event: fn(u64) -> Event, mode| {
            let mut timer = Harness::default();
            timer.start("09:00", mode, 7);
            timer.tick_until("09:00", "09:10");
            timer.raw(event(at("23:00")));
            timer.raw(Event::Stop {
                at: at("23:00") + 4,
            });
            timer.saved()[0].clone()
        };
        for mode in [Mode::Pomodoro, Mode::Stopwatch] {
            let stopped = late(|at| Event::Stop { at }, mode);
            let paused = late(|at| Event::Pause { at }, mode);
            for saved in [stopped, paused] {
                // It ends where the gap began, on the day it was worked.
                assert_eq!((saved.end, saved.paused), (at("09:10"), 0));
            }
        }
        // A block over its time by a late tick ends at its own end.
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:24");
        timer.raw(Event::Stop { at: at("09:27") });
        assert_eq!(timer.saved()[0].end, at("09:25"));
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
