//! PR feedback: every line note the person posted to GitHub, kept with
//! its kind, its label and what became of it. Each note is a person's
//! judgement on a real change, so the set is ground truth for judging
//! automated reviewers. A note is kept only after GitHub said it was
//! posted. Drafts never reach this file.
//!
//! The notes are one JSON line each in [`FILE`] in the state folder. What
//! became of them is read from GitHub by [`super::outcome`], which only
//! reads.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::repo::Repo;
use super::words::print;

/// The file in the state folder.
pub const FILE: &str = "pr-feedback.jsonl";

/// How many lines apart a reviewer's finding and a note may be and still
/// be on the same thing. A finding on line 85 catches a note on 88.
pub const NEAR: u32 = 3;

/// What the person wants done about a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Fix it in this pull request.
    #[default]
    FixNow,
    /// Fix it later: posting it also makes an issue in Krang Work.
    FollowUp,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::FixNow, Kind::FollowUp];

    pub fn label(self) -> &'static str {
        match self {
            Kind::FixNow => "Fix now",
            Kind::FollowUp => "Follow-up",
        }
    }

    /// Its word in an export.
    pub fn word(self) -> &'static str {
        match self {
            Kind::FixNow => "fix-now",
            Kind::FollowUp => "follow-up",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Bug,
    Security,
    Design,
    TestGap,
    Style,
    Other,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Bug,
        Category::Security,
        Category::Design,
        Category::TestGap,
        Category::Style,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Bug => "Bug",
            Category::Security => "Security",
            Category::Design => "Design",
            Category::TestGap => "Test gap",
            Category::Style => "Style",
            Category::Other => "Other",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Category::Bug => "bug",
            Category::Security => "security",
            Category::Design => "design",
            Category::TestGap => "test-gap",
            Category::Style => "style",
            Category::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    High,
    Medium,
    Low,
}

impl Severity {
    pub const ALL: [Severity; 3] = [Severity::High, Severity::Medium, Severity::Low];

    pub fn label(self) -> &'static str {
        match self {
            Severity::High => "High",
            Severity::Medium => "Medium",
            Severity::Low => "Low",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        }
    }
}

/// What a person put on a note besides its words. Each part may be left
/// empty but the kind, which is Fix now until changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Label {
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub category: Option<Category>,
    #[serde(default)]
    pub severity: Option<Severity>,
}

impl Label {
    /// `Bug, high`, or the one that is set, or nothing.
    pub fn words(&self) -> String {
        let parts = [
            self.category.map(Category::label),
            self.severity.map(Severity::word),
        ];
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        parts.join(", ")
    }
}

/// What became of a note, as GitHub said when it was last asked. None is
/// not known: never asked, or GitHub's answer did not say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// A later commit removed or rewrote a noted line.
    #[serde(default)]
    pub fixed: Option<bool>,
    #[serde(default)]
    pub resolved: Option<bool>,
    /// Another account wrote in the note's thread after it.
    #[serde(default)]
    pub replied: Option<bool>,
    #[serde(default)]
    pub merged: Option<bool>,
    /// When GitHub was asked, in seconds since 1970.
    #[serde(default)]
    pub read_at: Option<u64>,
    /// Why part of it could not be read.
    #[serde(default)]
    pub error: Option<String>,
}

impl Outcome {
    /// One or two words for a list.
    pub fn words(&self) -> String {
        if self.read_at.is_none() {
            return String::from("not read yet");
        }
        let flags = [
            (self.fixed, "fixed"),
            (self.resolved, "resolved"),
            (self.replied, "replied"),
            (self.merged, "merged"),
        ];
        let said: Vec<&str> = flags
            .iter()
            .filter(|(flag, _)| *flag == Some(true))
            .map(|(_, word)| *word)
            .collect();
        match said.is_empty() {
            true => String::from("open"),
            false => said.join(", "),
        }
    }
}

/// A reviewer that caught a note: CodeRabbit's thread on the pull
/// request, or a CodeRabbit review run from this app on the branch.
pub const ON_GITHUB: &str = "coderabbit-github";
pub const RUN_HERE: &str = "coderabbit-local";

