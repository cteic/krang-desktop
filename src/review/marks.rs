//! Where a person is in each review: which files they viewed and what
//! those files said then, the place they stopped, and their notes. Each
//! review is one file under `reviews` in the state folder, so a damaged
//! one costs one review.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::diff::{File, Sign};
use super::feedback::Label;
use super::words::{file_print, line_prints, print};

/// What is being reviewed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    /// A pull request: `owner/name` and its number.
    Pull(String, u32),
    /// A local branch: its project folder and its name.
    Branch(String, String),
}

/// A file as it was when it was marked viewed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// [`file_print`] of its diff.
    pub print: u64,
    /// [`line_prints`] of its diff, to show only what is new later.
    #[serde(default)]
    pub lines: Vec<u64>,
    /// The commit it was read at.
    #[serde(default)]
    pub head: String,
}

impl Seen {
    pub fn of(file: &File, head: &str) -> Self {
        Self {
            print: file_print(file),
            lines: line_prints(file),
            head: head.to_string(),
        }
    }
}

/// A note on one line. It stays on this Mac until the person posts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub path: String,
    /// On a removed line, so `line` is a number in the old file.
    #[serde(default)]
    pub old: bool,
    pub line: u32,
    /// The line's own text, which finds it again when lines move.
    #[serde(default)]
    pub on: String,
    pub text: String,
    /// Fix now or follow-up, and what kind of thing it is.
    #[serde(default)]
    pub label: Label,
}

/// How much was left when the review was last open, for the queue, which
/// does not read every diff.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// Files to read, without the folded ones, and how many are viewed.
    pub files: usize,
    pub viewed: usize,
    /// Changed lines in those files.
    pub lines: u32,
    pub read: u32,
}

impl Tally {
    pub fn done(&self) -> bool {
        self.viewed >= self.files
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub subject: Subject,
    /// The commit the review was last open at.
    #[serde(default)]
    pub head: String,
    /// When it was last open, in seconds since 1970.
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub tally: Tally,
    /// The file on show and the number of the line the person was on.
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub seen: BTreeMap<String, Seen>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// What a viewed mark is worth now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Unread,
    Viewed,
    /// It was viewed, and its diff says something else now.
    Changed,
}

impl Record {
    pub fn new(subject: Subject) -> Self {
        Self {
            subject,
            head: String::new(),
            at: 0,
            tally: Tally::default(),
            file: None,
            line: 0,
            seen: BTreeMap::new(),
            notes: Vec::new(),
        }
    }

    pub fn mark(&self, file: &File) -> Mark {
        match self.seen.get(&file.path) {
            None => Mark::Unread,
            Some(seen) if seen.print == file_print(file) => Mark::Viewed,
            Some(_) => Mark::Changed,
        }
    }
}

/// The line a note is on now: the same line when it still reads the same,
/// or else the nearest one on that side that does. None when it is gone.
pub fn place(note: &Note, file: &File) -> Option<u32> {
    let numbered = |line: &super::diff::Line| match note.old {
        true => line.old.filter(|_| line.sign == Sign::Removed),
        false => line.new,
    };
    let same = file.lines().filter(|line| line.text == note.on);
    same.filter_map(numbered)
        .min_by_key(|number| number.abs_diff(note.line))
}

fn folder(dir: &Path) -> PathBuf {
    dir.join("reviews")
}

/// A subject's own file: words a person can read, and a number, because
/// two names may come out as the same words.
fn file(dir: &Path, subject: &Subject) -> PathBuf {
    let (kind, a, b) = match subject {
        Subject::Pull(slug, number) => ("pull", slug.clone(), number.to_string()),
        Subject::Branch(folder, name) => ("branch", folder.clone(), name.clone()),
    };
    let number = print(&[kind.as_bytes(), a.as_bytes(), b.as_bytes()]);
    let short = a.rsplit('/').next().unwrap_or_default();
    let words = crate::shell::store::slug(&format!("{kind} {short} {b}"));
    let words: String = words.chars().take(60).collect();
    folder(dir).join(format!("{words}-{number:016x}.json"))
}

/// Every review that was begun. One that cannot be read is left out, and
/// stays where it is until that review is opened again.
pub fn all(dir: &Path) -> Vec<Record> {
    let listed = std::fs::read_dir(folder(dir)).into_iter().flatten();
    let files = listed
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "json"));
    files
        .filter_map(|path| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok())
        .collect()
}

