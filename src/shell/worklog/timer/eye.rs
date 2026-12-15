//! The 20-20-20 rule: every 20 minutes of work, look at something 20 feet
//! away for 20 seconds.
//!
//! It counts work time only, so a pause delays it. A mark that falls 5
//! minutes or less before a break is skipped, because the break rests the
//! eyes anyway. Example: a Pomodoro has one mark, at 20 minutes, and its
//! break is 5 minutes later, so a Pomodoro never prompts.

use super::{Effect, Notice, Phase, Running, STALE, Settings, State, Step, step, unchanged};

/// Work between two prompts, in seconds.
pub const EVERY: u64 = 20 * 60;
/// How long a prompt shows.
pub const REST: u64 = 20;
/// No prompt when the work period ends this soon after it.
pub const NEAR_BREAK: u64 = 5 * 60;

/// What a tick does to the prompt of an open block that is not paused.
pub(super) fn tick(state: &State, running: &Running, at: u64, settings: &Settings) -> Step {
    let active = running.active(at);
    let marks = active / EVERY;
    if marks > running.eye_marks {
        let mark = marks * EVERY;
        let late = active - mark;
        let near = running
            .limit()
            .is_some_and(|limit| limit.saturating_sub(mark) <= NEAR_BREAK);
        let mut next = Running {
            eye_marks: marks,
            ..running.clone()
        };
        if !settings.eye_breaks || near || late > STALE {
            return step(state, Phase::Running(next), Vec::new());
        }
        next.eye_rest_until = Some(at - late + REST);
        let notify = Effect::Notify(Notice::EyeRest, running.mode);
        return step(state, Phase::Running(next), vec![notify]);
    }
    match running.eye_rest_until {
        Some(until) if at >= until || !settings.eye_breaks => {
            let cleared = Running {
                eye_rest_until: None,
                ..running.clone()
            };
            step(state, Phase::Running(cleared), Vec::new())
        }
        _ => unchanged(state),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Harness, at};
    use super::super::{Event, Mode};
    use super::*;

    fn prompts(timer: &Harness) -> usize {
        let eye = |effect: &&Effect| matches!(effect, Effect::Notify(Notice::EyeRest, _));
        timer.effects.iter().filter(eye).count()
    }

    fn rest_until(timer: &Harness) -> Option<u64> {
        timer.running().and_then(|running| running.eye_rest_until)
    }

    #[test]
    fn a_stopwatch_prompts_every_20_minutes_of_work_for_20_seconds() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.tick_until("09:00", "09:19:59");
        assert_eq!(prompts(&timer), 0);

        timer.send(Event::Tick { at: at("09:20") });
        assert_eq!(prompts(&timer), 1);
        assert_eq!(rest_until(&timer), Some(at("09:20:20")));

        timer.tick_until("09:20:01", "09:20:20");
        assert_eq!(rest_until(&timer), None);
        timer.tick_until("09:20:21", "10:00");
        assert_eq!(prompts(&timer), 3);
    }

    #[test]
    fn it_is_silent_when_it_is_switched_off() {
        let mut timer = Harness::default();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.tick_until("09:00", "10:00");
        assert_eq!(timer.effects.len(), 1, "only the block was opened");
        assert_eq!(timer.running().unwrap().eye_marks, 3, "marks still pass");
    }

    #[test]
    fn it_counts_work_time_only_so_a_pause_delays_the_prompt() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.send(Event::Pause { at: at("09:10") });
        timer.tick_until("09:10", "09:30");
        timer.send(Event::Resume { at: at("09:30") });
        timer.tick_until("09:30", "09:39:59");
        assert_eq!(prompts(&timer), 0);
        timer.send(Event::Tick { at: at("09:40") });
        assert_eq!(prompts(&timer), 1);
    }

    #[test]
    fn the_mark_5_minutes_before_a_pomodoro_break_is_skipped() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Pomodoro, 7);
        timer.tick_until("09:00", "09:25");
        assert_eq!(prompts(&timer), 0);
    }

    #[test]
    fn deep_work_prompts_four_times_in_90_minutes() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Deep, 7);
        timer.tick_until("09:00", "10:30");
        assert_eq!(prompts(&timer), 4);
    }

    #[test]
    fn a_long_gap_shows_one_prompt_at_most_and_none_for_a_stale_mark() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.raw(Event::Tick { at: at("11:07") });
        // The gap was counted after all: 127 minutes, six marks passed.
        timer.raw(Event::Count { from: at("09:00") });
        timer.raw(Event::Tick { at: at("11:07:01") });
        assert_eq!(prompts(&timer), 0);
        timer.tick_until("11:07:02", "11:20");
        assert_eq!(prompts(&timer), 1);
    }

    #[test]
    fn a_pause_clears_a_prompt_that_is_showing() {
        let mut timer = Harness::eyes();
        timer.start("09:00", Mode::Stopwatch, 7);
        timer.tick_until("09:00", "09:20:05");
        assert!(rest_until(&timer).is_some());
        timer.send(Event::Pause { at: at("09:20:05") });
        assert_eq!(rest_until(&timer), None);
    }
}
