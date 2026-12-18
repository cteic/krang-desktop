//! What is known about a change before someone merges it, as a list of
//! facts. Each names where it came from and opens it. What was not read,
//! did not run or was not worked out is said to be unknown, and nothing
//! here adds the facts up: that is for the person to do.

use std::path::Path;
use std::sync::Arc;

use iced::widget::{Column, button, container, row, text};
use iced::{Element, Length, Padding, Task};

use crate::review::checks::{self, Outcome};
use crate::review::marks::Mark;
use crate::review::{CheckState, Pull, local, merge, rules};
use crate::shell::layout::expand_home;
use crate::style::{self, Tone, measure, size, space};

use super::super::read::blocking;
use super::super::{Message, ReviewsMessage, quiet};
use super::{Act, Screen, ScreenMessage, Work};

/// The most files named in one fact.
const NAMED: usize = 6;

/// What git on this Mac said, once the diff was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    /// The branch it was compared with.
    pub base: String,
    pub behind: Result<u32, String>,
    pub conflicts: Result<Vec<String>, String>,
    /// The checks before a pull request. Only for a local branch.
    pub checks: Option<Result<Vec<Outcome>, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Known,
    /// Something to look at before a merge.
    Look,
    Bad,
    /// It did not run, or could not be read.
    Unknown,
}

/// Where a fact came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(usize),
    /// A file, at one of its lines by the line's place in the diff.
    Line(usize, usize),
    Web(String),
    /// The branch's own row in the queue.
    Queue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub name: &'static str,
    pub state: State,
    pub said: String,
    pub source: Option<Source>,
}

fn counted(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {more}"),
    }
}

/// Some names, and how many more there are.
fn named<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    let more = names.len().saturating_sub(NAMED);
    let mut words = names.take(NAMED).collect::<Vec<_>>().join(", ");
    if more > 0 {
        words.push_str(&format!(" and {more} more"));
    }
    words
}

impl Screen {
    /// Asks git what the diff does not say: how the change stands to its
    /// base, and for a branch, the checks before a pull request.
    pub(super) fn ask_git(&self, id: u64) -> Task<Message> {
        let folder = expand_home(&self.target.folder);
        let head = self.record.head.clone();
        let (base, branch) = match &self.target.change {
            Work::Pull(pull) => (format!("origin/{}", pull.base), false),
            Work::Branch(branch) => (branch.base.clone(), true),
        };
        let read = move || ask(&folder, base, &head, branch);
        let send = super::fetch::wrap(id, self.serial);
        let fallback = |error: String| Local {
            base: String::new(),
            behind: Err(error.clone()),
            conflicts: Err(error.clone()),
            checks: Some(Err(error)),
        };
        Task::perform(blocking(read, fallback), move |local| {
            send(ScreenMessage::Local(Arc::new(local)))
        })
    }

    /// Every fact, in the order a person asks for them.
    pub(super) fn facts(&self) -> Vec<Fact> {
        let mut facts = self.reading();
        match &self.target.change {
            Work::Pull(pull) => {
                facts.extend(on_github(pull));
                facts.push(self.silenced());
                facts.extend(self.threads(pull));
                facts.extend(self.conflicts(Some(pull)));
                facts.push(self.behind(Some(pull)));
            }
            Work::Branch(_) => {
                facts.extend(self.before());
                facts.push(self.silenced());
                facts.push(Fact {
                    name: "Threads",
                    state: State::Known,
                    said: String::from("None: the branch has no pull request."),
                    source: Some(Source::Queue),
                });
                facts.extend(self.conflicts(None));
                facts.push(self.behind(None));
            }
        }
        facts
    }

