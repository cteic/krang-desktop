//! The repeat rules the calendar viewer reads: every so many days or weeks.
//!
//! Read: `FREQ=DAILY` and `FREQ=WEEKLY` with `INTERVAL`, `BYDAY` (plain
//! days such as `MO`), `UNTIL`, `COUNT` and `WKST`. Any other rule, and any
//! other part, is not read: [`rule`] gives None, and the viewer then shows
//! the event's first time only and counts it. Nothing is guessed.

use super::ics::{self, Stamp};
use super::zone::{DAY, weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Every so many days. False is every so many weeks.
    pub daily: bool,
    pub interval: i64,
    /// The days of the week it falls on: 0 is Monday. Empty is every day
    /// for a daily rule, and the day of the first time for a weekly one.
    pub days: Vec<u32>,
    pub until: Option<Stamp>,
    pub count: Option<u64>,
    /// The last time it gives, as a wall time: [`Rule::bounded`] sets it.
    pub last: Option<i64>,
    /// The day a week starts on, which matters for every second week.
    pub week_start: u32,
}

fn day_named(name: &str) -> Option<u32> {
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    names
        .iter()
        .position(|known| *known == name)
        .map(|at| at as u32)
}

/// A rule this app reads, or None for one it does not.
pub fn rule(text: &str) -> Option<Rule> {
    let mut daily = None;
    let mut rule = Rule {
        daily: true,
        interval: 1,
        days: Vec::new(),
        until: None,
        count: None,
        last: None,
        week_start: 0,
    };
    for part in text.trim().split(';').filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=')?;
        match key.trim().to_uppercase().as_str() {
            "FREQ" => {
                daily = Some(match value.to_uppercase().as_str() {
                    "DAILY" => true,
                    "WEEKLY" => false,
                    _ => return None,
                });
            }
            "INTERVAL" => rule.interval = value.parse().ok().filter(|interval| *interval >= 1)?,
            "COUNT" => rule.count = Some(value.parse().ok()?),
            "UNTIL" => rule.until = Some(ics::stamp(value, None)?),
            "WKST" => rule.week_start = day_named(&value.to_uppercase())?,
            "BYDAY" => {
                for name in value.split(',') {
                    rule.days.push(day_named(&name.trim().to_uppercase())?);
                }
            }
            _ => return None,
        }
    }
    rule.daily = daily?;
    Some(rule)
}

/// The most days one event is stepped through: over 100 years.
const STEPS: i64 = 40_000;

impl Rule {
    /// The rule with its count turned into its last time. A count is
    /// stepped from the first time, which takes long for an old event, so
    /// it is done once and not for each day that is shown.
    pub fn bounded(self, first: i64) -> Self {
        if self.count.is_none() {
            return self;
        }
        let all = starts(&self, first, first, first + STEPS * DAY, |_| false);
        Self {
            count: None,
            last: Some(all.last().copied().unwrap_or(first - 1)),
            ..self
        }
    }
}

