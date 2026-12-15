//! The ways out of a break before it has run its length.
//!
//! - **Skip** ends the break and opens the next work block. A day has a
//!   set number of skips, three unless the settings say otherwise, and a
//!   skip past that number is ignored.
//! - **Postpone** opens a work block and brings the break back after five
//!   minutes of work. A break can be postponed once. Stopping the timer
//!   while a break is owed brings the break back at once.
//! - **The emergency exit** ends the break as aborted and uses no skip. It
//!   always works, so a break can never lock the person out.

use super::{Break, Effect, Outcome, Phase, Settings, State, Step, open, step, unchanged};

/// A postponement shorter than this is not a postponement.
const LEAST_POSTPONE: u64 = 60;

/// The skips used on a local day.
pub fn used(state: &State, day: i64) -> u32 {
    if state.skips_day == day {
        state.skips
    } else {
        0
    }
}

pub fn left(state: &State, day: i64, settings: &Settings) -> u32 {
    settings.skips_a_day.saturating_sub(used(state, day))
}

fn ended(rest: &Break, outcome: Outcome, at: u64) -> Effect {
    Effect::Rest {
        outcome,
        mode: rest.mode,
        project: rest.project.clone(),
        start: rest.started,
        end: at.clamp(rest.started, rest.ends),
    }
}

pub(super) fn skip(
    state: &State,
    rest: &Break,
    (at, day, id): (u64, i64, u64),
    settings: &Settings,
) -> Step {
    if left(state, day, settings) == 0 {
        return unchanged(state);
    }
    let (running, opened) = open(rest.mode, id, &rest.project, at);
    Step {
        state: State {
            phase: Phase::Running(running),
            skips_day: day,
            skips: used(state, day) + 1,
            left: state.left.clone(),
        },
        effects: vec![ended(rest, Outcome::Skipped, at), opened],
    }
}

pub(super) fn postpone(
    state: &State,
    rest: &Break,
    (at, id): (u64, u64),
    settings: &Settings,
) -> Step {
    if rest.postponed {
        return unchanged(state);
    }
    let (mut running, opened) = open(rest.mode, id, &rest.project, at);
    running.owed = Some(settings.postpone.max(LEAST_POSTPONE));
    let effects = vec![ended(rest, Outcome::Postponed, at), opened];
    step(state, Phase::Running(running), effects)
}

pub(super) fn exit(state: &State, rest: &Break, at: u64) -> Step {
    step(state, Phase::Idle, vec![ended(rest, Outcome::Aborted, at)])
}

/// What a break offers, for the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    /// Whole seconds of the break that are left.
    pub seconds_left: u64,
    pub skips_left: u32,
    pub can_postpone: bool,
}

