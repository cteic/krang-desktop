//! The worklog: the hours a person worked on each project, and the blocks
//! they planned.
//!
//! `worklog.jsonl` in the state folder has one line per change. A line is a
//! whole record with its id, so a correction is a new line with the same id
//! and a deletion is a line marked deleted. The newest line for an id is
//! what the app shows. Nothing is ever rewritten, so every earlier version
//! of an entry stays in the file. A line that does not parse is counted and
//! the count is shown.
//!
//! A running timer is a record with a start and no end. Its start is a time
//! on the clock, so it is still right after the app restarts.

pub mod agenda;
pub mod dayplan;
pub mod export;
pub mod feeds;
pub mod gitlog;
pub mod ics;
pub mod import;
pub mod links;
pub mod looks;
pub mod output;
pub mod recur;
pub mod session;
pub mod timer;
pub mod totals;
pub mod zone;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shell::jsonl;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Time that was worked.
    #[default]
    Entry,
    /// A block planned for later. It counts for nothing until it is done.
    Plan,
}

/// One version of an entry or a planned block.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    #[serde(default)]
    pub kind: Kind,
    /// The project's folder, as the project list names it. Empty is none.
    #[serde(default)]
    pub project: String,
    /// Seconds since 1970.
    pub start: u64,
    /// None is a timer that is still running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// When this version was written.
    #[serde(default)]
    pub written: u64,
    /// The timer's mode, for an entry the timer made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<timer::Mode>,
    /// Seconds between the start and the end that were paused. The file
    /// does not say when in the entry the pause was.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub paused: u64,
    /// Where an imported entry came from, such as `trath:0c6c`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

fn is_zero(seconds: &u64) -> bool {
    *seconds == 0
}

impl Record {
    /// How long it lasted, or has lasted by `now` when it is running.
    pub fn seconds(&self, now: u64) -> u64 {
        let span = self.end.unwrap_or(now).saturating_sub(self.start);
        span.saturating_sub(self.paused)
    }
}

/// What the person typed for an entry or a planned block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    pub project: String,
    pub start: u64,
    pub end: u64,
    pub note: String,
}

/// The newest version of every record, in the order they were first made.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Log {
    records: Vec<Record>,
    /// Lines of the file that were not read.
    pub unread: usize,
    /// The highest id in use. A line that was not read may hold an id, so
    /// each one counts as the next id of its time.
    highest: u64,
    /// The file is there and could not be read. Nothing is added to a log
    /// in this state: it looks empty, and its ids would be given again.
    pub refused: bool,
}

/// Why nothing is kept when [`Log::refused`] is set.
pub const REFUSED: &str = "The worklog file could not be read, so nothing was changed.";

/// The id in a line that did not parse, when the line holds a whole one.
fn id_in(line: &[u8]) -> Option<u64> {
    let line = String::from_utf8_lossy(line);
    let (_, rest) = line.split_once("\"id\":")?;
    let (id, _) = rest.split_once(',')?;
    id.trim().parse().ok()
}

pub fn file(dir: &Path) -> PathBuf {
    dir.join("worklog.jsonl")
}

