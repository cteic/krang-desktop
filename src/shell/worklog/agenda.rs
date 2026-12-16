//! What a calendar feed has on one local day.
//!
//! Zones: a UTC time is exact. A time in the Mac's own zone, and a time
//! with no zone, is converted with the Mac's own rules. A time in any other
//! named zone is NOT converted, because the app carries no zone database:
//! it is drawn at the wall time the calendar wrote, and says its zone.

use std::collections::HashMap;

use super::ics::{Event, Feed, Stamp};
use super::recur;
use super::zone::{DAY, Zone};

/// One event as the day view draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    /// The moments it starts and ends. For a whole-day event these are the
    /// local midnights around it.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// The zone its time was written in, when that zone was not converted.
    pub unconverted: Option<String>,
}

fn is_utc(zone: &str) -> bool {
    matches!(zone, "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT" | "Z")
}

/// The zone of a stamp that this Mac cannot convert.
fn foreign<'a>(stamp: &'a Stamp, zone: &Zone) -> Option<&'a str> {
    match stamp {
        Stamp::Wall {
            zone: Some(name), ..
        } if !is_utc(name) && !zone.is(name) => Some(name),
        _ => None,
    }
}

/// The moment of a wall time written the way `like` was.
fn moment_like(like: &Stamp, wall: i64, zone: &Zone) -> i64 {
    match like {
        Stamp::Utc(_) => wall,
        Stamp::Wall {
            zone: Some(name), ..
        } if is_utc(name) => wall,
        Stamp::Day(_) | Stamp::Wall { .. } => zone.moment(wall),
    }
}

fn moment(stamp: &Stamp, zone: &Zone) -> i64 {
    moment_like(stamp, stamp.wall(), zone)
}

/// How long a timed event lasts in seconds, or a whole-day event in days.
fn length(event: &Event, zone: &Zone) -> i64 {
    match (&event.start, &event.end) {
        (Stamp::Day(start), Some(Stamp::Day(end))) => (end - start).max(1),
        (Stamp::Day(_), _) => (event.length.unwrap_or(DAY) / DAY).max(1),
        (start, Some(end)) => (moment(end, zone) - moment(start, zone)).max(0),
        (_, None) => event.length.unwrap_or(0).max(0),
    }
}

/// The most events one calendar puts on one day. It keeps a feed that is
/// wrong, or made to do harm, from stopping the window.
pub const MOST_A_DAY: usize = 200;

/// Whether an event may touch a day, from the times as they were written:
/// a quick look that leaves out most of a long calendar.
fn near(event: &Event, day: i64) -> bool {
    let first = event.start.wall();
    let last = match &event.repeat {
        None => first,
        Some(rule) => {
            let until = rule.until.as_ref().map(Stamp::wall);
            rule.last.or(until).unwrap_or(i64::MAX)
        }
    };
    // Three days hold any zone, and the length of a day with no end.
    let slack = 3 * DAY;
    first < day * DAY + slack && last.saturating_add(event.span() + slack) >= day * DAY
}

impl Feed {
    /// How many events repeat by a rule the app does not read. Each shows
    /// its first time only.
    pub fn unread_rules(&self) -> usize {
        let unread = |event: &&Event| {
            let rule = event.rule.is_some() && event.repeat.is_none();
            !event.cancelled && (event.extra_dates || rule)
        };
        self.events.iter().filter(unread).count()
    }

    /// How many events are written in a zone this Mac does not convert.
    pub fn unconverted(&self, zone: &Zone) -> usize {
        let live = self.events.iter().filter(|event| !event.cancelled);
        live.filter(|event| foreign(&event.start, zone).is_some())
            .count()
    }

