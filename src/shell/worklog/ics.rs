//! A small reader for iCalendar text (RFC 5545), the format of a `.ics`
//! feed: the events and nothing else.
//!
//! It reads VEVENT with SUMMARY, DTSTART, DTEND or DURATION, STATUS, RRULE,
//! EXDATE and RECURRENCE-ID. Lines are unfolded and text is unescaped. It
//! keeps each time as the calendar wrote it: a whole day, a UTC time, or a
//! time on the wall clock of a named zone. `agenda` turns those into
//! moments. Alarms, attendees and every other part are skipped.

use crate::shell::spend::day_of;

use super::recur::{self, Rule};
use super::zone::DAY;

/// A day or a time as the calendar wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stamp {
    /// A whole day, counted from 1 January 1970.
    Day(i64),
    /// A moment in UTC.
    Utc(i64),
    /// A wall time, in seconds as if it were UTC. With no zone it is
    /// "floating": the same wall time wherever the reader is.
    Wall { wall: i64, zone: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub start: Stamp,
    pub end: Option<Stamp>,
    /// DURATION in seconds, when the event has no DTEND.
    pub length: Option<i64>,
    /// The RRULE as written.
    pub rule: Option<String>,
    /// The RRULE as this app steps through it. None is an event that does
    /// not repeat, or one with a rule that is not read.
    pub repeat: Option<Rule>,
    /// Times the rule gives that are left out (EXDATE).
    pub excluded: Vec<Stamp>,
    /// Whether the event names extra times of its own (RDATE).
    pub extra_dates: bool,
    /// The time of the repeat this event replaces (RECURRENCE-ID).
    pub replaces: Option<Stamp>,
    pub cancelled: bool,
}

impl Stamp {
    /// The time as it was written, in seconds as if it were UTC.
    pub fn wall(&self) -> i64 {
        match self {
            Stamp::Day(day) => day * DAY,
            Stamp::Utc(wall) | Stamp::Wall { wall, .. } => *wall,
        }
    }
}

impl Event {
    /// About how long it lasts, in seconds: a zone can move it by hours.
    pub fn span(&self) -> i64 {
        let end = self.end.as_ref().map(|end| end.wall() - self.start.wall());
        end.or(self.length).unwrap_or(0).max(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Feed {
    pub events: Vec<Event>,
    /// Events left out because their start could not be read.
    pub unread: usize,
}

/// One content line: `NAME;PARAM=value:value`.
struct Line<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

impl Line<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        let found = self.params.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// Joins folded lines: a line that starts with a space or a tab carries on
/// the line before it.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ if line.is_empty() => {}
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

/// Where each `mark` is in a line, outside double quotes.
fn outside_quotes(text: &str, mark: char) -> Vec<usize> {
    let mut quoted = false;
    let mut found = Vec::new();
    for (index, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == mark && !quoted {
            found.push(index);
        }
    }
    found
}

fn split(line: &str) -> Option<Line<'_>> {
    let colon = *outside_quotes(line, ':').first()?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut cuts = outside_quotes(head, ';');
    cuts.push(head.len());
    let name = head[..cuts[0]].trim().to_uppercase();
    let mut params = Vec::new();
    for pair in cuts.windows(2) {
        let (key, value) = head[pair[0] + 1..pair[1]].split_once('=')?;
        params.push((
            key.trim().to_uppercase(),
            value.trim_matches('"').to_string(),
        ));
    }
    Some(Line {
        name,
        params,
        value,
    })
}

/// Text with its escapes undone. A line break in a title becomes a space.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push(' '),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out.trim().to_string()
}

fn number(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `20260302` as a day count. A date that does not exist is refused.
fn day(text: &str) -> Option<i64> {
    if text.len() != 8 {
        return None;
    }
    // Anyone can write a feed: a letter of two bytes may be where a cut is.
    let (year, month, date) = (
        number(text.get(..4)?)?,
        number(text.get(4..6)?)?,
        number(text.get(6..)?)?,
    );
    let real = (1..=12).contains(&month) && (1..=31).contains(&date);
    let day = day_of(year, month as u32, date as u32);
    (real && crate::shell::spend::date(day) == (year, month as u32, date as u32)).then_some(day)
}

/// `20260302`, `20260302T093000Z` or `20260302T093000` with the line's
/// zone, if it names one.
pub fn stamp(text: &str, zone: Option<&str>) -> Option<Stamp> {
    let text = text.trim();
    let Some((date, time)) = text.split_once('T') else {
        return day(text).map(Stamp::Day);
    };
    let (time, utc) = match time.strip_suffix('Z') {
        Some(time) => (time, true),
        None => (time, false),
    };
    if time.len() != 6 {
        return None;
    }
    let (hour, minute, second) = (
        number(time.get(..2)?)?,
        number(time.get(2..4)?)?,
        number(time.get(4..)?)?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let wall = day(date)? * DAY + hour * 3600 + minute * 60 + second;
    Some(if utc {
        Stamp::Utc(wall)
    } else {
        Stamp::Wall {
            wall,
            zone: zone.map(str::to_string),
        }
    })
}

/// The longest DURATION that is read, in seconds: about 100 years.
const LONGEST: i64 = 36_525 * DAY;

/// A DURATION such as `PT1H30M` or `P1D`, in seconds.
fn length(text: &str) -> Option<i64> {
    let text = text.trim().to_uppercase();
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(&text)),
    };
    let mut seconds = 0_i64;
    let mut digits = String::new();
    let mut in_time = false;
    for c in text.strip_prefix('P')?.chars() {
        let unit = match (c, in_time) {
            ('T', false) if digits.is_empty() => {
                in_time = true;
                continue;
            }
            (c, _) if c.is_ascii_digit() => {
                digits.push(c);
                continue;
            }
            ('W', false) => 7 * DAY,
            ('D', false) => DAY,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => return None,
        };
        let part = number(&digits)?.checked_mul(unit)?;
        seconds = seconds.checked_add(part).filter(|all| *all <= LONGEST)?;
        digits.clear();
    }
    digits.is_empty().then_some(sign * seconds)
}

#[derive(Default)]
struct Draft {
    uid: String,
    title: String,
    start: Option<Stamp>,
    end: Option<Stamp>,
    length: Option<i64>,
    rule: Option<String>,
    excluded: Vec<Stamp>,
    extra_dates: bool,
    replaces: Option<Stamp>,
    cancelled: bool,
}

impl Draft {
    fn take(&mut self, line: &Line<'_>) {
        let zone = line.param("TZID");
        match line.name.as_str() {
            "UID" => self.uid = line.value.trim().to_string(),
            "SUMMARY" => self.title = unescape(line.value),
            "DTSTART" => self.start = stamp(line.value, zone),
            "DTEND" => self.end = stamp(line.value, zone),
            "DURATION" => self.length = length(line.value),
            "RRULE" => self.rule = Some(line.value.trim().to_string()),
            "RDATE" => self.extra_dates = true,
            "RECURRENCE-ID" => self.replaces = stamp(line.value, zone),
            "STATUS" => self.cancelled = line.value.trim().eq_ignore_ascii_case("CANCELLED"),
            "EXDATE" => {
                let stamps = line.value.split(',').filter_map(|one| stamp(one, zone));
                self.excluded.extend(stamps);
            }
            _ => {}
        }
    }