impl Log {
    /// The log in the state folder. A missing file is an empty log.
    pub fn read(dir: &Path) -> Self {
        match jsonl::bytes(&file(dir)) {
            Ok(bytes) => Self::from_bytes(&bytes),
            Err(_) => Self {
                refused: true,
                ..Self::default()
            },
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let mut log = Self::default();
        for line in jsonl::parse::<Record>(bytes) {
            match line {
                Ok(record) => log.put(record),
                Err(line) => {
                    log.unread += 1;
                    let next = log.highest.saturating_add(1);
                    log.highest = next.max(id_in(line).unwrap_or(0));
                }
            }
        }
        log
    }

    fn put(&mut self, record: Record) {
        self.highest = self.highest.max(record.id);
        match self.records.iter_mut().find(|known| known.id == record.id) {
            Some(known) => *known = record,
            None => self.records.push(record),
        }
    }

    fn live(&self) -> impl Iterator<Item = &Record> {
        self.records.iter().filter(|record| !record.deleted)
    }

    /// The finished entries and the running timer.
    pub fn entries(&self) -> impl Iterator<Item = &Record> {
        self.live().filter(|record| record.kind == Kind::Entry)
    }

    pub fn plans(&self) -> impl Iterator<Item = &Record> {
        self.live().filter(|record| record.kind == Kind::Plan)
    }

    pub fn running(&self) -> Option<&Record> {
        self.entries().find(|record| record.end.is_none())
    }

    pub fn get(&self, id: u64) -> Option<&Record> {
        self.live().find(|record| record.id == id)
    }

    /// A record that may be deleted.
    pub fn any(&self, id: u64) -> Option<&Record> {
        self.records.iter().find(|record| record.id == id)
    }

    /// Shows a running timer with this much of it paused, without writing
    /// anything: the file gets the pause when the timer stops.
    pub fn pause(&mut self, id: u64, paused: u64) {
        let running = self.records.iter_mut().find(|record| record.id == id);
        if let Some(running) = running.filter(|record| record.end.is_none()) {
            running.paused = paused;
        }
    }

    /// Whether any record, deleted or not, came from this source.
    pub fn has_source(&self, source: &str) -> bool {
        self.records.iter().any(|record| record.source == source)
    }

    /// The id the next new record gets.
    pub fn next_id(&self) -> u64 {
        self.highest.saturating_add(1)
    }

    /// A timer started now. One timer runs at a time.
    pub fn start(&self, project: &str, now: u64) -> Result<Record, String> {
        if self.running().is_some() {
            return Err(String::from("A timer is already running. Stop it first."));
        }
        Ok(Record {
            id: self.next_id(),
            project: project.to_string(),
            start: now,
            written: now,
            ..Record::default()
        })
    }

    /// The running timer, ended now.
    pub fn stop(&self, now: u64) -> Result<Record, String> {
        let running = self.running().ok_or("No timer is running.")?;
        Ok(Record {
            end: Some(now.max(running.start)),
            written: now,
            ..running.clone()
        })
    }

    /// A new entry or planned block from what was typed.
    pub fn add(&self, kind: Kind, draft: Draft, now: u64) -> Result<Record, String> {
        if draft.end <= draft.start {
            return Err(String::from("The end is not after the start."));
        }
        Ok(Record {
            id: self.next_id(),
            kind,
            project: draft.project,
            start: draft.start,
            end: Some(draft.end),
            note: draft.note,
            written: now,
            ..Record::default()
        })
    }

    /// A correction of a finished entry or a planned block.
    pub fn change(&self, id: u64, draft: Draft, now: u64) -> Result<Record, String> {
        let known = self.get(id).ok_or("That entry is no longer there.")?;
        if known.end.is_none() {
            return Err(String::from("Stop the timer before you correct it."));
        }
        let (kind, mode, source) = (known.kind, known.mode, known.source.clone());
        let paused = known.paused;
        let changed = self.add(kind, draft, now)?;
        Ok(Record {
            id,
            mode,
            source,
            // A pause longer than the corrected entry cannot be kept.
            paused: if paused < changed.seconds(now) {
                paused
            } else {
                0
            },
            ..changed
        })
    }

    pub fn delete(&self, id: u64, now: u64) -> Result<Record, String> {
        let known = self.get(id).ok_or("That entry is no longer there.")?;
        Ok(Record {
            deleted: true,
            written: now,
            ..known.clone()
        })
    }

    /// A planned block that was worked as planned: it becomes an entry.
    pub fn done(&self, id: u64, now: u64) -> Result<Record, String> {
        let plan = self.get(id).filter(|record| record.kind == Kind::Plan);
        let plan = plan.ok_or("That planned block is no longer there.")?;
        Ok(Record {
            kind: Kind::Entry,
            written: now,
            ..plan.clone()
        })
    }

    /// Writes a record at the end of the file, then shows it. A record that
    /// could not be written is not shown as if it were kept.
    pub fn keep(&mut self, dir: &Path, record: Record) -> std::io::Result<()> {
        if self.refused {
            return Err(std::io::Error::other(REFUSED));
        }
        jsonl::append(&file(dir), &record)?;
        self.put(record);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(project: &str, start: u64, end: u64) -> Draft {
        Draft {
            project: project.to_string(),
            start,
            end,
            note: String::new(),
        }
    }

    fn temporary(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-worklog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn one_timer_runs_at_a_time_and_survives_a_restart() {
        let dir = temporary("timer");
        let mut log = Log::default();
        let started = log.start("/Users/demo/src/demo-api", 1000).unwrap();
        log.keep(&dir, started).unwrap();
        assert!(log.start("/Users/demo/src/tide-times", 1100).is_err());

        // A restart reads the file again: the timer is still running, and
        // its length comes from the clock.
        let mut log = Log::read(&dir);
        let running = log.running().cloned().unwrap();
        assert_eq!((running.start, running.end), (1000, None));
        assert_eq!(running.seconds(4600), 3600);

        let stopped = log.stop(4600).unwrap();
        log.keep(&dir, stopped).unwrap();
        assert_eq!(log.running(), None);
        assert!(log.stop(4700).is_err());
        let entries: Vec<&Record> = log.entries().collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].seconds(9999), 3600);
        assert_eq!(Log::read(&dir), log);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_correction_and_a_deletion_keep_every_earlier_line() {
        let dir = temporary("history");
        let mut log = Log::default();
        let first = log.add(Kind::Entry, draft("a", 100, 200), 300).unwrap();
        let second = log.add(Kind::Entry, draft("b", 100, 200), 300).unwrap();
        assert_eq!(first.id, second.id, "ids come from what is kept");
        log.keep(&dir, first.clone()).unwrap();
        let second = log.add(Kind::Entry, draft("b", 400, 500), 600).unwrap();
        log.keep(&dir, second.clone()).unwrap();
        assert_ne!(first.id, second.id);

        let mut fixed = draft("a", 100, 260);
        fixed.note = String::from("ran over");
        let fixed = log.change(first.id, fixed, 700).unwrap();
        log.keep(&dir, fixed).unwrap();
        let gone = log.delete(second.id, 800).unwrap();
        log.keep(&dir, gone).unwrap();

        let shown: Vec<&Record> = log.entries().collect();
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0].end, shown[0].note.as_str()),
            (Some(260), "ran over")
        );
        assert!(log.change(second.id, draft("b", 1, 2), 900).is_err());
        assert!(log.delete(second.id, 900).is_err());
        // Four changes are four lines: nothing was overwritten.
        let text = std::fs::read_to_string(file(&dir)).unwrap();
        assert_eq!(text.lines().count(), 4);
        assert_eq!(Log::read(&dir), log);
        // A deleted id is not given to a new entry.
        let next = log.add(Kind::Entry, draft("c", 1, 2), 900).unwrap();
        assert_eq!(next.id, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_must_end_after_it_starts() {
        let log = Log::default();
        assert!(log.add(Kind::Entry, draft("a", 200, 200), 300).is_err());
        assert!(log.add(Kind::Entry, draft("a", 200, 100), 300).is_err());
    }

    #[test]
    fn a_planned_block_counts_only_once_it_is_done() {
        let mut log = Log::default();
        let dir = temporary("plan");
        let plan = log.add(Kind::Plan, draft("a", 100, 3700), 50).unwrap();
        log.keep(&dir, plan.clone()).unwrap();
        assert_eq!(log.entries().count(), 0);
        assert_eq!(log.plans().count(), 1);
        let done = log.done(plan.id, 4000).unwrap();
        log.keep(&dir, done).unwrap();
        assert_eq!(log.plans().count(), 0);
        let entry = log.entries().next().unwrap();
        assert_eq!((entry.start, entry.end), (100, Some(3700)));
        assert!(log.done(plan.id, 4100).is_err(), "it is an entry now");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_timed_entry_keeps_its_mode_and_leaves_its_pauses_out() {
        // A line written before modes were kept reads as it always did.
        let old = "{\"id\":1,\"kind\":\"entry\",\"project\":\"a\",\"start\":100,\"end\":700,\"written\":700}";
        let log = Log::from_text(old);
        let entry = log.get(1).cloned().unwrap();
        assert_eq!((entry.mode, entry.paused, entry.seconds(0)), (None, 0, 600));
        assert_eq!(serde_json::to_string(&entry).unwrap(), old);

        let timed = Record {
            id: 2,
            mode: Some(timer::Mode::Pomodoro),
            paused: 120,
            source: String::from("trath:abc"),
            ..entry
        };
        assert_eq!(timed.seconds(0), 480);
        let mut log = Log::from_text(&serde_json::to_string(&timed).unwrap());
        assert_eq!(log.get(2), Some(&timed));
        // A correction keeps where the entry came from and its mode. Its
        // pause goes when the new times are shorter than the pause.
        let fixed = log.change(2, draft("a", 100, 900), 950).unwrap();
        assert_eq!((fixed.mode, fixed.paused), (timed.mode, 120));
        assert_eq!(fixed.source, "trath:abc");
        log.put(fixed);
        let short = log.change(2, draft("a", 100, 160), 960).unwrap();
        assert_eq!((short.paused, short.seconds(0)), (0, 60));
    }

    #[test]
    fn a_torn_line_loses_no_later_entry_and_its_id_is_not_given_again() {
        let dir = temporary("torn");
        let mut log = Log::default();
        log.keep(
            &dir,
            log.add(Kind::Entry, draft("a", 100, 200), 300).unwrap(),
        )
        .unwrap();
        // The second entry was cut inside a letter of its note.
        let mut torn = std::fs::read(file(&dir)).unwrap();
        torn.extend(b"{\"id\":2,\"start\":5,\"note\":\"caf\xc3");
        std::fs::write(file(&dir), torn).unwrap();
        let mut log = Log::read(&dir);
        assert_eq!(
            (log.entries().count(), log.unread, log.next_id()),
            (1, 1, 3)
        );
        let next = log.add(Kind::Entry, draft("b", 400, 500), 600).unwrap();
        log.keep(&dir, next).unwrap();
        let log = Log::read(&dir);
        assert_eq!((log.entries().count(), log.unread), (2, 1));
        // An id cut short may be any: the next one of its time is left.
        let log = Log::from_text("{\"id\":8,\"start\":1,\"end\":2}\n{\"id\":9");
        assert_eq!(log.next_id(), 10);
        let log = Log::from_text("{\"id\":40,\"start\":1,");
        assert_eq!(log.next_id(), 41);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_an_empty_log() {
        let dir = temporary("refused");
        std::fs::create_dir_all(file(&dir)).unwrap();
        let mut log = Log::read(&dir);
        assert!(log.refused);
        let entry = log.add(Kind::Entry, draft("a", 1, 2), 3).unwrap();
        assert!(log.keep(&dir, entry).is_err());
        assert_eq!(log.entries().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_line_that_does_not_parse_is_counted_not_hidden() {
        let text = "{\"id\":1,\"start\":10,\"end\":20}\nnot json\n\n{\"id\":2}\n";
        let log = Log::from_text(text);
        assert_eq!(log.entries().count(), 1);
        assert_eq!(log.unread, 2);
    }
}