    /// What changed, and how much of it was read.
    fn reading(&self) -> Vec<Fact> {
        let first = (!self.entries.is_empty()).then_some(Source::File(0));
        let added: u32 = self.entries.iter().map(|it| it.file.added()).sum();
        let removed: u32 = self.entries.iter().map(|it| it.file.removed()).sum();
        let files = counted(self.entries.len(), "file", "files");
        let mut facts = vec![Fact {
            name: "Changed",
            state: State::Known,
            said: format!("{files}, +{added} -{removed}"),
            source: first,
        }];
        let mut push = |name, state, said, source| {
            facts.push(Fact {
                name,
                state,
                said,
                source,
            });
        };
        match &self.target.change {
            Work::Pull(pull) if pull.files > self.entries.len() => push(
                "Not here",
                State::Unknown,
                format!(
                    "GitHub says {} files changed, and this diff has {}. The others were not read.",
                    pull.files,
                    self.entries.len()
                ),
                Some(Source::Web(format!("{}/files", pull.url))),
            ),
            Work::Branch(branch) if branch.dirty.is_some_and(|unsaved| unsaved > 0) => push(
                "Unsaved",
                State::Look,
                format!(
                    "{} in its folder when the queue was read. The diff has only what is committed.",
                    counted(
                        branch.dirty.unwrap_or(0),
                        "file was not committed",
                        "files were not committed"
                    )
                ),
                Some(Source::Queue),
            ),
            _ => {}
        }
        let tally = self.tally();
        let left = tally.files - tally.viewed;
        match self.unread() {
            Some(at) => push(
                "Not read",
                State::Look,
                format!(
                    "{left} of {} not marked viewed",
                    counted(tally.files, "file", "files")
                ),
                Some(Source::File(at)),
            ),
            None => push(
                "Not read",
                State::Known,
                String::from("None: you marked every file viewed."),
                None,
            ),
        }
        let is = |entry: &super::Entry| entry.folded.is_some() && entry.mark != Mark::Viewed;
        let folded: Vec<&super::Entry> = self.entries.iter().filter(|it| is(it)).collect();
        if !folded.is_empty() {
            let names = folded.iter().map(|entry| entry.file.path.as_str());
            push(
                "Folded",
                State::Unknown,
                format!(
                    "{} not counted above and not searched for silenced checks: {}",
                    counted(folded.len(), "file is", "files are"),
                    named(names)
                ),
                self.entries.iter().position(is).map(Source::File),
            );
        }
        facts
    }

    /// The lines that may switch a check off. They are listed below.
    fn silenced(&self) -> Fact {
        let lines = |(at, entry): (usize, &super::Entry)| {
            let lines = entry.checks.iter().map(move |(line, _)| (at, *line));
            lines.collect::<Vec<_>>()
        };
        let found: Vec<(usize, usize)> = self.entries.iter().enumerate().flat_map(lines).collect();
        let (state, said) = match found.len() {
            0 => (
                State::Known,
                String::from(
                    "No line was found that switches a check off. Only known words are looked for.",
                ),
            ),
            count => (
                State::Look,
                format!(
                    "{} that may switch a check off or hide a failure, listed below",
                    counted(count, "line", "lines")
                ),
            ),
        };
        Fact {
            name: "Silenced",
            state,
            said,
            source: found.first().map(|(at, line)| Source::Line(*at, *line)),
        }
    }

    /// The four checks before a pull request, and that none ran on GitHub.
    fn before(&self) -> Vec<Fact> {
        let fact = |state, said| Fact {
            name: "Checks",
            state,
            said,
            source: Some(Source::Queue),
        };
        let mut facts = Vec::new();
        match self.local.as_ref().and_then(|local| local.checks.as_ref()) {
            None => facts.push(fact(
                State::Unknown,
                String::from("the checks before a pull request are still running"),
            )),
            Some(Err(error)) => facts.push(fact(
                State::Unknown,
                format!("the checks before a pull request did not run: {error}"),
            )),
            Some(Ok(outcomes)) => {
                for failed in outcomes.iter().filter(|outcome| !outcome.passed) {
                    let notes = named(failed.notes.iter().map(String::as_str));
                    facts.push(fact(State::Bad, format!("{} failed: {notes}", failed.name)));
                }
                let passed: Vec<&str> = outcomes
                    .iter()
                    .filter(|outcome| outcome.passed)
                    .map(|outcome| outcome.name)
                    .collect();
                if !passed.is_empty() {
                    facts.push(fact(
                        State::Known,
                        format!("Passed on this Mac: {}", passed.join(", ")),
                    ));
                }
            }
        }
        facts.push(fact(
            State::Unknown,
            String::from("no build or test ran on GitHub, because the branch has no pull request"),
        ));
        facts
    }

