//! Runs the timer on the state folder: it keeps the timer's state between
//! runs of the app, turns what the timer decides into lines of the worklog,
//! and keeps a line for every break.
//!
//! | File | What it holds |
//! | --- | --- |
//! | `timer.json` | The open block or break, and the skips used today. Replaced whole. |
//! | `breaks.jsonl` | One line per break that ended and per eye prompt. Only added to. |
//!
//! The worklog is written first and `timer.json` last. If the app dies in
//! between, [`settled`] makes the timer agree with the worklog again.
//!
//! A break can always be left, also when no file can be written. This run
//! of the app then remembers that it was left, and tries the files again
//! with every later request.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::timer::{self, Block, Effect, Event, Gap, Mode, Notice, Outcome, Phase, Running, State};
use super::{Kind, Log, REFUSED, Record};
use crate::chat::harness::SETTINGS_FILE;
use crate::shell::jsonl;

pub fn timer_file(dir: &Path) -> PathBuf {
    dir.join("timer.json")
}

pub fn breaks_file(dir: &Path) -> PathBuf {
    dir.join("breaks.jsonl")
}

/// What `timer.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stored {
    #[serde(default)]
    pub timer: State,
    /// The mode the next block starts in.
    #[serde(default)]
    pub mode: Mode,
    /// The local day the day plan's stop time was last announced on.
    #[serde(default)]
    pub nudged_day: i64,
}

/// What ended, as `breaks.jsonl` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Taken,
    Skipped,
    Postponed,
    Aborted,
    /// An eye prompt was shown. It is not a break and uses no skip.
    Eye,
}

impl From<Outcome> for What {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Taken => What::Taken,
            Outcome::Skipped => What::Skipped,
            Outcome::Postponed => What::Postponed,
            Outcome::Aborted => What::Aborted,
        }
    }
}

/// One line of `breaks.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rest {
    pub what: What,
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// When the break began, or when the eye prompt was shown.
    pub start: u64,
    /// When it ended. A skipped break ends when it was skipped.
    pub end: u64,
}

/// Every line of `breaks.jsonl`, oldest first, and how many did not read.
pub fn rests(dir: &Path) -> (Vec<Rest>, usize) {
    jsonl::read(&breaks_file(dir))
}

/// The `[breaks]` table of `settings.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Cover the window for the length of a break.
    pub overlay: bool,
    pub eye_breaks: bool,
    pub skips_a_day: u32,
    pub postpone_minutes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        let timer = timer::Settings::default();
        Self {
            overlay: true,
            eye_breaks: timer.eye_breaks,
            skips_a_day: timer.skips_a_day,
            postpone_minutes: timer.postpone / 60,
        }
    }
}