    /// The events that touch a local day, whole-day ones first, then by
    /// start. A cancelled event is left out, and so is every one past
    /// [`MOST_A_DAY`].
    pub fn on_day(&self, zone: &Zone, day: i64) -> Vec<Shown> {
        let (from, to) = (zone.day_start(day), zone.day_start(day + 1));
        let mut shown = Vec::new();
        // The repeats that another event replaces, by the event's id. A
        // cancelled replacement still takes its repeat away.
        let mut replaced: HashMap<&str, Vec<&Stamp>> = HashMap::new();
        for event in self.events.iter().filter(|event| !event.uid.is_empty()) {
            if let Some(stamp) = &event.replaces {
                replaced.entry(&event.uid).or_default().push(stamp);
            }
        }
        let live = self.events.iter().filter(|event| !event.cancelled);
        for event in live.filter(|event| near(event, day)) {
            if shown.len() >= MOST_A_DAY {
                break;
            }
            let all_day = matches!(event.start, Stamp::Day(_));
            let length = length(event, zone);
            let first = event.start.wall();
            // Zones are at most 14 hours from UTC, so two days each side
            // of the day holds every wall time that can touch it.
            let reach = if all_day { length * DAY } else { length };
            let window = (day * DAY - 2 * DAY - reach, day * DAY + 3 * DAY);
            let rule = event.repeat.as_ref();
            let walls = match rule {
                Some(rule) => {
                    let until = rule.until.as_ref().map(|until| match until {
                        Stamp::Day(last) => zone.day_start(last + 1) - 1,
                        other => moment(other, zone),
                    });
                    let ended = |wall: i64| {
                        until.is_some_and(|until| moment_like(&event.start, wall, zone) > until)
                    };
                    recur::starts(rule, first, window.0, window.1, ended)
                }
                None => vec![first],
            };
            // A repeat that another event replaces is left to that event.
            let replaced = replaced.get(event.uid.as_str()).filter(|_| rule.is_some());
            let replaced = replaced.into_iter().flatten().copied();
            let excluded: Vec<i64> = event
                .excluded
                .iter()
                .chain(replaced)
                .filter(|stamp| (window.0 - DAY..window.1 + DAY).contains(&stamp.wall()))
                .map(|stamp| moment(stamp, zone))
                .collect();
            for wall in walls {
                let start = moment_like(&event.start, wall, zone);
                let end = if all_day {
                    zone.moment(wall + length * DAY)
                } else {
                    start + length
                };
                let touches = start < to && (end > from || start >= from);
                if touches && !excluded.contains(&start) {
                    shown.push(Shown {
                        title: event.title.clone(),
                        start,
                        end,
                        all_day,
                        unconverted: foreign(&event.start, zone).map(str::to_string),
                    });
                }
            }
        }
        shown.sort_by(|a, b| {
            let key = |shown: &Shown| (!shown.all_day, shown.start, shown.end);
            key(a).cmp(&key(b)).then_with(|| a.title.cmp(&b.title))
        });
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::spend::day_of;
    use crate::shell::worklog::ics::read;
    use crate::shell::worklog::zone::clock_text;

    fn event(lines: &str) -> String {
        format!("BEGIN:VEVENT\n{lines}\nEND:VEVENT\n")
    }

    /// Each event of a day as `09:00-09:30 Title`, in a zone an hour ahead
    /// of UTC that is called Europe/Paris.
    fn day(feed: &Feed, month: u32, date: u32) -> Vec<String> {
        let zone = Zone::fixed("Europe/Paris", 3600);
        let shown = feed.on_day(&zone, day_of(2026, month, date));
        let line = |shown: &Shown| {
            let (start, end) = (zone.wall(shown.start), zone.wall(shown.end));
            let span = if shown.all_day {
                String::from("all day")
            } else {
                format!("{}-{}", clock_text(start), clock_text(end))
            };
            match &shown.unconverted {
                Some(zone) => format!("{span} {} [{zone}]", shown.title),
                None => format!("{span} {}", shown.title),
            }
        };
        shown.iter().map(line).collect()
    }

    #[test]
    fn each_kind_of_time_lands_on_the_local_day() {
        let feed = read(&[
            event("SUMMARY:Utc\nDTSTART:20260302T083000Z\nDTEND:20260302T090000Z"),
            event("SUMMARY:Local\nDTSTART;TZID=Europe/Paris:20260302T140000\nDURATION:PT45M"),
            event("SUMMARY:Floating\nDTSTART:20260302T160000\nDTEND:20260302T170000"),
            event("SUMMARY:Named utc\nDTSTART;TZID=UTC:20260302T100000\nDTEND;TZID=UTC:20260302T103000"),
            event("SUMMARY:Elsewhere\nDTSTART;TZID=Asia/Tokyo:20260302T180000\nDTEND;TZID=Asia/Tokyo:20260302T190000"),
            event("SUMMARY:Holiday\nDTSTART;VALUE=DATE:20260302\nDTEND;VALUE=DATE:20260304"),
            event("SUMMARY:Off\nDTSTART:20260302T120000Z\nSTATUS:CANCELLED"),
            event("SUMMARY:Late\nDTSTART:20260302T223000Z\nDTEND:20260303T003000Z"),
        ]
        .concat());
        assert_eq!(
            day(&feed, 3, 2),
            [
                "all day Holiday",
                "09:30-10:00 Utc",
                "11:00-11:30 Named utc",
                "14:00-14:45 Local",
                "16:00-17:00 Floating",
                // Not converted: drawn at the time its own zone wrote.
                "18:00-19:00 Elsewhere [Asia/Tokyo]",
                "23:30-01:30 Late",
            ]
        );
        // The holiday ends before its DTEND day, and Late runs on.
        assert_eq!(day(&feed, 3, 3), ["all day Holiday", "23:30-01:30 Late"]);
        assert!(day(&feed, 3, 4).is_empty());
        assert!(day(&feed, 3, 1).is_empty());
        let zone = Zone::fixed("Europe/Paris", 3600);
        assert_eq!(feed.unconverted(&zone), 1);
        assert_eq!(feed.unconverted(&Zone::fixed("Asia/Tokyo", 9 * 3600)), 1);
        assert_eq!(feed.unread_rules(), 0);
    }

    #[test]
    fn repeats_leave_out_exdates_and_the_times_another_event_replaces() {
        let feed = read(&[
            event(
                "UID:standup\nSUMMARY:Stand-up\nDTSTART;TZID=Europe/Paris:20260302T093000\n\
DTEND;TZID=Europe/Paris:20260302T094500\nRRULE:FREQ=DAILY;UNTIL=20260306T083000Z\n\
EXDATE;TZID=Europe/Paris:20260303T093000",
            ),
            // Wednesday's stand-up was moved to 11:00.
            event(
                "UID:standup\nSUMMARY:Stand-up (moved)\nRECURRENCE-ID;TZID=Europe/Paris:20260304T093000\n\
DTSTART;TZID=Europe/Paris:20260304T110000\nDTEND;TZID=Europe/Paris:20260304T111500",
            ),
            event("UID:gym\nSUMMARY:Gym\nDTSTART;VALUE=DATE:20260302\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=3"),
        ]
        .concat());
        assert_eq!(day(&feed, 3, 2), ["all day Gym", "09:30-09:45 Stand-up"]);
        assert!(day(&feed, 3, 3).is_empty(), "the EXDATE");
        assert_eq!(
            day(&feed, 3, 4),
            ["all day Gym", "11:00-11:15 Stand-up (moved)"]
        );
        assert_eq!(day(&feed, 3, 5), ["09:30-09:45 Stand-up"]);
        // UNTIL is the moment of Friday's stand-up, which still happens.
        assert_eq!(day(&feed, 3, 6), ["09:30-09:45 Stand-up"]);
        assert!(day(&feed, 3, 7).is_empty());
        assert_eq!(day(&feed, 3, 9), ["all day Gym"]);
        assert!(
            day(&feed, 3, 11).is_empty(),
            "the count of three is used up"
        );
    }

    #[test]
    fn a_rule_that_is_not_read_shows_the_first_time_only_and_is_counted() {
        let feed = read(&[
            event("SUMMARY:Rent\nDTSTART;VALUE=DATE:20260302\nRRULE:FREQ=MONTHLY;BYMONTHDAY=2"),
            event("SUMMARY:Extra\nDTSTART:20260302T100000Z\nRRULE:FREQ=DAILY;COUNT=2\nRDATE:20260310T100000Z"),
            event("SUMMARY:Daily\nDTSTART:20260302T120000Z\nRRULE:FREQ=DAILY"),
        ]
        .concat());
        assert_eq!(feed.unread_rules(), 2);
        assert_eq!(
            day(&feed, 3, 2),
            ["all day Rent", "11:00-11:00 Extra", "13:00-13:00 Daily"]
        );
        assert_eq!(day(&feed, 4, 2), ["13:00-13:00 Daily"], "no Rent in April");
    }

    #[test]
    fn a_feed_made_to_do_harm_costs_a_day_only_a_little() {
        // Each of these asks for the most steps, on the last day of them.
        let old = event("SUMMARY:Old\nDTSTART:19260302T090000Z\nRRULE:FREQ=DAILY;COUNT=40000");
        let long =
            event("SUMMARY:Long\nDTSTART:19260302T090000Z\nDURATION:P36500D\nRRULE:FREQ=DAILY");
        let feed = read(&[old.repeat(6_000), long.repeat(200)].concat());
        assert_eq!(feed.events.len(), 6_200);
        // The last thousand and the long ones show their first time only.
        assert_eq!(feed.unread_rules(), 1_200);
        assert!(feed.events.iter().all(|event| {
            event
                .repeat
                .as_ref()
                .is_none_or(|rule| rule.count.is_none())
        }));
        assert_eq!(day(&feed, 3, 2).len(), MOST_A_DAY);
        // Far from the first time, no step before the day is made.
        let quiet = read(&event(
            "SUMMARY:Gone\nDTSTART:20200302T090000Z\nRRULE:FREQ=DAILY;COUNT=5",
        ));
        assert!(!near(&quiet.events[0], day_of(2026, 3, 2)));
        assert!(near(&quiet.events[0], day_of(2020, 3, 6)));
    }
}
