//! Brings the sessions of Tráth, a small menu-bar work timer, into the
//! worklog.
//!
//! Tráth keeps `sessions.jsonl`: one finished session per line, with times
//! in milliseconds since 1970 and `durationMs` as the work time, which is
//! less than the end minus the start when the session was paused. The file
//! is only read, and only when the person asks.
//!
//! Each session becomes one entry that keeps the session's id as its
//! source, such as `trath:0c6c`. A session whose id is already in the
//! worklog is skipped, so importing twice adds nothing, and an imported
//! entry that was deleted here stays deleted.

use std::path::PathBuf;

use serde::Deserialize;

use super::timer::Mode;
use super::{Kind, Log, Record};
use crate::shell::projects::name_of;

/// The variable that names another file to import, for tests and pictures.
pub const ENV_FILE: &str = "KRANG_TRATH_FILE";

/// Where Tráth keeps its log, as its own README says.
pub const DEFAULT_FILE: &str = "ie.cteic.trath/sessions.jsonl";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    id: String,
    started_at: u64,
    ended_at: u64,
    duration_ms: u64,
    mode: Mode,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

/// The file to import: the one the variable names, or Tráth's own.
pub fn file() -> Option<PathBuf> {
    let named = std::env::var_os(ENV_FILE).filter(|file| !file.is_empty());
    named
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|dir| dir.join(DEFAULT_FILE)))
}

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub added: usize,
    /// Sessions that were imported before.
    pub known: usize,
    /// Lines that are not a session.
    pub unread: usize,
}

impl Counts {
    pub fn words(&self) -> String {
        let sessions = |count: usize| match count {
            1 => String::from("1 session"),
            count => format!("{count} sessions"),
        };
        let mut words = format!("Imported {} from Tráth.", sessions(self.added));
        if self.known > 0 {
            words.push_str(&format!(" {} already here.", sessions(self.known)));
        }
        match self.unread {
            0 => {}
            1 => words.push_str(" 1 line could not be read."),
            count => words.push_str(&format!(" {count} lines could not be read.")),
        }
        words
    }
}

fn source(id: &str) -> String {
    format!("trath:{id}")
}