impl Settings {
    pub fn timer(&self) -> timer::Settings {
        timer::Settings {
            eye_breaks: self.eye_breaks,
            skips_a_day: self.skips_a_day,
            postpone: self.postpone_minutes * 60,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    breaks: Settings,
}

/// The settings `settings.toml` gives, such as `skips_a_day = 2` under
/// `[breaks]`. A key that is not known is an error, so a typo is not
/// silently ignored.
pub fn configured(text: &str) -> Result<Settings, String> {
    let file: SettingsFile =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    Ok(file.breaks)
}

/// The settings in a state folder. A file that is missing or wrong leaves
/// the defaults, and the reason is given.
pub fn settings(dir: &Path) -> (Settings, Option<String>) {
    match std::fs::read_to_string(dir.join(SETTINGS_FILE)) {
        Ok(text) => match configured(&text) {
            Ok(settings) => (settings, None),
            Err(refused) => {
                // Where it went wrong and what was wrong, on one line.
                let mut lines = refused.lines().filter(|line| !line.trim().is_empty());
                let (first, last) = (lines.next().unwrap_or_default(), lines.next_back());
                let refused = match last {
                    Some(last) => format!("{first}: {}", last.trim()),
                    None => first.to_string(),
                };
                (Settings::default(), Some(refused))
            }
        },
        Err(_) => (Settings::default(), None),
    }
}

/// What this run of the app knows of a state folder and its files do not.
#[derive(Debug, Clone, Default)]
struct Unwritten {
    /// Why the last request was not written in full.
    problem: Option<String>,
    /// The break that was left: when it began, and the request that left
    /// it with its time and local day.
    left: Option<(u64, Request, u64, i64)>,
}

static UNWRITTEN: Mutex<BTreeMap<PathBuf, Unwritten>> = Mutex::new(BTreeMap::new());

fn unwritten() -> MutexGuard<'static, BTreeMap<PathBuf, Unwritten>> {
    UNWRITTEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why the last request of the clock or the cover was not written in full.
pub fn problem(dir: &Path) -> Option<String> {
    unwritten().get(dir)?.problem.clone()
}

/// Whether a break was left and the files do not say so yet.
pub fn owes_a_write(dir: &Path) -> bool {
    unwritten()
        .get(dir)
        .is_some_and(|known| known.left.is_some())
}

/// The timer as it stands: the file, less a break that was left while the
/// file could not be written.
pub fn load(dir: &Path) -> Stored {
    let mut stored = read(dir);
    let left = unwritten().get(dir).and_then(|known| known.left.clone());
    if let (Phase::Break(rest), Some((began, ..))) = (&stored.timer.phase, left)
        && rest.started == began
    {
        stored.timer.phase = Phase::Idle;
    }
    stored
}

fn read(dir: &Path) -> Stored {
    let text = std::fs::read_to_string(timer_file(dir)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Writes `timer.json` beside itself and renames it into place, so a
/// reader sees the old file or the new one and never half of either.
pub fn save(dir: &Path, stored: &Stored) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let text = serde_json::to_vec(stored).map_err(std::io::Error::other)?;
    let beside = dir.join("timer.json.new");
    std::fs::write(&beside, text)?;
    std::fs::rename(beside, timer_file(dir))
}

/// The timer made to agree with the worklog. The worklog wins: it is the
/// record of hours, and an older build of the app writes only to it.
pub fn settled(mut stored: Stored, log: &Log) -> Stored {
    let open = log.running();
    let agrees = match (&stored.timer.phase, open) {
        (Phase::Running(running), Some(record)) => running.id == record.id,
        (Phase::Running(_), None) => false,
        (_, open) => open.is_none(),
    };
    // A worklog that could not be read says nothing of the timer.
    if agrees || log.refused {
        return stored;
    }
    stored.timer.phase = match open {
        // A timer the worklog shows as running, started some other way.
        Some(record) => Phase::Running(Running {
            id: record.id,
            mode: record.mode.unwrap_or_default(),
            project: record.project.clone(),
            started: record.start,
            paused_at: None,
            paused: 0,
            eye_marks: 0,
            eye_rest_until: None,
            owed: None,
            seen: None,
        }),
        None => Phase::Idle,
    };
    stored
}

/// Adds one line to `breaks.jsonl`.
pub fn keep_rest(dir: &Path, rest: &Rest) -> std::io::Result<()> {
    jsonl::append(&breaks_file(dir), rest)
}

fn written<T>(result: std::io::Result<T>, file: &str) -> Result<T, String> {
    result.map_err(|error| format!("{file} could not be written: {}.", error.kind()))
}

/// What the person or the clock asks of the timer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Start {
        project: String,
    },
    Pause,
    Resume,
    Stop,
    Tick,
    Skip,
    Postpone,
    Exit,
    /// Count the gap that began at this time after all.
    Count {
        from: u64,
    },
}

/// A closed block's entry with a gap counted in it after all.
fn counted(log: &Log, gap: &Gap, now: u64) -> Result<Record, String> {
    let entry = log.any(gap.id).ok_or("That entry is no longer there.")?;
    let mut entry = entry.clone();
    let length = gap.to - gap.from;
    match entry.end {
        // The block held nothing but the gap, so it was dropped.
        None if entry.deleted => (entry.end, entry.deleted) = (Some(gap.to), false),
        Some(end) if end == gap.from && !entry.deleted => entry.end = Some(gap.to),
        Some(_) if entry.paused >= length && !entry.deleted => entry.paused -= length,
        _ => {
            return Err(String::from(
                "That entry was changed since. Edit it to count the time.",
            ));
        }
    }
    entry.written = now;
    Ok(entry)
}

fn record(block: &Block, end: Option<u64>, now: u64) -> Record {
    Record {
        id: block.id,
        kind: Kind::Entry,
        project: block.project.clone(),
        start: block.start,
        end,
        mode: Some(block.mode),
        paused: block.paused,
        written: now,
        ..Record::default()
    }
}

/// Sends one request to the timer in a state folder, after any break that
/// was left and is not written yet. Gives the notices to show.
pub fn send(
    dir: &Path,
    request: Request,
    now: u64,
    day: i64,
    settings: &Settings,
) -> Result<Vec<(Notice, Mode)>, String> {
    let mut known = unwritten().remove(dir).unwrap_or_default();
    let mut sent = Ok(Vec::new());
    if let Some((_, request, at, day)) = known.left.clone() {
        sent = run(dir, request, at, day, settings);
    }
    if sent.is_ok() {
        known.left = None;
        let before = read(dir);
        sent = run(dir, request.clone(), now, day, settings);
        if sent.is_err()
            && let Phase::Break(rest) = before.timer.phase
            && read(dir).timer.phase == Phase::Break(rest.clone())
        {
            // No block was opened, so a skip that failed is an exit.
            let way_out = match request {
                Request::Skip | Request::Postpone | Request::Exit => Some(Request::Exit),
                Request::Tick if now >= rest.ends => Some(Request::Tick),
                _ => None,
            };
            known.left = way_out.map(|request| (rest.started, request, now, day));
        }
    }
    // What the person pressed in the pane is answered there. This keeps
    // what the clock and the cover could not write.
    let unseen = matches!(
        request,
        Request::Tick | Request::Skip | Request::Postpone | Request::Exit
    );
    let problem = sent.as_ref().err().cloned();
    known.problem = problem.filter(|_| unseen || known.left.is_some());
    if known.problem.is_some() {
        unwritten().insert(dir.to_path_buf(), known);
    }
    sent
}

/// Does one request and what the timer decides: worklog lines, break lines, then the timer's own file. `day`
/// is the local day of `now`, which the skips are counted on. Gives the
/// notices to show.
fn run(
    dir: &Path,
    request: Request,
    now: u64,
    day: i64,
    settings: &Settings,
) -> Result<Vec<(Notice, Mode)>, String> {
    let mut log = Log::read(dir);
    if log.refused {
        return Err(String::from(REFUSED));
    }
    let found = read(dir);
    let mut stored = settled(found.clone(), &log);
    let id = log.next_id();
    let event = match request {
        Request::Start { project } => Event::Start {
            at: now,
            mode: stored.mode,
            id,
            project,
        },
        Request::Pause => Event::Pause { at: now },
        Request::Resume => Event::Resume { at: now },
        Request::Stop => Event::Stop { at: now },
        Request::Tick => Event::Tick { at: now },
        Request::Skip => Event::Skip { at: now, day, id },
        Request::Postpone => Event::Postpone { at: now, id },
        Request::Exit => Event::Exit { at: now },
        Request::Count { from } => Event::Count { from },
    };
    let step = timer::transition(&stored.timer, &event, &settings.timer());
    if step.effects.is_empty() && step.state == stored.timer {
        if stored != found {
            written(save(dir, &stored), "The timer")?;
        }
        return Ok(Vec::new());
    }
    let mut notices = Vec::new();
    // A line of breaks that is not written holds nothing else back. It is
    // only added when `timer.json` can be written: if the timer cannot move
    // on, the same line would be added again at every tick.
    let mut unkept = None;
    let mut keep_line = |rest: Rest| {
        let kept = written(save(dir, &found), "The timer")
            .and_then(|()| written(keep_rest(dir, &rest), "The list of breaks"));
        unkept = unkept.take().or(kept.err());
    };
    for effect in step.effects {
        match effect {
            Effect::Opened(block) => {
                written(log.keep(dir, record(&block, None, now)), "The worklog")?;
            }
            Effect::Saved(block) => {
                let saved = record(&block, Some(block.end), now);
                written(log.keep(dir, saved), "The worklog")?;
            }
            Effect::Dropped(id) => {
                if let Ok(gone) = log.delete(id, now) {
                    written(log.keep(dir, gone), "The worklog")?;
                }
            }
            Effect::Counted(gap) => {
                let entry = counted(&log, &gap, now)?;
                written(log.keep(dir, entry), "The worklog")?;
            }
            Effect::Rest {
                outcome,
                mode,
                project,
                start,
                end,
            } => {
                let rest = Rest {
                    what: outcome.into(),
                    mode,
                    project,
                    start,
                    end,
                };
                keep_line(rest);
            }
            Effect::Notify(notice, mode) => {
                if notice == Notice::EyeRest {
                    let rest = Rest {
                        what: What::Eye,
                        mode,
                        project: String::new(),
                        start: now,
                        end: now + timer::eye::REST,
                    };
                    keep_line(rest);
                }
                notices.push((notice, mode));
            }
        }
    }
    stored.timer = step.state;
    written(save(dir, &stored), "The timer")?;
    unkept.map_or(Ok(notices), Err)
}

/// Keeps that the day plan's stop time was announced on a day.
pub fn nudged(dir: &Path, day: i64) -> Result<(), String> {
    let mut stored = read(dir);
    stored.nudged_day = day;
    written(save(dir, &stored), "The timer")
}

/// Chooses the mode the next block starts in.
pub fn choose(dir: &Path, mode: Mode) -> Result<(), String> {
    let mut stored = read(dir);
    stored.mode = mode;
    written(save(dir, &stored), "The timer")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_settings_have_defaults_and_refuse_a_key_they_do_not_know() {
        let settings = configured("").unwrap();
        assert!(settings.overlay && !settings.eye_breaks);
        assert_eq!((settings.skips_a_day, settings.timer().postpone), (3, 300));
        let text = "[breaks]\noverlay = false\neye_breaks = true\nskips_a_day = 1\npostpone_minutes = 10\n";
        let settings = configured(text).unwrap();
        assert!(!settings.overlay && settings.timer().eye_breaks);
        assert_eq!((settings.skips_a_day, settings.timer().postpone), (1, 600));
        // Other tables are someone else's, and a typo here is an error.
        assert!(configured("[notifications]\nenabled = false\n").is_ok());
        assert!(configured("[breaks]\nskip = 2\n").is_err());

        let dir = scratch("settings");
        assert_eq!(super::settings(&dir), (Settings::default(), None));
        std::fs::write(dir.join(SETTINGS_FILE), "[breaks]\nskip = 2\n").unwrap();
        let (settings, refused) = super::settings(&dir);
        assert_eq!(settings, Settings::default());
        assert!(refused.is_some_and(|refused| refused.contains("line 2")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_timer_file_reads_back_and_a_broken_one_is_an_idle_timer() {
        let dir = scratch("file");
        assert_eq!(load(&dir), Stored::default());
        let mut stored = Stored {
            mode: Mode::Deep,
            ..Stored::default()
        };
        stored.timer.skips = 2;
        save(&dir, &stored).unwrap();
        assert_eq!(load(&dir), stored);
        assert!(!dir.join("timer.json.new").exists());
        std::fs::write(timer_file(&dir), "{\"timer\":").unwrap();
        assert_eq!(load(&dir), Stored::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_timer_is_made_to_agree_with_the_worklog() {
        let running = |id| Record {
            id,
            project: String::from("/Users/demo/src/demo-api"),
            start: 1000,
            ..Record::default()
        };
        let text = serde_json::to_string(&running(4)).unwrap();
        let log = Log::from_text(&text);
        // A timer the worklog shows, which the timer file knows nothing
        // of: it is taken up as a stopwatch from its own start.
        let settled_on = settled(Stored::default(), &log);
        let Phase::Running(taken) = &settled_on.timer.phase else {
            panic!("the worklog's timer was not taken up");
        };
        assert_eq!(
            (taken.id, taken.started, taken.mode),
            (4, 1000, Mode::Stopwatch)
        );
        assert_eq!(settled(settled_on.clone(), &log), settled_on, "they agree");
        // The worklog shows no timer: an open block in the file is gone.
        assert_eq!(
            settled(settled_on, &Log::default()).timer.phase,
            Phase::Idle
        );
    }

    #[test]
    fn a_line_of_breaks_reads_back_and_a_broken_one_is_counted() {
        let dir = scratch("rests");
        let rest = Rest {
            what: What::Skipped,
            mode: Mode::Pomodoro,
            project: String::new(),
            start: 100,
            end: 160,
        };
        keep_rest(&dir, &rest).unwrap();
        let text = std::fs::read_to_string(breaks_file(&dir)).unwrap();
        assert_eq!(
            text,
            "{\"what\":\"skipped\",\"mode\":\"pomodoro\",\"start\":100,\"end\":160}\n"
        );
        std::fs::write(breaks_file(&dir), format!("{text}half a li")).unwrap();
        assert_eq!(rests(&dir), (vec![rest], 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 09:00 UTC on Monday 2 March 2026, and the day it is in.
    const NINE: u64 = 1_772_442_000;
    const DAY: i64 = 20_514;
    const API: &str = "/Users/demo/src/demo-api";

    /// Sends a request after the ticks an open app gives before it.
    fn ask(dir: &Path, request: Request, at: u64) -> Vec<(Notice, Mode)> {
        let mut notices = pass(dir, at, &Settings::default());
        notices.extend(send(dir, request, at, DAY, &Settings::default()).unwrap());
        notices
    }

    /// An open block gets a tick a minute until just before a time.
    pub fn pass(dir: &Path, until: u64, settings: &Settings) -> Vec<(Notice, Mode)> {
        let mut notices = Vec::new();
        while let Phase::Running(running) = load(dir).timer.phase {
            let next = running.seen.unwrap_or(until) + timer::BEAT;
            if next >= until || running.paused_at.is_some() {
                break;
            }
            notices.extend(send(dir, Request::Tick, next, DAY, settings).unwrap());
        }
        notices
    }

    fn start() -> Request {
        Request::Start {
            project: API.to_string(),
        }
    }

    fn on_break(dir: &Path) -> bool {
        matches!(load(dir).timer.phase, Phase::Break(_))
    }

    #[test]
    fn a_pomodoro_becomes_one_entry_and_its_break_one_line() {
        let dir = scratch("flow");
        choose(&dir, Mode::Pomodoro).unwrap();
        assert!(ask(&dir, start(), NINE).is_empty());
        let open = Log::read(&dir).running().cloned().unwrap();
        assert_eq!((open.start, open.mode), (NINE, Some(Mode::Pomodoro)));

        // Nothing is held in memory between two requests, so each one is
        // a restart. The first tick comes ten seconds late.
        let notices = ask(&dir, Request::Tick, NINE + 1510);
        assert_eq!(notices, [(Notice::WorkDone, Mode::Pomodoro)]);
        let log = Log::read(&dir);
        let entries: Vec<&Record> = log.entries().collect();
        assert_eq!((entries.len(), log.running()), (1, None));
        assert_eq!(
            (entries[0].id, entries[0].end),
            (open.id, Some(NINE + 1500))
        );
        assert!(on_break(&dir) && rests(&dir).0.is_empty());

        // A tick that changes nothing writes nothing.
        let before = std::fs::read(super::super::file(&dir)).unwrap();
        assert!(ask(&dir, Request::Tick, NINE + 1600).is_empty());
        assert_eq!(std::fs::read(super::super::file(&dir)).unwrap(), before);

        let notices = ask(&dir, Request::Tick, NINE + 1800);
        assert_eq!(notices, [(Notice::BreakDone, Mode::Pomodoro)]);
        let taken = Rest {
            what: What::Taken,
            mode: Mode::Pomodoro,
            project: API.to_string(),
            start: NINE + 1500,
            end: NINE + 1800,
        };
        assert_eq!(rests(&dir), (vec![taken], 0));
        assert_eq!(load(&dir).timer.phase, Phase::Idle);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_way_out_of_a_break_is_kept_and_a_skip_opens_the_next_entry() {
        let dir = scratch("ways-out");
        choose(&dir, Mode::Pomodoro).unwrap();
        ask(&dir, start(), NINE);
        ask(&dir, Request::Tick, NINE + 1500);
        ask(&dir, Request::Skip, NINE + 1560);
        let next = Log::read(&dir).running().cloned().unwrap();
        assert_eq!((next.id, next.start), (2, NINE + 1560));
        assert_eq!(next.project, API);
        assert_eq!(load(&dir).timer.skips, 1);

        ask(&dir, Request::Tick, NINE + 3060);
        assert!(on_break(&dir));
        ask(&dir, Request::Postpone, NINE + 3120);
        // Stopping while the break is owed brings the break back.
        ask(&dir, Request::Stop, NINE + 3180);
        assert!(on_break(&dir));
        ask(&dir, Request::Exit, NINE + 3200);
        assert_eq!(load(&dir).timer.phase, Phase::Idle);

        let kept: Vec<What> = rests(&dir).0.iter().map(|rest| rest.what).collect();
        assert_eq!(kept, [What::Skipped, What::Postponed, What::Aborted]);
        let log = Log::read(&dir);
        let lengths: Vec<u64> = log.entries().map(|entry| entry.seconds(0)).collect();
        assert_eq!(lengths, [1500, 1500, 60]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_stray_press_leaves_no_entry_and_a_pause_is_left_out_of_one() {
        let dir = scratch("pause");
        ask(&dir, start(), NINE);
        ask(&dir, Request::Stop, NINE);
        assert_eq!(Log::read(&dir).entries().count(), 0);

        ask(&dir, start(), NINE + 10);
        ask(&dir, Request::Pause, NINE + 610);
        ask(&dir, Request::Resume, NINE + 910);
        ask(&dir, Request::Stop, NINE + 1210);
        let log = Log::read(&dir);
        let entry = log.entries().next().unwrap();
        assert_eq!((entry.paused, entry.seconds(0)), (300, 900));
        assert_eq!((entry.start, entry.end), (NINE + 10, Some(NINE + 1210)));
        assert_eq!(entry.mode, Some(Mode::Stopwatch));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_eye_prompt_is_kept_as_its_own_line_and_is_not_a_break() {
        let dir = scratch("eye");
        let settings = Settings {
            eye_breaks: true,
            ..Settings::default()
        };
        send(&dir, start(), NINE, DAY, &settings).unwrap();
        pass(&dir, NINE + 1200, &settings);
        let notices = send(&dir, Request::Tick, NINE + 1200, DAY, &settings).unwrap();
        assert_eq!(notices, [(Notice::EyeRest, Mode::Stopwatch)]);
        let (kept, _) = rests(&dir);
        assert_eq!((kept.len(), kept[0].what), (1, What::Eye));
        assert_eq!((kept[0].start, kept[0].end), (NINE + 1200, NINE + 1220));
        assert!(Log::read(&dir).running().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_gap_is_counted_in_a_closed_entry_whatever_was_kept_of_it() {
        let hours = |dir: &Path| {
            let log = Log::read(dir);
            let entry = log.entries().next().map(|entry| entry.seconds(0));
            entry.unwrap_or(0)
        };
        let raw = |dir: &Path, request, at| {
            send(dir, request, at, DAY, &Settings::default()).map(|notices| notices.len())
        };
        for (worked, before, after) in [(600, 600, 7200), (0, 0, 7200)] {
            let dir = scratch(&format!("gap-{worked}"));
            ask(&dir, start(), NINE);
            ask(&dir, Request::Tick, NINE + worked);
            raw(&dir, Request::Stop, NINE + 7200).unwrap();
            assert_eq!(hours(&dir), before);
            let from = load(&dir).timer.left[0].from;
            raw(&dir, Request::Count { from }, NINE + 7300).unwrap();
            assert_eq!(hours(&dir), after);
            assert!(load(&dir).timer.left.is_empty());
            let _ = std::fs::remove_dir_all(dir);
        }
        // Work on both sides of the gap: the gap comes off the pause.
        let dir = scratch("gap-both");
        ask(&dir, start(), NINE);
        raw(&dir, Request::Tick, NINE + 3600).unwrap();
        ask(&dir, Request::Stop, NINE + 4200);
        assert_eq!(hours(&dir), 600);
        raw(&dir, Request::Count { from: NINE }, NINE + 4300).unwrap();
        assert_eq!(hours(&dir), 4200);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Puts a folder where a file has to go, so it cannot be written.
    pub fn block(file: &Path) {
        let _ = std::fs::remove_file(file);
        std::fs::create_dir_all(file.join("in-the-way")).unwrap();
    }

    #[test]
    fn a_break_can_be_left_when_no_file_can_be_written() {
        let dir = scratch("stuck");
        let beside = dir.join("timer.json.new");
        ask(
            &dir,
            Request::Start {
                project: String::new(),
            },
            NINE,
        );
        choose(&dir, Mode::Pomodoro).unwrap();
        ask(&dir, Request::Stop, NINE + 60);
        ask(&dir, start(), NINE + 100);
        ask(&dir, Request::Tick, NINE + 1600);
        assert!(matches!(load(&dir).timer.phase, Phase::Break(_)));

        let try_it = |request, at| send(&dir, request, at, DAY, &Settings::default());
        block(&beside);
        let refused = try_it(Request::Exit, NINE + 1630).unwrap_err();
        assert!(refused.starts_with("The timer could not be written"));
        assert_eq!(problem(&dir), Some(refused));
        assert_eq!(load(&dir).timer.phase, Phase::Idle);
        // However often it is tried, no line is added until it can move on.
        for at in 0..5 {
            assert!(try_it(Request::Tick, NINE + 1640 + at).is_err());
        }
        assert!(rests(&dir).0.is_empty() && owes_a_write(&dir));
        assert_eq!(load(&dir).timer.phase, Phase::Idle);

        // The file can be written again: the exit is kept, at its own time.
        std::fs::remove_dir_all(&beside).unwrap();
        try_it(start(), NINE + 1700).unwrap();
        let kept: Vec<_> = rests(&dir)
            .0
            .iter()
            .map(|rest| (rest.what, rest.end))
            .collect();
        assert_eq!(kept, [(What::Aborted, NINE + 1630)]);
        assert!(problem(&dir).is_none() && !owes_a_write(&dir));
        assert!(matches!(load(&dir).timer.phase, Phase::Running(_)));

        // Only the list of breaks cannot be written: the break still ends.
        ask(&dir, Request::Tick, NINE + 3200);
        let _ = std::fs::remove_file(breaks_file(&dir));
        block(&breaks_file(&dir));
        assert!(try_it(Request::Skip, NINE + 3210).is_err());
        assert!(matches!(read(&dir).timer.phase, Phase::Running(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_timer_with_only_a_worklog_line_is_stopped_into_an_entry() {
        let dir = scratch("older");
        let line = format!("{{\"id\":7,\"project\":\"{API}\",\"start\":{NINE}}}\n");
        std::fs::write(super::super::file(&dir), line).unwrap();
        ask(&dir, Request::Stop, NINE + 600);
        let log = Log::read(&dir);
        let entry = log.get(7).unwrap();
        assert_eq!((entry.end, log.running()), (Some(NINE + 600), None));
        // A second timer cannot be started over one that runs.
        ask(&dir, start(), NINE + 700);
        ask(&dir, start(), NINE + 800);
        assert_eq!(Log::read(&dir).entries().count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