    fn finish(self) -> Option<Event> {
        Some(Event {
            uid: self.uid,
            title: self.title,
            start: self.start?,
            end: self.end,
            length: self.length,
            rule: self.rule,
            repeat: None,
            excluded: self.excluded,
            extra_dates: self.extra_dates,
            replaces: self.replaces,
            cancelled: self.cancelled,
        })
    }
}

/// How many repeating events of one feed are stepped through. Each is worked
/// out again for every day that is shown.
const MOST_REPEATS: usize = 5_000;

/// The longest event that may repeat, in seconds. A longer one would be on
/// many times over on any one day.
const LONGEST_REPEAT: i64 = 60 * DAY;

/// Reads the rules once, here, so a day needs only a few steps of each. A
/// repeating event past [`MOST_REPEATS`] keeps its first time only and is
/// counted with the rules that are not read.
fn read_rules(events: &mut [Event]) {
    // Extra dates are not read, so neither is the rule beside them.
    let repeating = events
        .iter_mut()
        .filter(|event| !event.cancelled && !event.extra_dates)
        .filter(|event| event.span() <= LONGEST_REPEAT);
    let read = repeating.filter_map(|event| {
        let rule = recur::rule(event.rule.as_deref()?)?;
        Some((event, rule))
    });
    for (event, rule) in read.take(MOST_REPEATS) {
        event.repeat = Some(rule.bounded(event.start.wall()));
    }
}

/// Every event in a feed. Text that is not a calendar gives no events.
pub fn read(text: &str) -> Feed {
    let mut feed = Feed::default();
    let mut draft: Option<Draft> = None;
    // How deep inside the event a line is: an alarm's lines are not the
    // event's own.
    let mut inner = 0;
    for line in unfold(text) {
        let Some(line) = split(&line) else {
            continue;
        };
        let part = line.value.trim().to_uppercase();
        match (line.name.as_str(), part.as_str(), draft.as_mut()) {
            ("BEGIN", "VEVENT", None) => {
                draft = Some(Draft::default());
                inner = 0;
            }
            ("BEGIN", _, Some(_)) => inner += 1,
            ("END", "VEVENT", Some(_)) if inner == 0 => {
                match draft.take().and_then(Draft::finish) {
                    Some(event) => feed.events.push(event),
                    None => feed.unread += 1,
                }
            }
            ("END", _, Some(_)) => inner -= 1,
            (_, _, Some(draft)) if inner == 0 => draft.take(&line),
            _ => {}
        }
    }
    read_rules(&mut feed.events);
    feed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i64, month: u32, date: u32, hour: i64, minute: i64) -> i64 {
        day_of(year, month, date) * DAY + hour * 3600 + minute * 60
    }