/// None when no break is on.
pub fn offer(state: &State, at: u64, day: i64, settings: &Settings) -> Option<Offer> {
    let Phase::Break(rest) = &state.phase else {
        return None;
    };
    Some(Offer {
        seconds_left: rest.ends.saturating_sub(at),
        skips_left: left(state, day, settings),
        can_postpone: !rest.postponed,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Harness, MINUTE, at};
    use super::super::{Event, Mode};
    use super::*;

    const DAY: i64 = 20_775;

    /// A timer five seconds into the break after a Pomodoro.
    fn on_break() -> Harness {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Pomodoro, 1);
        timer.tick_until("09:24:55", "09:25:05");
        assert!(matches!(timer.state.phase, Phase::Break(_)));
        timer
    }

    fn outcomes(timer: &Harness) -> Vec<Outcome> {
        let outcome = |effect: &Effect| match effect {
            Effect::Rest { outcome, .. } => Some(*outcome),
            _ => None,
        };
        timer.effects.iter().filter_map(outcome).collect()
    }

    fn skip(timer: &mut Harness, time: &str, day: i64, id: u64) {
        let at = at(time);
        timer.send(Event::Skip { at, day, id });
    }

    #[test]
    fn a_skip_ends_the_break_as_skipped_and_opens_the_next_block() {
        let mut timer = on_break();
        skip(&mut timer, "09:26", DAY, 2);
        let running = timer.running().unwrap();
        assert_eq!((running.id, running.started), (2, at("09:26")));
        assert_eq!((running.mode, running.owed), (Mode::Pomodoro, None));
        assert_eq!(outcomes(&timer), [Outcome::Skipped]);
        let recorded = Effect::Rest {
            outcome: Outcome::Skipped,
            mode: Mode::Pomodoro,
            project: String::from("/Users/demo/src/demo-api"),
            start: at("09:25"),
            end: at("09:26"),
        };
        assert!(timer.effects.contains(&recorded));
        assert_eq!(left(&timer.state, DAY, &timer.settings), 2);
    }

    #[test]
    fn the_fourth_skip_of_a_day_is_ignored_and_a_new_day_starts_again() {
        let mut timer = on_break();
        let mut clock = 9 * 60 + 26;
        for id in 2..=4 {
            let time = format!("{:02}:{:02}", clock / 60, clock % 60);
            skip(&mut timer, &time, DAY, id);
            assert!(timer.running().is_some(), "skip {} was taken", id - 1);
            // The next Pomodoro runs into its own break.
            clock += 25;
            let time = format!("{:02}:{:02}", clock / 60, clock % 60);
            timer.send(Event::Tick { at: at(&time) });
            assert!(matches!(timer.state.phase, Phase::Break(_)));
        }
        let offered = offer(&timer.state, at("10:41"), DAY, &timer.settings).unwrap();
        assert_eq!((offered.skips_left, offered.can_postpone), (0, true));
        let before = timer.state.clone();
        skip(&mut timer, "10:42", DAY, 5);
        assert_eq!(timer.state, before, "the fourth is ignored");
        assert_eq!(outcomes(&timer).len(), 3);

        // The same break, looked at after midnight, may be skipped.
        assert_eq!(left(&timer.state, DAY + 1, &timer.settings), 3);
        skip(&mut timer, "10:43", DAY + 1, 5);
        assert_eq!(timer.running().map(|running| running.id), Some(5));
        assert_eq!((timer.state.skips_day, timer.state.skips), (DAY + 1, 1));
    }

    #[test]
    fn a_postponed_break_comes_back_after_5_minutes_of_work_and_only_once() {
        let mut timer = on_break();
        timer.send(Event::Postpone {
            at: at("09:26"),
            id: 2,
        });
        assert_eq!(timer.running().unwrap().owed, Some(5 * MINUTE));
        assert_eq!(left(&timer.state, DAY, &timer.settings), 3, "no skip used");
        // Two minutes of pause are not work.
        timer.send(Event::Pause { at: at("09:28") });
        timer.send(Event::Resume { at: at("09:30") });
        timer.tick_until("09:30", "09:32:59");
        assert!(timer.running().is_some());
        timer.send(Event::Tick { at: at("09:33") });
        let Phase::Break(rest) = timer.state.phase.clone() else {
            panic!("the break did not come back");
        };
        assert_eq!((rest.started, rest.ends), (at("09:33"), at("09:38")));
        let saved = timer.saved()[1];
        assert_eq!((saved.id, saved.end, saved.paused), (2, at("09:33"), 120));

        // A second postponement of the same break is ignored.
        let offered = offer(&timer.state, at("09:34"), DAY, &timer.settings).unwrap();
        assert_eq!((offered.can_postpone, offered.seconds_left), (false, 240));
        let before = timer.state.clone();
        timer.send(Event::Postpone {
            at: at("09:34"),
            id: 3,
        });
        assert_eq!(timer.state, before);
        timer.tick_until("09:34", "09:38");
        assert_eq!(timer.state.phase, Phase::Idle);
        assert_eq!(outcomes(&timer), [Outcome::Postponed, Outcome::Taken]);
    }

    #[test]
    fn stopping_the_timer_while_a_break_is_owed_brings_the_break_back() {
        let mut timer = on_break();
        timer.send(Event::Postpone {
            at: at("09:26"),
            id: 2,
        });
        timer.send(Event::Stop { at: at("09:27") });
        let Phase::Break(rest) = &timer.state.phase else {
            panic!("the stop got out of the break");
        };
        assert_eq!((rest.started, rest.ends), (at("09:27"), at("09:32")));
        assert!(rest.postponed);
        assert_eq!(timer.saved().len(), 2, "the minute of work is kept");
    }

    #[test]
    fn the_emergency_exit_ends_the_break_as_aborted_and_uses_no_skip() {
        let mut timer = on_break();
        timer.send(Event::Exit { at: at("09:26") });
        assert_eq!(timer.state.phase, Phase::Idle);
        assert_eq!(outcomes(&timer), [Outcome::Aborted]);
        assert_eq!(left(&timer.state, DAY, &timer.settings), 3);

        // It works with no skips left and after a postponement too.
        let mut timer = on_break();
        timer.settings.skips_a_day = 0;
        timer.send(Event::Postpone {
            at: at("09:26"),
            id: 2,
        });
        timer.tick_until("09:26", "09:31");
        skip(&mut timer, "09:32", DAY, 3);
        assert!(matches!(timer.state.phase, Phase::Break(_)), "no skips");
        timer.send(Event::Exit { at: at("09:32") });
        assert_eq!(timer.state.phase, Phase::Idle);
    }

    #[test]
    fn nothing_is_offered_and_nothing_happens_outside_a_break() {
        let mut timer = Harness::default();
        assert_eq!(offer(&timer.state, at("09:00"), DAY, &timer.settings), None);
        timer.start("09:00", Mode::Pomodoro, 1);
        let before = timer.state.clone();
        skip(&mut timer, "09:01", DAY, 2);
        timer.send(Event::Exit { at: at("09:01") });
        timer.send(Event::Postpone {
            at: at("09:01"),
            id: 2,
        });
        assert_eq!(timer.state, before);
    }
}
