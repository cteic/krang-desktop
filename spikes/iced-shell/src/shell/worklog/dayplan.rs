//! The plan for one day: how many hours to work, when to stop, and the
//! mode the timer starts in.
//!
//! `dayplan.jsonl` in the state folder has one line per change. The newest
//! line for a day is that day's plan, and every earlier one stays in the
//! file. A plan nudges and never locks: at the stop time the app says so
//! once, and the timer goes on if the person goes on.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::timer::Mode;
use super::totals::{clock_from, length_from, spell};
use super::zone::{clock_text, day_text};

pub fn file(dir: &Path) -> PathBuf {
    dir.join("dayplan.jsonl")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// The local day, as `2026-03-02`.
    pub day: String,
    /// The hours to work, in seconds.
    pub target: u64,
    /// When to stop, in seconds after local midnight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<u64>,
    /// The mode the day's blocks start in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    #[serde(default)]
    pub written: u64,
}

/// A plan from what was typed: hours as `7.5` or `7h30`, and a stop time
/// as `18:00` or nothing.
pub fn typed(
    day: i64,
    hours: &str,
    stop: &str,
    mode: Option<Mode>,
    now: u64,
) -> Result<Plan, String> {
    let hours = hours.trim();
    let plain = hours.parse::<f64>().ok().filter(|hours| hours.is_finite());
    let target = match plain {
        Some(hours) if hours > 0.0 && hours <= 24.0 => Some((hours * 60.0).round() as u64 * 60),
        Some(_) => None,
        None => length_from(hours),
    };
    let target =
        target.ok_or("The hours are not a number such as 7.5 or a length such as 7h30.")?;
    let stop = match stop.trim() {
        "" => None,
        stop => Some(clock_from(stop).ok_or("The stop time is not a time such as 18:00.")? as u64),
    };
    Ok(Plan {
        day: day_text(day),
        target,
        stop,
        mode,
        written: now,
    })
}

/// The plan for a local day: the newest line that names it.
pub fn on(dir: &Path, day: i64) -> Option<Plan> {
    let text = std::fs::read_to_string(file(dir)).unwrap_or_default();
    let day = day_text(day);
    let read = |line| serde_json::from_str::<Plan>(line).ok();
    let mut plans = text.lines().filter_map(read);
    plans.rfind(|plan| plan.day == day)
}

pub fn keep(dir: &Path, plan: &Plan) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut line = serde_json::to_vec(plan).map_err(std::io::Error::other)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file(dir))?;
    file.write_all(&line)
}

impl Plan {
    fn stop_text(&self) -> Option<String> {
        self.stop.map(|stop| clock_text(stop as i64))
    }

    /// Worked hours against the plan, such as "5 h 10 min of 7 h 30 min,
    /// stop at 18:00". `of_day` is the time now, in seconds after local
    /// midnight.
    pub fn line(&self, worked: u64, of_day: u64) -> String {
        let hours = format!("{} of {}", spell(worked), spell(self.target));
        let hours = if worked >= self.target {
            format!("Target reached: {hours}")
        } else {
            hours
        };
        match (self.stop_text(), self.past_stop(of_day)) {
            (Some(stop), true) => format!("{hours}. It is past {stop}, the time you set to stop."),
            (Some(stop), false) => format!("{hours}, stop at {stop}"),
            (None, _) => hours,
        }
    }

    pub fn past_stop(&self, of_day: u64) -> bool {
        self.stop.is_some_and(|stop| of_day >= stop)
    }

    /// The words of the nudge at the stop time. It names no project.
    pub fn nudge(&self, worked: u64) -> (String, String) {
        let stop = self.stop_text().unwrap_or_default();
        (
            format!("It is {stop}, the time you set to stop"),
            format!(
                "{} worked of {} planned.",
                spell(worked),
                spell(self.target)
            ),
        )
    }
}

