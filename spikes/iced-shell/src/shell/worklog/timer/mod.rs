//! The work timer's rules: three modes, pause and resume, and the break
//! that follows a finished work period.
//!
//! [`transition`] is the whole timer. It holds no timers and reads no
//! clock: every timed event carries its own time, in seconds since 1970.
//! Time worked is always the clock less the saved start and the pauses,
//! never a count of ticks, so a late tick or a restart cannot make it drift.
//! Example: a Pomodoro started at 09:00 that gets its first tick at 09:27
//! is closed at 09:25.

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

fn tick_running(state: &State, running: &Running, at: u64) -> Step {
    if running.paused_at.is_some() {
        return unchanged(state);
    }
    match running.limit() {
        Some(limit) if running.active(at) >= limit => finish_work(state, running, at, limit),
        _ => unchanged(state),
    }
}

fn running(state: &State, running: &Running, event: &Event) -> Step {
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
        Event::Stop { at } => step(state, Phase::Idle, vec![closed(running, at)]),
        Event::Tick { at } => tick_running(state, running, at),
        _ => unchanged(state),
    }
}

/// The whole timer. A pure function: it holds no timers and reads no
/// clock. Every timed event carries its own `at`. An event that changes
/// nothing gives back an equal state and no effects.
pub fn transition(state: &State, event: &Event, _settings: &Settings) -> Step {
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
        // A break ends by itself. Starting or stopping does not end it.
        (Phase::Break(rest), Event::Tick { at }) => tick_break(state, rest, *at, Vec::new()),
        (Phase::Break(_), _) => unchanged(state),
        (Phase::Running(open), event) => running(state, open, event),
    }
}
