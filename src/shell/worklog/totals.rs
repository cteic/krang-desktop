//! Sums over the worklog, and the times a person types into it.
//!
//! Only entries count: a planned block counts for nothing until it is
//! marked done, and what the agents did is listed apart and never added.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use super::zone::{self, DAY, Zone};
use super::{Kind, Log, Record};
use crate::shell::ledger;
use crate::shell::projects::name_of;
use crate::shell::spend::project_folder;

/// The hours on one project, in seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectHours {
    /// The project's folder, or empty for no project.
    pub project: String,
    pub today: u64,
    pub week: u64,
}

/// The hours worked today and this week, in seconds. A week starts on
/// Monday. A running timer counts up to now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Totals {
    pub today: u64,
    pub week: u64,
    /// Each project with time this week, most first.
    pub projects: Vec<ProjectHours>,
}

/// The seconds of a record that fall in a stretch of time.
pub fn overlap(record: &Record, from: i64, to: i64, now: u64) -> u64 {
    let start = (record.start as i64).max(from);
    let end = (record.end.unwrap_or(now) as i64).min(to);
    let within = (end - start).max(0) as u64;
    let whole = record.end.unwrap_or(now).saturating_sub(record.start);
    if record.paused == 0 || whole == 0 {
        return within;
    }
    // The file does not say when an entry was paused, so the pause is
    // shared over the entry evenly. An entry inside the stretch loses all
    // of its pause, which is exact.
    within - (record.paused.min(whole) * within / whole)
}

pub fn totals(log: &Log, zone: &Zone, now: u64) -> Totals {
    let today = zone.day(now as i64);
    let monday = today - i64::from(zone::weekday(today));
    let day = (zone.day_start(today), zone.day_start(today + 1));
    let week = (zone.day_start(monday), zone.day_start(monday + 7));
    let mut totals = Totals::default();
    for record in log.entries() {
        let in_day = overlap(record, day.0, day.1, now);
        let in_week = overlap(record, week.0, week.1, now);
        if in_week == 0 && in_day == 0 {
            continue;
        }
        totals.today += in_day;
        totals.week += in_week;
        let mut known = totals.projects.iter_mut();
        match known.find(|hours| hours.project == record.project) {
            Some(hours) => {
                hours.today += in_day;
                hours.week += in_week;
            }
            None => totals.projects.push(ProjectHours {
                project: record.project.clone(),
                today: in_day,
                week: in_week,
            }),
        }
    }
    let by = |hours: &ProjectHours| (std::cmp::Reverse(hours.week), project_name(&hours.project));
    totals.projects.sort_by_key(by);
    totals
}

/// What the app calls a project: its folder's own name.
pub fn project_name(project: &str) -> String {
    if project.is_empty() {
        String::from("No project")
    } else {
        name_of(project)
    }
}

/// What to call each project's folder where several are shown together.
/// Folders with the same name get as many of the folders above them as
/// tell them apart: `demo-api/main` and `tide-times/main`.
#[derive(Debug, Clone, Default)]
pub struct Names(BTreeMap<String, String>);

impl Names {
    pub fn of<'a>(folders: impl IntoIterator<Item = &'a str>) -> Self {
        let mut alike: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for folder in folders {
            alike
                .entry(project_name(folder))
                .or_default()
                .insert(folder);
        }
        let end = |folder: &str, parts: usize| {
            let all = Path::new(folder)
                .components()
                .filter_map(|part| match part {
                    Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                    _ => None,
                });
            let all: Vec<String> = all.collect();
            (parts <= all.len()).then(|| all[all.len() - parts..].join("/"))
        };
        let mut names = BTreeMap::new();
        for folders in alike.values().filter(|folders| folders.len() > 1) {
            for folder in folders {
                let alone = |name: &String| {
                    let parts = name.split('/').count();
                    let same = |other: &&&str| end(other, parts).as_ref() == Some(name);
                    folders.iter().filter(same).count() == 1
                };
                let mut longer = (2..).map_while(|parts| end(folder, parts));
                let name = longer.find(alone).unwrap_or_else(|| folder.to_string());
                names.insert(folder.to_string(), name);
            }
        }
        Self(names)
    }

    /// The names of every project the worklog, the ledger and the rail
    /// know, so one project has one name wherever it is shown.
    pub fn all(log: &Log, turns: &[ledger::Entry], projects: &[String]) -> Self {
        let folders: BTreeSet<Option<&str>> =
            turns.iter().map(|turn| turn.directory.as_deref()).collect();
        let ran: Vec<String> = folders
            .into_iter()
            .map(|folder| project_folder(folder, projects))
            .collect();
        let logged = log.entries().chain(log.plans());
        let logged = logged.map(|record| record.project.as_str());
        let known = projects.iter().chain(&ran).map(String::as_str);
        Self::of(known.chain(logged))
    }

    pub fn name(&self, project: &str) -> String {
        let known = self.0.get(project).cloned();
        known.unwrap_or_else(|| project_name(project))
    }
}

