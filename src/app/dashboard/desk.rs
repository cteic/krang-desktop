//! Ticking issues off: what the person pressed, what is being written to
//! the tracker, and what can be undone.
//!
//! Every write starts here, in [`Desk::update`], from a message only the
//! dashboard's own buttons send. Nothing else may send one: the tracker
//! lets only the owner mark work done. See `work::write`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crate::work::write::{self, Status};
use crate::work::{Issue, briefing};

/// How many changes can be undone, the newest first.
const KEPT: usize = 20;

/// What the person says about an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Done,
    /// Closed without being done.
    NotDoing,
}

impl Verdict {
    fn status(self) -> Status {
        match self {
            Verdict::Done => Status::Done,
            Verdict::NotDoing => Status::Cancelled,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Verdict::Done => "done",
            Verdict::NotDoing => "not doing",
        }
    }
}

#[derive(Debug, Clone)]
pub enum DeskMessage {
    /// Tick these issues off. Claimed ones wait for [`DeskMessage::Sure`].
    Close(Vec<String>, Verdict),
    /// The second press, for issues an agent has.
    Sure,
    /// Select an issue, or take it out of the selection.
    Select(String),
    /// Select exactly these, which is every row on show, or none.
    SelectAll(Vec<String>),
    /// Leave those issues as they are.
    Keep,
    Undo,
    /// Put away the line about the last change.
    Dismiss,
    /// The tracker answered. From the app itself, never from a button.
    Written(Arc<Written>),
}

/// Issues that were closed together, each as it was before.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub issues: Vec<Issue>,
    pub verdict: Verdict,
}

impl Change {
    /// Who had a claim that undoing this does not bring back.
    pub fn claims(&self) -> BTreeSet<&str> {
        let ended = self.issues.iter().filter(|issue| holds_claim(issue));
        ended
            .filter_map(|issue| issue.claimed_by.as_deref())
            .collect()
    }
}

/// What to write, worked out when the person pressed.
#[derive(Debug, Clone)]
pub struct Job {
    change: Change,
    undo: bool,
}

/// What came of a [`Job`]: the tracker's answer for each issue in turn.
#[derive(Debug, Clone)]
pub struct Written {
    job: Job,
    answers: Vec<Result<(), String>>,
}

impl Job {
    /// Writes each issue in turn. It blocks, so call it off the window's
    /// thread. One job runs at a time, whichever dashboard it came from.
    pub fn run(self, program: &Result<PathBuf, String>) -> Written {
        static ONE: Mutex<()> = Mutex::new(());
        let _turn = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let write = |issue: &Issue| {
            let status = match self.undo {
                true => Status::of(&issue.status).ok_or("its old status is not known")?,
                false => self.change.verdict.status(),
            };
            write::set(
                program.as_deref().map_err(String::clone)?,
                &issue.id,
                status,
            )
        };
        let answers = self.change.issues.iter().map(write).collect();
        Written { job: self, answers }
    }

    /// The answer when the job could not be run at all.
    pub fn failed(self, error: &str) -> Written {
        let answers = vec![Err(error.to_string()); self.change.issues.len()];
        Written { job: self, answers }
    }
}

impl Written {
    /// Whether the tracker may now hold something the list does not know:
    /// after an undo, and after a write it refused.
    pub fn needs_reading(&self) -> bool {
        self.job.undo || self.answers.iter().any(Result::is_err)
    }
}

/// Whether ticking this issue off would end an agent's claim.
pub fn holds_claim(issue: &Issue) -> bool {
    Status::of(&issue.status).is_some_and(Status::holds_claim)
}

#[derive(Debug, Default)]
pub struct Desk {
    /// The issues selected to be ticked off together.
    selected: BTreeSet<String>,
    /// What waits for the second press.
    asking: Option<(Vec<String>, Verdict)>,
    /// The issues being written now, each with its verdict.
    writing: Vec<(String, Verdict)>,
    changes: Vec<Change>,
    /// The issues the last write left as they were, with what was said.
    failures: Vec<(String, String)>,
    /// Sensitive issues closed here. They are no longer in the list, and
    /// the briefing may still name them.
    closed: Vec<Issue>,
    /// Goes up with every answer, so a list read before it is known to be
    /// out of date.
    pub version: u64,
}

impl Desk {
    /// Takes a message and gives what to write, if anything.
    pub fn update(&mut self, message: DeskMessage, issues: &mut Vec<Issue>) -> Option<Job> {
        match message {
            DeskMessage::Close(ids, verdict) => {
                self.failures.clear();
                let claimed = |issue: &Issue| ids.contains(&issue.id) && holds_claim(issue);
                if issues.iter().any(claimed) {
                    self.asking = Some((ids, verdict));
                    return None;
                }
                self.asking = None;
                self.close(&ids, verdict, issues)
            }
            DeskMessage::Sure => {
                let (ids, verdict) = self.asking.take()?;
                self.close(&ids, verdict, issues)
            }
            DeskMessage::Select(id) => {
                self.asking = None;
                if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
                None
            }
            DeskMessage::SelectAll(ids) => {
                self.asking = None;
                self.selected = ids.into_iter().collect();
                None
            }
            DeskMessage::Keep => {
                self.asking = None;
                None
            }
            DeskMessage::Undo => {
                self.failures.clear();
                let change = self.changes.pop()?;
                Some(Job { change, undo: true })
            }
            DeskMessage::Dismiss => {
                self.failures.clear();
                self.changes.clear();
                None
            }
            DeskMessage::Written(written) => {
                self.written(&written, issues);
                None
            }
        }
    }