/// A review as it was left, or a new one. A file that cannot be read is
/// moved aside, not written over: it may hold notes.
pub fn load(dir: &Path, subject: &Subject) -> Result<Record, String> {
    let file = file(dir, subject);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Record::new(subject.clone()));
        }
        Err(error) => return Err(format!("{}: {error}", file.display())),
    };
    if let Ok(record) = serde_json::from_str(&text) {
        return Ok(record);
    }
    let aside = (1..100)
        .map(|count| file.with_extension(format!("unreadable-{count}")))
        .find(|aside| !aside.exists());
    let moved = aside.and_then(|aside| std::fs::rename(&file, aside).ok());
    match moved {
        Some(()) => Ok(Record::new(subject.clone())),
        None => Err(format!("{} cannot be read or moved", file.display())),
    }
}

/// Writes to a temporary file and renames it, so a crash leaves the last
/// good one.
pub fn save(dir: &Path, record: &Record) -> std::io::Result<()> {
    std::fs::create_dir_all(folder(dir))?;
    let file = file(dir, &record.subject);
    let temporary = file.with_extension("tmp");
    std::fs::write(
        &temporary,
        serde_json::to_vec(record).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(temporary, file)
}

#[cfg(test)]
mod tests {
    use super::super::diff::{parse, tests::TWO_HUNKS};
    use super::*;

    fn pull(number: u32) -> Subject {
        Subject::Pull("cteic/demo-api".into(), number)
    }

    fn note(line: u32, on: &str) -> Note {
        Note {
            path: "src/rows.rs".into(),
            old: false,
            line,
            on: on.into(),
            text: "Why?".into(),
            label: Label::default(),
        }
    }

    #[test]
    fn a_review_comes_back_as_it_was_left_and_two_never_share_a_file() {
        let dir = std::env::temp_dir().join(format!("krang-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = parse(TWO_HUNKS).remove(0);
        let mut record = load(&dir, &pull(41)).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(record, Record::new(pull(41)));
        record
            .seen
            .insert(file.path.clone(), Seen::of(&file, "abc1234"));
        record.notes.push(note(11, "let b = 2;"));
        (record.file, record.line) = (Some(file.path.clone()), 7);
        assert!(save(&dir, &record).is_ok());
        assert_eq!(load(&dir, &pull(41)), Ok(record.clone()));
        // Names that read the same as words are still two reviews.
        let branch = |name: &str| Subject::Branch("/src/demo".into(), name.into());
        for name in ["fix/a-b", "fix/a/b", "fix a b"] {
            assert!(save(&dir, &Record::new(branch(name))).is_ok());
        }
        assert_eq!(all(&dir).len(), 4);
        assert_eq!(
            load(&dir, &branch("fix/a/b")).map(|read| read.subject),
            Ok(branch("fix/a/b"))
        );
        // A damaged file is kept beside the new one.
        assert!(std::fs::write(super::file(&dir, &pull(41)), "{ torn").is_ok());
        assert_eq!(load(&dir, &pull(41)), Ok(Record::new(pull(41))));
        let aside = super::file(&dir, &pull(41)).with_extension("unreadable-1");
        assert_eq!(
            std::fs::read_to_string(aside).ok().as_deref(),
            Some("{ torn")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_mark_holds_until_the_file_says_something_else() {
        let file = parse(TWO_HUNKS).remove(0);
        let mut record = Record::new(pull(41));
        assert_eq!(record.mark(&file), Mark::Unread);
        record.seen.insert(file.path.clone(), Seen::of(&file, "a"));
        assert_eq!(record.mark(&file), Mark::Viewed);
        let edited = parse(&TWO_HUNKS.replace("+let c = 3;", "+let c = 4;")).remove(0);
        assert_eq!(record.mark(&edited), Mark::Changed);
    }

    #[test]
    fn a_note_follows_its_line_and_says_when_the_line_is_gone() {
        let file = parse(TWO_HUNKS).remove(0);
        assert_eq!(place(&note(99, "let b = 2;"), &file), Some(11));
        assert_eq!(place(&note(11, "let z = 2;"), &file), None);
        let mut removed = note(40, "old end");
        assert_eq!(place(&removed, &file), None);
        removed.old = true;
        assert_eq!(place(&removed, &file), Some(40));
    }
}