/// A length of time in hours and whole minutes: `1 h 20 min`, `45 min`.
pub fn spell(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The records that touch a local day, earliest first.
pub fn on_day<'a>(log: &'a Log, kind: Kind, zone: &Zone, day: i64, now: u64) -> Vec<&'a Record> {
    let (from, to) = (zone.day_start(day), zone.day_start(day + 1));
    let records: Box<dyn Iterator<Item = &Record>> = match kind {
        Kind::Entry => Box::new(log.entries()),
        Kind::Plan => Box::new(log.plans()),
    };
    let mut records: Vec<&Record> = records
        .filter(|record| {
            let start = record.start as i64;
            (start >= from && start < to) || overlap(record, from, to, now) > 0
        })
        .collect();
    records.sort_by_key(|record| (record.start, record.id));
    records
}

/// What the agents did in one project on one day, as the token ledger
/// counted it. The ledger has when each turn ended and not how long it
/// ran, so this is a count of turns and never a length of time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentWork {
    pub project: String,
    pub turns: u64,
    /// When the first and the last turn of the day ended.
    pub first: u64,
    pub last: u64,
}

pub fn agent_work(
    turns: &[ledger::Entry],
    projects: &[String],
    names: &Names,
    zone: &Zone,
    day: i64,
) -> Vec<AgentWork> {
    let mut work: Vec<AgentWork> = Vec::new();
    for turn in turns.iter().filter(|turn| zone.day(turn.at as i64) == day) {
        let project = project_folder(turn.directory.as_deref(), projects);
        match work.iter_mut().find(|known| known.project == project) {
            Some(known) => {
                known.turns += 1;
                known.first = known.first.min(turn.at);
                known.last = known.last.max(turn.at);
            }
            None => work.push(AgentWork {
                project,
                turns: 1,
                first: turn.at,
                last: turn.at,
            }),
        }
    }
    work.iter_mut()
        .for_each(|known| known.project = names.name(&known.project));
    work.sort_by_key(|known| (std::cmp::Reverse(known.turns), known.project.clone()));
    work
}

/// A typed time of day in seconds from midnight: `9`, `9:30`, `17:05`.
pub fn clock_from(text: &str) -> Option<i64> {
    let text = text.trim();
    let (hour, minute) = text.split_once(':').unwrap_or((text, "0"));
    let plain = |part: &str| {
        !part.is_empty() && part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit())
    };
    if !plain(hour) || !plain(minute) {
        return None;
    }
    let (hour, minute) = (hour.parse::<i64>().ok()?, minute.parse::<i64>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 3600 + minute * 60)
}

/// A typed length in seconds: `90m`, `1h`, `1h30`, `1h 30m`, `1.5h`. A
/// length always has a unit, so `1:30` is never read as one.
pub fn length_from(text: &str) -> Option<u64> {
    let text: String = text.to_lowercase().split_whitespace().collect();
    let text = text.replace("min", "m");
    let (hours, minutes) = match text.split_once('h') {
        Some((hours, minutes)) => (hours, minutes.strip_suffix('m').unwrap_or(minutes)),
        None => ("0", text.strip_suffix('m')?),
    };
    let hours: f64 = hours.parse().ok().filter(|hours: &f64| hours.is_finite())?;
    let minutes: u64 = if minutes.is_empty() {
        0
    } else {
        minutes.parse().ok()?
    };
    if hours < 0.0 || (hours.fract() != 0.0 && minutes != 0) {
        return None;
    }
    let seconds = (hours * 3600.0).round() as u64 + minutes * 60;
    (seconds > 0 && seconds <= 24 * 3600).then_some(seconds - seconds % 60)
}