    fn close(&mut self, ids: &[String], verdict: Verdict, issues: &[Issue]) -> Option<Job> {
        let mut chosen = Vec::new();
        for issue in issues.iter().filter(|issue| ids.contains(&issue.id)) {
            self.selected.remove(&issue.id);
            if self.verdict_on(&issue.id).is_some() {
                continue;
            }
            // Without the old status there would be no way back.
            match Status::of(&issue.status) {
                Some(_) => chosen.push(issue.clone()),
                None => self.failures.push((
                    issue.id.clone(),
                    String::from("the app does not know its status, so it could not undo this"),
                )),
            }
        }
        if chosen.is_empty() {
            return None;
        }
        self.writing
            .extend(chosen.iter().map(|issue| (issue.id.clone(), verdict)));
        let change = Change {
            issues: chosen,
            verdict,
        };
        Some(Job {
            change,
            undo: false,
        })
    }

    /// Takes closed issues off the list, puts undone ones back on it, and
    /// keeps what the tracker said about the rest.
    fn written(&mut self, written: &Written, issues: &mut Vec<Issue>) {
        self.version += 1;
        let Change {
            issues: tried,
            verdict,
        } = &written.job.change;
        let (mut went, mut stayed) = (Vec::new(), Vec::new());
        for (issue, answer) in tried.iter().zip(&written.answers) {
            self.writing.retain(|(id, _)| *id != issue.id);
            match answer {
                Ok(()) => went.push(issue.clone()),
                Err(error) => {
                    self.failures.push((issue.id.clone(), error.clone()));
                    stayed.push(issue.clone());
                }
            }
        }
        for issue in &went {
            issues.retain(|other| other.id != issue.id);
        }
        let left = if written.job.undo {
            for mut issue in went {
                if holds_claim(&issue) {
                    issue.claimed_by = None;
                }
                issues.push(issue);
            }
            stayed
        } else {
            let sensitive = went.iter().filter(|issue| issue.sensitive).cloned();
            self.closed.extend(sensitive);
            went
        };
        if !left.is_empty() {
            self.changes.push(Change {
                issues: left,
                verdict: *verdict,
            });
            let over = self.changes.len().saturating_sub(KEPT);
            self.changes.drain(..over);
        }
    }

    /// Forgets what no longer matches the list that was just read: an issue
    /// that is open again was changed elsewhere, so it is not undone.
    pub fn reread(&mut self, issues: &[Issue]) {
        let open: BTreeSet<&str> = issues.iter().map(|issue| issue.id.as_str()).collect();
        for change in &mut self.changes {
            change
                .issues
                .retain(|issue| !open.contains(issue.id.as_str()));
        }
        self.changes.retain(|change| !change.issues.is_empty());
        self.selected.retain(|id| open.contains(id.as_str()));
        if let Some((ids, _)) = &mut self.asking {
            ids.retain(|id| open.contains(id.as_str()));
        }
        self.asking.take_if(|(ids, _)| ids.is_empty());
    }

    /// Forgets the selection and the question, because the rows they are
    /// about may no longer be on show.
    pub fn leave(&mut self) {
        self.selected.clear();
        self.asking = None;
    }

    pub fn selected(&self) -> &BTreeSet<String> {
        &self.selected
    }

    /// What is being written about an issue now.
    pub fn verdict_on(&self, id: &str) -> Option<Verdict> {
        let written = self.writing.iter().find(|(written, _)| written == id);
        written.map(|(_, verdict)| *verdict)
    }

    pub fn asking(&self) -> Option<(&[String], Verdict)> {
        self.asking
            .as_ref()
            .map(|(ids, verdict)| (ids.as_slice(), *verdict))
    }

    /// The change Undo would take back.
    pub fn last(&self) -> Option<&Change> {
        self.changes.last()
    }

    pub fn closed(&self) -> &[Issue] {
        &self.closed
    }

    /// What the last write could not do, in the tracker's words. While
    /// titles are hidden, words that hold one are not shown.
    pub fn failure(&self, issues: &[Issue], reveal: bool) -> Option<String> {
        let (id, said) = self.failures.first()?;
        let known = issues.iter().chain(&self.closed);
        let hidden = known.filter(|issue| issue.sensitive && !reveal);
        let said = match hidden.into_iter().any(|issue| holds(said, &issue.title)) {
            true => "what krang said holds a hidden title, so it is not shown",
            false => said.trim_end_matches('.'),
        };
        Some(match self.failures.len() {
            1 => format!("{id} was not changed: {said}."),
            count => format!("{count} issues were not changed. {id}: {said}."),
        })
    }
}

/// Whether words hold a title, or the start of one that was cut short.
fn holds(words: &str, title: &str) -> bool {
    const START: usize = 12;
    let start: String = title.trim().to_lowercase().chars().take(START).collect();
    !start.is_empty() && words.to_lowercase().contains(start.trim())
}

/// The issue a line names: its id, and its title unless that is hidden.
pub fn named(issue: &Issue, reveal: bool) -> String {
    match issue.sensitive && !reveal {
        true => issue.id.clone(),
        false => format!("{} {}", issue.id, briefing::title(issue, reveal)),
    }
}