/// How a reviewer is named on screen.
pub fn reviewer(name: &str) -> &str {
    match name {
        ON_GITHUB => "CodeRabbit on GitHub",
        RUN_HERE => "CodeRabbit run here",
        other => other,
    }
}

/// One note as it was posted, with what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posted {
    /// The same for the same note on every run: see [`id`].
    pub id: String,
    /// `owner/name`.
    pub repo: String,
    pub number: u32,
    #[serde(default)]
    pub title: String,
    /// The pull request's address.
    pub url: String,
    /// The address of the review the note went in.
    #[serde(default)]
    pub review_url: String,
    /// The commit the note was posted on.
    pub head: String,
    pub path: String,
    /// On a removed line, so the lines are numbers in the old file.
    #[serde(default)]
    pub old: bool,
    pub start: u32,
    pub end: u32,
    pub text: String,
    #[serde(default)]
    pub label: Label,
    /// When GitHub said it was posted, in seconds since 1970.
    pub posted_at: u64,
    #[serde(default)]
    pub outcome: Outcome,
    /// The reviewers that found something within [`NEAR`] lines of it.
    #[serde(default)]
    pub caught_by: Vec<String>,
    /// The Krang Work issue made for a follow-up.
    #[serde(default)]
    pub issue: Option<String>,
    /// Why that issue was not made.
    #[serde(default)]
    pub issue_error: Option<String>,
}

/// A note's id: a number from its pull request, place, words and time.
pub fn id(repo: &str, number: u32, path: &str, line: u32, text: &str, at: u64) -> String {
    let parts = [
        repo.as_bytes(),
        &number.to_be_bytes(),
        path.as_bytes(),
        &line.to_be_bytes(),
        text.as_bytes(),
        &at.to_be_bytes(),
    ];
    format!("{:016x}", print(&parts))
}

impl Posted {
    /// Whether its repository is one the app may read and export.
    pub fn allowed(&self) -> bool {
        let Some((owner, name)) = self.repo.split_once('/') else {
            return false;
        };
        let repo = Repo {
            owner: owner.to_string(),
            name: name.to_string(),
        };
        repo.allowed() && !name.is_empty() && !name.contains('/')
    }

    /// Whether a line on the same side of the same file is on it or
    /// within [`NEAR`] lines of it.
    pub fn near(&self, path: &str, line: u32) -> bool {
        path == self.path && line + NEAR >= self.start && line <= self.end + NEAR
    }

    /// Adds a reviewer that caught it, once.
    pub fn caught(&mut self, reviewer: &str) {
        if !self.caught_by.iter().any(|name| name == reviewer) {
            self.caught_by.push(reviewer.to_string());
        }
    }
}

/// What is found by a reviewer: the reviewer, the file and the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub reviewer: &'static str,
    pub path: String,
    pub line: u32,
}