    fn threads(&self, pull: &Pull) -> Vec<Fact> {
        let fact = |state, said, source| Fact {
            name: "Threads",
            state,
            said,
            source: Some(source),
        };
        let page = || Source::Web(pull.url.clone());
        let mut facts = Vec::new();
        for thread in rules::open_threads(pull) {
            let at = self
                .entries
                .iter()
                .position(|it| it.file.path == thread.path);
            let line = at.and_then(|at| {
                let wanted = thread.line?;
                let mut lines = self.entries[at].file.lines();
                lines.position(|line| match thread.old {
                    true => line.old == Some(wanted),
                    false => line.new == Some(wanted),
                })
            });
            let source = match (at, line) {
                (Some(at), Some(line)) => Source::Line(at, line),
                (Some(at), None) => Source::File(at),
                (None, _) => page(),
            };
            let number = thread
                .line
                .map_or_else(String::new, |line| format!(":{line}"));
            let said = format!(
                "{} on {}{number}: {}",
                rules::author(thread),
                thread.path,
                thread.excerpt.join(" / ")
            );
            facts.push(fact(State::Look, said, source));
        }
        let unread = pull.thread_count.saturating_sub(pull.threads.len());
        if unread > 0 {
            let words = counted(unread, "more thread was", "more threads were");
            facts.push(fact(State::Unknown, format!("{words} not read"), page()));
        }
        if facts.is_empty() {
            facts.push(fact(State::Known, String::from("None is open."), page()));
        }
        facts
    }

    fn conflicts(&self, pull: Option<&Pull>) -> Vec<Fact> {
        let fact = |state, said, source| Fact {
            name: "Conflicts",
            state,
            said,
            source: Some(source),
        };
        let page = || pull.map_or(Source::Queue, |pull| Source::Web(pull.url.clone()));
        match pull.and_then(|pull| pull.mergeable) {
            Some(true) => {
                return vec![fact(
                    State::Known,
                    String::from("None, GitHub says."),
                    page(),
                )];
            }
            Some(false) => {
                let said = String::from("It conflicts with its base, GitHub says.");
                return vec![fact(State::Bad, said, page())];
            }
            None => {}
        }
        let asked = match pull {
            Some(_) => "GitHub has not worked it out, and ",
            None => "",
        };
        let Some(local) = &self.local else {
            let said = format!("{asked}git on this Mac is still trying the merge");
            return vec![fact(State::Unknown, said, page())];
        };
        let base = &local.base;
        match &local.conflicts {
            Err(error) => {
                let said = format!("{asked}git on this Mac could not try the merge: {error}");
                vec![fact(State::Unknown, said, page())]
            }
            Ok(files) if files.is_empty() => {
                let said = format!("None with {base} as this Mac last fetched it.");
                vec![fact(State::Known, said, page())]
            }
            Ok(files) => files
                .iter()
                .map(|path| {
                    let at = self.entries.iter().position(|it| it.file.path == *path);
                    let said = format!("{path} conflicts with {base} as this Mac last fetched it.");
                    fact(State::Bad, said, at.map_or_else(page, Source::File))
                })
                .collect(),
        }
    }

    fn behind(&self, pull: Option<&Pull>) -> Fact {
        let source = pull.map_or(Source::Queue, |pull| Source::Web(pull.url.clone()));
        let (state, said) = match (pull.is_some_and(|pull| pull.behind), &self.local) {
            (true, _) => (
                State::Look,
                String::from("It is behind its base, GitHub says."),
            ),
            (false, None) => (State::Unknown, String::from("git is still counting")),
            (false, Some(local)) => match &local.behind {
                Ok(0) => (
                    State::Known,
                    format!("Not behind {} as this Mac last fetched it.", local.base),
                ),
                Ok(count) => (
                    State::Look,
                    format!(
                        "{} behind {} as this Mac last fetched it",
                        counted(*count as usize, "commit", "commits"),
                        local.base
                    ),
                ),
                Err(error) => (
                    State::Unknown,
                    format!("git on this Mac could not compare it with its base: {error}"),
                ),
            },
        };
        Fact {
            name: "Behind",
            state,
            said,
            source: Some(source),
        }
    }