/// Whether the stop time's nudge is due: the stop time has come, a block
/// or a break is open, and today's nudge was not given yet.
pub fn nudge_due(plan: Option<&Plan>, of_day: u64, timer_open: bool, nudged_today: bool) -> bool {
    timer_open && !nudged_today && plan.is_some_and(|plan| plan.past_stop(of_day))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monday 2 March 2026, counted from 1970.
    const DAY: i64 = 20_514;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-dayplan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_plan_is_read_from_hours_a_stop_time_and_a_mode() {
        let plan = typed(DAY, "7.5", "18:00", Some(Mode::Deep), 9).unwrap();
        assert_eq!((plan.day.as_str(), plan.target), ("2026-03-02", 27_000));
        assert_eq!((plan.stop, plan.mode), (Some(64_800), Some(Mode::Deep)));
        assert_eq!(typed(DAY, " 7h30 ", "", None, 9).unwrap().target, 27_000);
        assert_eq!(typed(DAY, "8", " ", None, 9).unwrap().stop, None);
        for hours in ["", "0", "-2", "25", "lots", "nan", "inf"] {
            assert!(typed(DAY, hours, "18:00", None, 9).is_err(), "{hours}");
        }
        let refused = typed(DAY, "7.5", "25:00", None, 9).unwrap_err();
        assert_eq!(refused, "The stop time is not a time such as 18:00.");
    }

    #[test]
    fn the_newest_line_for_a_day_is_its_plan_and_nothing_is_overwritten() {
        let dir = scratch("newest");
        assert_eq!(on(&dir, DAY), None);
        keep(&dir, &typed(DAY, "8", "17:30", None, 1).unwrap()).unwrap();
        keep(&dir, &typed(DAY + 1, "4", "", None, 2).unwrap()).unwrap();
        let changed = typed(DAY, "7.5", "18:00", Some(Mode::Pomodoro), 3).unwrap();
        keep(&dir, &changed).unwrap();
        assert_eq!(on(&dir, DAY), Some(changed));
        assert_eq!(on(&dir, DAY + 1).map(|plan| plan.target), Some(14_400));
        assert_eq!(on(&dir, DAY + 2), None);
        let text = std::fs::read_to_string(file(&dir)).unwrap();
        assert_eq!(text.lines().count(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_line_shows_worked_hours_against_the_plan() {
        let plan = typed(DAY, "7.5", "18:00", None, 9).unwrap();
        let (noon, six) = (12 * 3600, 18 * 3600);
        assert_eq!(
            plan.line(18_600, noon),
            "5 h 10 min of 7 h 30 min, stop at 18:00"
        );
        assert_eq!(
            plan.line(27_600, noon),
            "Target reached: 7 h 40 min of 7 h 30 min, stop at 18:00"
        );
        assert_eq!(
            plan.line(18_600, six),
            "5 h 10 min of 7 h 30 min. It is past 18:00, the time you set to stop."
        );
        let open = typed(DAY, "6", "", None, 9).unwrap();
        assert_eq!(open.line(3600, six), "1 h of 6 h");
        assert!(!open.past_stop(six));
    }

    #[test]
    fn the_nudge_comes_once_at_the_stop_time_while_the_timer_is_open() {
        let plan = typed(DAY, "7.5", "18:00", None, 9).unwrap();
        let (before, after) = (18 * 3600 - 1, 18 * 3600);
        assert!(!nudge_due(Some(&plan), before, true, false));
        assert!(nudge_due(Some(&plan), after, true, false));
        assert!(!nudge_due(Some(&plan), after, true, true), "once a day");
        assert!(
            !nudge_due(Some(&plan), after, false, false),
            "nothing is open"
        );
        assert!(!nudge_due(None, after, true, false));
        let (title, body) = plan.nudge(18_600);
        assert_eq!(title, "It is 18:00, the time you set to stop");
        assert_eq!(body, "5 h 10 min worked of 7 h 30 min planned.");
    }
}