/// The start and end of an entry typed as a day, a start time and either
/// an end time or a length. An end at or before the start is refused: the
/// app does not guess that it meant the next day.
pub fn span(zone: &Zone, day: &str, start: &str, end: &str) -> Result<(u64, u64), String> {
    let day = zone::day_from(day).ok_or("The day is not a date such as 2026-03-02.")?;
    let from = clock_from(start).ok_or("The start is not a time such as 09:30.")?;
    let start = zone.moment(day * DAY + from);
    let end = match (length_from(end), clock_from(end)) {
        (Some(length), _) => start + length as i64,
        (None, Some(to)) if to > from => zone.moment(day * DAY + to),
        (None, Some(_)) => return Err(String::from("The end is not after the start.")),
        (None, None) => {
            return Err(String::from(
                "The end is not a time such as 17:00 or a length such as 1h30.",
            ));
        }
    };
    if start < 0 || end <= start {
        return Err(String::from("The end is not after the start."));
    }
    Ok((start as u64, end as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Agent;
    use crate::shell::spend::tests::turn;

    /// 09:00 UTC on Monday 2 March 2026.
    const MONDAY: u64 = 1_772_442_000;
    const HOUR: u64 = 3600;

    fn utc() -> Zone {
        Zone::fixed("UTC", 0)
    }

    fn log(entries: &[(Kind, &str, u64, Option<u64>)]) -> Log {
        let mut text = String::new();
        for (id, (kind, project, start, end)) in entries.iter().enumerate() {
            let record = Record {
                id: id as u64 + 1,
                kind: *kind,
                project: project.to_string(),
                start: *start,
                end: *end,
                ..Record::default()
            };
            text.push_str(&serde_json::to_string(&record).unwrap());
            text.push('\n');
        }
        Log::from_text(&text)
    }

    #[test]
    fn paused_time_is_left_out_and_shared_evenly_over_midnight() {
        // 22:00 on Monday to 02:00 on Tuesday, with an hour of pauses.
        let late = Record {
            id: 1,
            start: MONDAY + 13 * HOUR,
            end: Some(MONDAY + 17 * HOUR),
            paused: HOUR,
            ..Record::default()
        };
        let midnight = (MONDAY + 15 * HOUR) as i64;
        let (from, to) = (midnight - 86_400, midnight + 86_400);
        assert_eq!(overlap(&late, from, to, 0), 3 * HOUR, "all of it");
        assert_eq!(overlap(&late, from, midnight, 0), 3 * HOUR / 2);
        assert_eq!(overlap(&late, midnight, to, 0), 3 * HOUR / 2);
        let text = serde_json::to_string(&late).unwrap();
        let totals = totals(&Log::from_text(&text), &utc(), MONDAY + 14 * HOUR);
        assert_eq!((totals.today, totals.week), (3 * HOUR / 2, 3 * HOUR));
    }

    #[test]
    fn hours_are_summed_for_today_the_week_and_each_project() {
        let api = "/Users/demo/src/demo-api";
        let tide = "/Users/demo/src/tide-times";
        let log = log(&[
            // Today: 1 h 30 min on demo-api, and a timer 20 minutes old.
            (Kind::Entry, api, MONDAY - 2 * HOUR, Some(MONDAY - HOUR / 2)),
            (Kind::Entry, tide, MONDAY - 1200, None),
            // Sunday belongs to last week.
            (
                Kind::Entry,
                api,
                MONDAY - 20 * HOUR,
                Some(MONDAY - 19 * HOUR),
            ),
            // A plan counts for nothing.
            (Kind::Plan, api, MONDAY + HOUR, Some(MONDAY + 2 * HOUR)),
        ]);
        let totals = totals(&log, &utc(), MONDAY);
        assert_eq!(spell(totals.today), "1 h 50 min");
        assert_eq!(totals.week, totals.today);
        let names: Vec<(String, u64)> = totals
            .projects
            .iter()
            .map(|hours| (project_name(&hours.project), hours.week))
            .collect();
        assert_eq!(
            names,
            [
                (String::from("demo-api"), 5400),
                (String::from("tide-times"), 1200)
            ]
        );
        // On Wednesday Monday's hours are in the week and not in today.
        let wednesday = totals_at(&log, MONDAY + 48 * HOUR);
        assert_eq!(wednesday, (9 * HOUR, 5400 + 1200 + 48 * HOUR));
    }

    fn totals_at(log: &Log, now: u64) -> (u64, u64) {
        let totals = totals(log, &utc(), now);
        (totals.today, totals.week)
    }

    #[test]
    fn an_entry_over_midnight_is_split_between_the_days() {
        // 23:00 Monday to 01:30 Tuesday.
        let start = MONDAY + 14 * HOUR;
        let log = log(&[(Kind::Entry, "a", start, Some(start + 9000))]);
        assert_eq!(totals_at(&log, MONDAY + 15 * HOUR - 1), (3600, 9000));
        assert_eq!(totals_at(&log, MONDAY + 24 * HOUR), (5400, 9000));
        let zone = utc();
        let monday = zone.day(MONDAY as i64);
        for day in [monday, monday + 1] {
            assert_eq!(on_day(&log, Kind::Entry, &zone, day, 0).len(), 1);
        }
        assert!(on_day(&log, Kind::Entry, &zone, monday + 2, 0).is_empty());
        assert!(on_day(&log, Kind::Plan, &zone, monday, 0).is_empty());
    }

    #[test]
    fn lengths_read_as_hours_and_minutes() {
        assert_eq!(spell(0), "0 min");
        assert_eq!(spell(59), "0 min");
        assert_eq!(spell(45 * 60), "45 min");
        assert_eq!(spell(2 * 3600), "2 h");
        assert_eq!(spell(4800), "1 h 20 min");
        assert_eq!(project_name(""), "No project");
    }

    #[test]
    fn typed_times_and_lengths_are_read_strictly() {
        assert_eq!(clock_from("9"), Some(9 * 3600));
        assert_eq!(clock_from(" 09:30 "), Some(9 * 3600 + 1800));
        assert_eq!(clock_from("23:59"), Some(86_340));
        for wrong in ["24:00", "9:60", "", "9:3:0", "nine", "-1", "1h"] {
            assert_eq!(clock_from(wrong), None, "{wrong}");
        }
        assert_eq!(length_from("90m"), Some(5400));
        assert_eq!(length_from("45 min"), Some(2700));
        assert_eq!(length_from("1h"), Some(3600));
        assert_eq!(length_from("1h30"), Some(5400));
        assert_eq!(length_from("1H 30m"), Some(5400));
        assert_eq!(length_from("1.5h"), Some(5400));
        for wrong in ["1:30", "90", "", "h", "0m", "1.5h30", "25h", "-1h", "xh"] {
            assert_eq!(length_from(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_typed_entry_becomes_a_start_and_an_end() {
        let zone = Zone::fixed("Europe/Paris", 3600);
        // 09:30 in Paris is 08:30 UTC.
        let start = MONDAY - 1800;
        assert_eq!(
            span(&zone, "2026-03-02", "9:30", "11:00"),
            Ok((start, start + 5400))
        );
        assert_eq!(
            span(&zone, "2026-03-02", "9:30", "1h30"),
            Ok((start, start + 5400))
        );
        assert!(span(&zone, "2026-03-02", "9:30", "9:30").is_err());
        assert!(span(&zone, "2026-03-02", "9:30", "8:00").is_err());
        assert!(span(&zone, "2 March", "9:30", "10:00").is_err());
        assert!(span(&zone, "2026-03-02", "", "10:00").is_err());
        assert!(span(&zone, "2026-03-02", "9:30", "later").is_err());
    }

    #[test]
    fn folders_with_one_name_are_told_apart_by_the_folders_above_them() {
        let names = Names::of([
            "/Users/demo/src/demo-api/main",
            "/Users/demo/src/tide-times/main",
            "/Users/demo/old/tide-times/main",
            "/Users/demo/src/notes",
            "",
        ]);
        assert_eq!(names.name("/Users/demo/src/demo-api/main"), "demo-api/main");
        assert_eq!(
            names.name("/Users/demo/src/tide-times/main"),
            "src/tide-times/main"
        );
        assert_eq!(
            names.name("/Users/demo/old/tide-times/main"),
            "old/tide-times/main"
        );
        assert_eq!(names.name("/Users/demo/src/notes"), "notes");
        assert_eq!(names.name(""), "No project");
        // One folder is the end of the other.
        let names = Names::of(["/a/main", "/b/a/main"]);
        assert_eq!(names.name("/a/main"), "/a/main");
        assert_eq!(names.name("/b/a/main"), "b/a/main");
    }

    #[test]
    fn agent_turns_are_counted_by_project_and_never_as_hours() {
        let projects = [String::from("/Users/demo/src/demo-api")];
        let at = |at: u64, folder: &str| ledger::Entry {
            directory: Some(folder.to_string()),
            ..turn(at, Agent::Claude, 10, 10, None)
        };
        let turns = [
            at(MONDAY, "/Users/demo/src/demo-api"),
            at(MONDAY + 4800, "/Users/demo/src/demo-api/src"),
            at(MONDAY + 60, "/Users/demo/src/tide-times"),
            at(MONDAY - 12 * HOUR, "/Users/demo/src/demo-api"),
        ];
        let zone = utc();
        let work = agent_work(
            &turns,
            &projects,
            &Names::default(),
            &zone,
            zone.day(MONDAY as i64),
        );
        assert_eq!(work.len(), 2);
        assert_eq!(work[0].project, "demo-api");
        assert_eq!(
            (work[0].turns, work[0].first, work[0].last),
            (2, MONDAY, MONDAY + 4800)
        );
        assert_eq!((work[1].project.as_str(), work[1].turns), ("tide-times", 1));
    }
}