/// The wall times a rule gives from `from` up to but not `to`, for an event
/// that first starts at `first`. All three are wall times in the event's
/// own zone, so a 09:00 event stays at 09:00 through a clock change.
/// `ended` says whether a time is after the rule's UNTIL.
pub fn starts(
    rule: &Rule,
    first: i64,
    from: i64,
    to: i64,
    ended: impl Fn(i64) -> bool,
) -> Vec<i64> {
    let (first_day, of_day) = (first.div_euclid(DAY), first.rem_euclid(DAY));
    let week = |day: i64| (day + 3 - i64::from(rule.week_start)).div_euclid(7);
    let weekly = [weekday(first_day)];
    let days: &[u32] = match (rule.daily, rule.days.is_empty()) {
        (false, true) => &weekly,
        _ => &rule.days,
    };
    let fits = |day: i64| {
        let on_day = days.is_empty() || days.contains(&weekday(day));
        let in_step = if rule.daily {
            (day - first_day) % rule.interval == 0
        } else {
            (week(day) - week(first_day)) % rule.interval == 0
        };
        on_day && in_step
    };
    // A count is of every time from the first, so it is stepped from the
    // first. With no count, the days before the window need no steps.
    let begin = match rule.count {
        Some(_) => first_day,
        None => first_day.max(from.div_euclid(DAY) - 1),
    };
    let mut found = Vec::new();
    let fitting = (begin..begin + STEPS).filter(|day| fits(*day));
    for (day, made) in fitting.zip(1u64..) {
        let wall = day * DAY + of_day;
        let past = wall >= to || rule.last.is_some_and(|last| wall > last);
        if past || ended(wall) || rule.count.is_some_and(|count| made > count) {
            break;
        }
        if wall >= from {
            found.push(wall);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::spend::{date, day_of};

    /// 09:00 on Monday 2 March 2026.
    const FIRST: i64 = 20_514 * DAY + 9 * 3600;

    /// The March days a rule gives, with no UNTIL.
    fn march(text: &str) -> Vec<u32> {
        let rule = rule(text).unwrap();
        let from = day_of(2026, 3, 1) * DAY;
        let to = day_of(2026, 4, 1) * DAY;
        let starts = starts(&rule, FIRST, from, to, |_| false);
        assert!(starts.iter().all(|wall| wall.rem_euclid(DAY) == 9 * 3600));
        starts
            .iter()
            .map(|wall| date(wall.div_euclid(DAY)).2)
            .collect()
    }

    #[test]
    fn daily_rules_step_by_their_interval_and_stop_at_their_count() {
        assert_eq!(day_of(2026, 3, 2), 20_514);
        assert_eq!(march("FREQ=DAILY;COUNT=4"), [2, 3, 4, 5]);
        assert_eq!(march("FREQ=DAILY;INTERVAL=10"), [2, 12, 22]);
        assert_eq!(march("FREQ=DAILY;INTERVAL=3;COUNT=3"), [2, 5, 8]);
        // Weekdays only, as many calendars write "every working day".
        assert_eq!(
            march("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=7"),
            [2, 3, 4, 5, 6, 9, 10]
        );
    }

    #[test]
    fn weekly_rules_fall_on_their_days_every_so_many_weeks() {
        assert_eq!(march("FREQ=WEEKLY"), [2, 9, 16, 23, 30]);
        assert_eq!(march("FREQ=WEEKLY;BYDAY=MO,TH;COUNT=5"), [2, 5, 9, 12, 16]);
        assert_eq!(
            march("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR"),
            [2, 6, 16, 20, 30]
        );
        // With weeks that start on Friday, Friday 6 March is already in
        // the next week, which every second week skips.
        assert_eq!(
            march("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;WKST=FR"),
            [2, 13, 16, 27, 30]
        );
    }

    #[test]
    fn a_window_far_from_the_first_time_is_reached_and_until_ends_it() {
        let rule = rule("FREQ=WEEKLY;INTERVAL=2").unwrap();
        // Monday 1 March 2027 is 52 weeks on: an even week.
        let day = day_of(2027, 3, 1);
        let found = starts(&rule, FIRST, day * DAY, (day + 1) * DAY, |_| false);
        assert_eq!(found, [day * DAY + 9 * 3600]);
        let odd = starts(&rule, FIRST, (day + 7) * DAY, (day + 8) * DAY, |_| false);
        assert!(odd.is_empty());
        let until = (day - 1) * DAY;
        let ended = starts(&rule, FIRST, day * DAY, (day + 1) * DAY, |wall| {
            wall > until
        });
        assert!(ended.is_empty());
        // A time before the window is not given.
        let before = starts(&rule, FIRST, FIRST + 1, FIRST + DAY, |_| false);
        assert!(before.is_empty());
    }

    #[test]
    fn a_count_becomes_the_same_last_time() {
        let (from, to) = (FIRST - DAY, FIRST + 400 * DAY);
        for text in [
            "FREQ=DAILY;COUNT=4",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;COUNT=9",
            "FREQ=WEEKLY;COUNT=0",
            "FREQ=DAILY;BYDAY=SU;COUNT=1",
        ] {
            let counted = rule(text).unwrap();
            let bounded = counted.clone().bounded(FIRST);
            assert_eq!(bounded.count, None);
            let of = |rule| starts(rule, FIRST, from, to, |_| false);
            assert_eq!(of(&counted), of(&bounded), "{text}");
        }
    }

    #[test]
    fn a_rule_the_app_does_not_read_is_none() {
        let read = rule("FREQ=WEEKLY;UNTIL=20260401T000000Z;BYDAY=TU").unwrap();
        assert_eq!(read.until, Some(Stamp::Utc(day_of(2026, 4, 1) * DAY)));
        assert_eq!((read.daily, read.days.as_slice()), (false, &[1][..]));
        for unread in [
            "FREQ=MONTHLY;BYMONTHDAY=1",
            "FREQ=YEARLY",
            "FREQ=WEEKLY;BYDAY=1MO",
            "FREQ=DAILY;BYHOUR=9,15",
            "FREQ=WEEKLY;BYSETPOS=-1",
            "FREQ=DAILY;INTERVAL=0",
            "INTERVAL=2",
            "FREQ=DAILY;COUNT=many",
            "FREQ=DAILY;UNTIL=soon",
        ] {
            assert_eq!(rule(unread), None, "{unread}");
        }
    }
}