    const FEED: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
BEGIN:VEVENT\r\nUID:one@example.com\r\nSUMMARY:Stand-up\\, with the \r\n team\\; daily\r\n\
DTSTART:20260302T093000Z\r\nDTEND:20260302T094500Z\r\n\
BEGIN:VALARM\r\nSUMMARY:Reminder\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:two@example.com\r\nSUMMARY:Dentist\r\n\
DTSTART;TZID=Europe/Dublin:20260302T140000\r\nDURATION:PT1H30M\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:three@example.com\r\nSUMMARY:Bank holiday\r\n\
DTSTART;VALUE=DATE:20260317\r\nDTEND;VALUE=DATE:20260318\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:four@example.com\r\nSUMMARY:Lunch walk\r\nDTSTART:20260302T130000\r\n\
RRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20260303T130000,20260304T130000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:five@example.com\r\nSUMMARY:No start\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn events_are_read_with_folded_lines_escapes_and_each_kind_of_time() {
        let feed = read(FEED);
        assert_eq!(feed.unread, 1, "an event with no start is counted");
        let [standup, dentist, holiday, walk] = feed.events.as_slice() else {
            panic!("four events, not {}", feed.events.len());
        };
        // The fold is joined, the escapes undone, the alarm's title unused.
        assert_eq!(standup.title, "Stand-up, with the team; daily");
        assert_eq!(standup.start, Stamp::Utc(at(2026, 3, 2, 9, 30)));
        assert_eq!(standup.end, Some(Stamp::Utc(at(2026, 3, 2, 9, 45))));
        assert!(!standup.cancelled);

        let zone = Some(String::from("Europe/Dublin"));
        let wall = at(2026, 3, 2, 14, 0);
        assert_eq!(dentist.start, Stamp::Wall { wall, zone });
        assert_eq!((dentist.end.clone(), dentist.length), (None, Some(5400)));
        assert!(dentist.cancelled);

        assert_eq!(holiday.start, Stamp::Day(day_of(2026, 3, 17)));
        assert_eq!(holiday.end, Some(Stamp::Day(day_of(2026, 3, 18))));

        let floating = |date| Stamp::Wall {
            wall: at(2026, 3, date, 13, 0),
            zone: None,
        };
        assert_eq!(walk.start, floating(2));
        assert_eq!(walk.rule.as_deref(), Some("FREQ=DAILY;COUNT=3"));
        assert_eq!(walk.excluded, [floating(3), floating(4)]);
    }

    #[test]
    fn a_quoted_parameter_may_hold_a_colon_and_lf_endings_are_read() {
        let text = "BEGIN:VEVENT\nSUMMARY;LANGUAGE=en;X-NOTE=\"a:b;c\":Review: part 2\n\
dtstart;tzid=\"America/New_York\":20260302T090000\nRECURRENCE-ID:20260302T140000Z\n\
RDATE:20260305T090000Z\nEND:VEVENT\n";
        let feed = read(text);
        let event = &feed.events[0];
        assert_eq!(event.title, "Review: part 2");
        let zone = Some(String::from("America/New_York"));
        let wall = at(2026, 3, 2, 9, 0);
        assert_eq!(event.start, Stamp::Wall { wall, zone });
        assert_eq!(event.replaces, Some(Stamp::Utc(at(2026, 3, 2, 14, 0))));
        assert!(event.extra_dates);
    }

    #[test]
    fn times_and_lengths_that_are_not_real_are_refused() {
        for wrong in [
            "2026030",
            "20260230",
            "20261301T000000",
            "20260302T2500",
            "20260302T250000Z",
            "x",
            // Eight or six bytes long, with a cut inside a letter.
            "202\u{e9}0302",
            "20260302T1\u{20ac}00",
            "20260302T\u{20ac}\u{20ac}",
        ] {
            assert_eq!(stamp(wrong, None), None, "{wrong}");
        }
        assert_eq!(length("P1W"), Some(7 * DAY));
        assert_eq!(length("P1DT2H3M4S"), Some(DAY + 7384));
        assert_eq!(length("-PT15M"), Some(-900));
        for wrong in [
            "1H",
            "P1H",
            "PT1D",
            "PT1",
            "one",
            "P9223372036854775807W",
            "P99999999999D",
            "PT9223372036854775807S9S",
        ] {
            assert_eq!(length(wrong), None, "{wrong}");
        }
        assert_eq!(read("just some words\nand: more").events.len(), 0);
    }
}