/// The entries for the sessions in Tráth's log that the worklog does not
/// hold yet. Tráth's project is a word the person typed and the worklog's
/// is a folder: a word that is a known project's name becomes that
/// project, and any other word is kept at the front of the note. So is a
/// word that is the name of two projects: the hours are not guessed.
pub fn records(text: &str, log: &Log, projects: &[String], now: u64) -> (Vec<Record>, Counts) {
    let mut counts = Counts::default();
    let mut records: Vec<Record> = Vec::new();
    let mut id = log.next_id();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let session = serde_json::from_str::<Session>(line).ok();
        let session = session.filter(|session| session.ended_at / 1000 > session.started_at / 1000);
        let Some(session) = session.filter(|session| !session.id.is_empty()) else {
            counts.unread += 1;
            continue;
        };
        let source = source(&session.id);
        if log.has_source(&source) || records.iter().any(|record| record.source == source) {
            counts.known += 1;
            continue;
        }
        let (start, end) = (session.started_at / 1000, session.ended_at / 1000);
        let tag = session.project.unwrap_or_default();
        let named = |project: &&String| name_of(project).eq_ignore_ascii_case(&tag);
        let mut folders = projects.iter().filter(named);
        let folder = match (folders.next(), folders.next()) {
            (Some(folder), None) if !tag.is_empty() => Some(folder),
            _ => None,
        };
        let note = session.note.unwrap_or_default();
        let note = match (folder, tag.is_empty(), note.is_empty()) {
            (Some(_), _, _) | (None, true, _) => note,
            (None, false, true) => tag.clone(),
            (None, false, false) => format!("{tag}: {note}"),
        };
        records.push(Record {
            id,
            kind: Kind::Entry,
            project: folder.cloned().unwrap_or_default(),
            start,
            end: Some(end),
            note,
            written: now,
            mode: Some(session.mode),
            paused: (end - start).saturating_sub(session.duration_ms / 1000),
            source,
            ..Record::default()
        });
        id += 1;
        counts.added += 1;
    }
    (records, counts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up log in Tráth's format: a paused Pomodoro, a deep work
    /// session with a project and a note, a line cut short, and a session
    /// that ends before it starts.
    pub const MADE_UP: &str = concat!(
        r#"{"id":"a1","startedAt":1772442000000,"endedAt":1772444100000,"durationMs":1500000,"mode":"pomodoro","note":null,"project":null}"#,
        "\n",
        r#"{"id":"b2","startedAt":1772445600000,"endedAt":1772451000000,"durationMs":5400000,"mode":"deep","note":"Write retry tests","project":"Demo-API"}"#,
        "\n",
        r#"{"id":"c3","startedAt":1772452800000,"endedAt":1772453400000,"durationMs":600000,"mode":"stopwatch","note":"Invoices","project":"billing"}"#,
        "\n",
        r#"{"id":"d4","startedAt":1772453400000,"endedAt":1772453400000,"durationMs":0,"mode":"stopwatch"}"#,
        "\n",
        r#"{"id":"e5","startedAt":17724"#,
        "\n",
    );

    fn projects() -> Vec<String> {
        vec![String::from("/Users/demo/src/demo-api")]
    }

    #[test]
    fn each_session_becomes_an_entry_with_its_mode_its_pause_and_its_source() {
        let (records, counts) = records(MADE_UP, &Log::default(), &projects(), 99);
        assert_eq!((counts.added, counts.known, counts.unread), (3, 0, 2));
        let first = &records[0];
        assert_eq!((first.id, first.start), (1, 1_772_442_000));
        assert_eq!((first.end, first.paused), (Some(1_772_444_100), 600));
        assert_eq!(first.seconds(0), 1500, "work time, as Tráth counted it");
        assert_eq!(
            (first.mode, first.source.as_str()),
            (Some(Mode::Pomodoro), "trath:a1")
        );
        // A project word that names a known project becomes its folder.
        assert_eq!(records[1].project, "/Users/demo/src/demo-api");
        assert_eq!(records[1].note, "Write retry tests");
        // Any other word is kept in the note, and no project is guessed.
        assert_eq!(
            (records[2].project.as_str(), records[2].note.as_str()),
            ("", "billing: Invoices")
        );
        // Nor when two projects have the word for a name.
        let twice = [projects(), vec![String::from("/Users/demo/old/demo-api")]].concat();
        let (unsure, _) = super::records(MADE_UP, &Log::default(), &twice, 99);
        assert_eq!(
            (unsure[1].project.as_str(), unsure[1].note.as_str()),
            ("", "Demo-API: Write retry tests")
        );
        assert_eq!(
            counts.words(),
            "Imported 3 sessions from Tráth. 2 lines could not be read."
        );
    }

    #[test]
    fn a_second_import_adds_nothing_and_a_deleted_entry_stays_deleted() {
        let mut log = Log::default();
        let (records, _) = records(MADE_UP, &log, &projects(), 99);
        records.into_iter().for_each(|record| log.put(record));
        let gone = log.delete(2, 100).unwrap();
        log.put(gone);
        assert_eq!(log.entries().count(), 2);
        let more = format!(
            "{MADE_UP}{}\n",
            r#"{"id":"f6","startedAt":1772460000000,"endedAt":1772460600000,"durationMs":600000,"mode":"stopwatch"}"#
        );
        let (records, counts) = super::records(&more, &log, &projects(), 101);
        assert_eq!((counts.added, counts.known, counts.unread), (1, 3, 2));
        assert_eq!((records[0].id, records[0].source.as_str()), (4, "trath:f6"));
        assert_eq!(
            counts.words(),
            "Imported 1 session from Tráth. 3 sessions already here. 2 lines could not be read."
        );
        // The same id twice in one file is one entry.
        let twice = format!("{}{}", &more[more.len() - 110..], &more[more.len() - 110..]);
        let (records, _) = super::records(&twice, &Log::default(), &projects(), 101);
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn the_file_is_the_one_the_person_named_or_the_one_trath_documents() {
        assert!(DEFAULT_FILE.ends_with("ie.cteic.trath/sessions.jsonl"));
        // Not read here: tests never touch the person's own file.
        assert!(file().is_some_and(|file| file.ends_with("sessions.jsonl") || file.is_absolute()));
    }
}
