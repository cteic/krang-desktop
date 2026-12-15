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

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Log;
use super::timer::{self, Mode, Outcome, Phase, Running, State};
use crate::chat::harness::SETTINGS_FILE;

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
    let text = std::fs::read_to_string(breaks_file(dir)).unwrap_or_default();
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    let read: Vec<Option<Rest>> = lines.map(|line| serde_json::from_str(line).ok()).collect();
    let unread = read.iter().filter(|rest| rest.is_none()).count();
    (read.into_iter().flatten().collect(), unread)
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
            Err(refused) => (Settings::default(), Some(refused)),
        },
        Err(_) => (Settings::default(), None),
    }
}

pub fn load(dir: &Path) -> Stored {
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
    if agrees {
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
        }),
        None => Phase::Idle,
    };
    stored
}

/// Adds one line to `breaks.jsonl`.
pub fn keep_rest(dir: &Path, rest: &Rest) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut line = serde_json::to_vec(rest).map_err(std::io::Error::other)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(breaks_file(dir))?;
    file.write_all(&line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::worklog::Record;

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
}