/// Marks each note that a finding is near. A finding with no line is not
/// near anything.
pub fn catch(posted: &mut [Posted], found: &[Found]) {
    for note in posted.iter_mut().filter(|note| !note.old) {
        for finding in found {
            if note.near(&finding.path, finding.line) {
                note.caught(finding.reviewer);
            }
        }
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Every note that was posted, oldest first. A line that cannot be read
/// is left out, and [`save`] keeps the old file beside the new one.
pub fn load(dir: &Path) -> Vec<Posted> {
    let text = std::fs::read_to_string(file(dir)).unwrap_or_default();
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Whether the file has a line that [`load`] left out.
fn torn(dir: &Path) -> bool {
    let text = std::fs::read_to_string(file(dir)).unwrap_or_default();
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    lines.any(|line| serde_json::from_str::<Posted>(line).is_err())
}

/// Writes every note, one line each, to a temporary file and renames it,
/// so a crash leaves the last good one. A file with a line that could not
/// be read is moved aside first, not written over.
pub fn save(dir: &Path, posted: &[Posted]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = file(dir);
    if torn(dir) {
        let aside = (1..100)
            .map(|count| file.with_extension(format!("unreadable-{count}")))
            .find(|aside| !aside.exists());
        let aside = aside.ok_or_else(|| std::io::Error::other("too many unreadable files"))?;
        std::fs::rename(&file, aside)?;
    }
    let temporary = file.with_extension("tmp");
    let mut out = std::fs::File::create(&temporary)?;
    for note in posted {
        let line = serde_json::to_string(note).map_err(std::io::Error::other)?;
        writeln!(out, "{line}")?;
    }
    out.sync_all()?;
    std::fs::rename(temporary, file)
}

/// Adds notes that were just posted.
pub fn add(dir: &Path, new: &[Posted]) -> std::io::Result<()> {
    let mut all = load(dir);
    all.extend(new.iter().cloned());
    save(dir, &all)
}

/// Changes the notes with these ids, and leaves the rest as they are on
/// disk now: a note posted meanwhile is kept.
pub fn change(dir: &Path, mut each: impl FnMut(&mut Posted)) -> std::io::Result<Vec<Posted>> {
    let mut all = load(dir);
    all.iter_mut().for_each(&mut each);
    save(dir, &all)?;
    Ok(all)
}

/// A day as `2026-03-02`, in UTC.
pub fn date(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or_default();
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A moment as `2026-03-02T09:00:00Z`.
pub fn moment(seconds: u64) -> String {
    let rest = seconds % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date(seconds),
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The columns of the CSV export, in order. `docs/pr-feedback.md` says
/// what each holds.
pub const COLUMNS: [&str; 23] = [
    "id",
    "repo",
    "pr",
    "pr_title",
    "pr_url",
    "head",
    "file",
    "side",
    "line_start",
    "line_end",
    "note",
    "kind",
    "category",
    "severity",
    "posted_at",
    "fixed",
    "resolved",
    "replied",
    "merged",
    "outcome_read_at",
    "caught_by",
    "ai_caught",
    "issue",
];

/// A CSV field: quoted when it holds a comma, a quote or a line break.
fn field(value: &str) -> String {
    match value.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", value.replace('"', "\"\"")),
        false => value.to_string(),
    }
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "",
    }
}

/// One row of the CSV export.
fn row(note: &Posted) -> String {
    let side = if note.old { "old" } else { "new" };
    let values = [
        note.id.clone(),
        note.repo.clone(),
        note.number.to_string(),
        note.title.clone(),
        note.url.clone(),
        note.head.clone(),
        note.path.clone(),
        side.to_string(),
        note.start.to_string(),
        note.end.to_string(),
        note.text.clone(),
        note.label.kind.word().to_string(),
        note.label.category.map_or("", Category::word).to_string(),
        note.label.severity.map_or("", Severity::word).to_string(),
        moment(note.posted_at),
        flag(note.outcome.fixed).to_string(),
        flag(note.outcome.resolved).to_string(),
        flag(note.outcome.replied).to_string(),
        flag(note.outcome.merged).to_string(),
        note.outcome.read_at.map(moment).unwrap_or_default(),
        note.caught_by.join(";"),
        flag(Some(!note.caught_by.is_empty())).to_string(),
        note.issue.clone().unwrap_or_default(),
    ];
    let fields: Vec<String> = values.iter().map(|value| field(value)).collect();
    fields.join(",")
}

/// The names of the two files an export writes.
pub const EXPORTED: [&str; 2] = ["pr-feedback.csv", "pr-feedback.jsonl"];

/// Writes the notes as CSV and as JSON lines into a folder, which is made
/// when it is missing. A note from a repository outside the two
/// namespaces is left out, whatever the file holds. Gives how many were
/// written.
pub fn export(posted: &[Posted], folder: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(folder)?;
    let kept: Vec<&Posted> = posted.iter().filter(|note| note.allowed()).collect();
    let mut csv = COLUMNS.join(",");
    csv.push('\n');
    let mut lines = String::new();
    for note in &kept {
        csv.push_str(&row(note));
        csv.push('\n');
        lines.push_str(&serde_json::to_string(note).map_err(std::io::Error::other)?);
        lines.push('\n');
    }
    for (name, text) in EXPORTED.iter().zip([csv, lines]) {
        let target = folder.join(name);
        let temporary = target.with_extension("tmp");
        std::fs::write(&temporary, text)?;
        std::fs::rename(temporary, target)?;
    }
    Ok(kept.len())
}

/// Where an export goes unless the person names another folder.
pub const EXPORT_FOLDER: &str = "~/src/labs/reviewer-study/data/feedback/";

#[cfg(test)]
#[path = "feedback_tests.rs"]
mod tests;