    /// The facts as rows. A press on one opens where it came from.
    pub(super) fn known<'a>(
        &'a self,
        id: u64,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let facts = self.facts();
        let mut before = "";
        for fact in &facts {
            let name = if fact.name == before { "" } else { fact.name };
            before = fact.name;
            body = body.push(self.fact(id, name, fact));
        }
        let mut unknown: Vec<&str> = facts
            .iter()
            .filter(|fact| fact.state == State::Unknown)
            .map(|fact| fact.name)
            .collect();
        unknown.dedup();
        body.push(quiet(match unknown.is_empty() {
            true => {
                String::from("Whether to merge is for you to say. Nothing above adds up to a yes.")
            }
            false => format!(
                "Not all is known: see {}. Whether to merge is for you to say.",
                unknown.join(", ")
            ),
        }))
    }

    fn fact<'a>(&self, id: u64, name: &'static str, fact: &Fact) -> Element<'a, Message> {
        let (tone, said) = match fact.state {
            State::Known => (None, fact.said.clone()),
            State::Look => (Some(Tone::Wait), fact.said.clone()),
            State::Bad => (Some(Tone::Bad), fact.said.clone()),
            State::Unknown => (Some(Tone::Wait), format!("Unknown: {}", fact.said)),
        };
        let words = text(said).size(size::LABEL).width(Length::Fill);
        let words = match tone {
            Some(tone) => words.style(style::toned(tone)),
            None => words,
        };
        let line =
            row![container(quiet(name)).width(measure::PROPERTY_KEY), words].spacing(space::M);
        let edge = Padding::from([space::XXS, space::S]);
        let press = fact.source.as_ref().map(|source| match source {
            Source::File(at) => self.send(id, ScreenMessage::Show(Some(*at))),
            Source::Line(at, line) => self.send(id, ScreenMessage::Find(*at, *line)),
            Source::Queue => self.send(id, ScreenMessage::Act(Act::Back)),
            Source::Web(url) => Message::Reviews(id, ReviewsMessage::Open(url.clone())),
        });
        match press {
            Some(press) => button(line)
                .width(Length::Fill)
                .padding(edge)
                .style(style::list_row(false))
                .on_press(press)
                .into(),
            None => container(line).width(Length::Fill).padding(edge).into(),
        }
    }
}

/// The checks GitHub has for the newest commit, by how each ended.
fn on_github(pull: &Pull) -> Vec<Fact> {
    let fact = |state, said| Fact {
        name: "Checks",
        state,
        said,
        source: Some(Source::Web(format!("{}/checks", pull.url))),
    };
    let mut facts = Vec::new();
    for (wanted, state, words) in [
        (CheckState::Failed, State::Bad, "Failed"),
        (CheckState::Pending, State::Unknown, "not finished"),
        (
            CheckState::Unknown,
            State::Unknown,
            "skipped or ended with no verdict",
        ),
        (CheckState::Passed, State::Known, "Passed"),
    ] {
        let of_state = pull.checks.iter().filter(|check| check.state == wanted);
        let names: Vec<&str> = of_state.map(|check| check.name.as_str()).collect();
        if !names.is_empty() {
            facts.push(fact(state, format!("{words}: {}", names.join(", "))));
        }
    }
    let unread = pull.check_count.saturating_sub(pull.checks.len());
    if unread > 0 {
        let words = counted(unread, "more check was", "more checks were");
        facts.push(fact(State::Unknown, format!("{words} not read")));
    }
    if facts.is_empty() {
        let said = String::from("no check has reported on this commit");
        facts.push(fact(State::Unknown, said));
    }
    facts
}

fn ask(folder: &Path, base: String, head: &str, branch: bool) -> Local {
    let checks = branch.then(|| {
        let commits = local::commits(folder, &base, head)?;
        let files = local::files(folder, &base, head)?;
        Ok(checks::run(&files, &commits, &local::identity(folder)))
    });
    Local {
        behind: merge::behind(folder, &base, head),
        conflicts: merge::conflicts(folder, &base, head),
        checks,
        base,
    }
}
