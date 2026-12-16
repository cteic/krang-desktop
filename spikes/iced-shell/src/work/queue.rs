//! The plan queue: issue ids in the order the person means to start them,
//! each with the agent they chose.
//!
//! Krang Work stays the tracker. This list holds no title, no status and
//! no estimate, only an id, an agent, a note and where a session started.
//! Nothing here starts an agent: the person presses Start on an item.
//!
//! The list is `plan-queue.json` in the state folder. It is written to a
//! temporary file and renamed, so a crash mid-write leaves the last good
//! list. A file that does not parse is moved aside, never written over.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Issue, Readiness, agents_where, readiness};
use crate::chat::Agent;

/// Where and when the person started a session on a queued issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Started {
    pub at: u64,
    /// The folder the session works in.
    pub path: String,
    /// The branch of its worktree. None when the folder is no repository.
    #[serde(default)]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub issue: String,
    pub agent: Agent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<Started>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    #[serde(default)]
    pub items: Vec<Item>,
}

/// Why an issue may not be queued, may not take an agent, or can no
/// longer be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Done or cancelled: the tracker no longer lists it as open.
    Closed,
    NotApproved,
    Blocked(Vec<String>),
    Claimed(String),
    InReview,
    /// A sensitive issue, and this agent's model does not run on this Mac.
    Sensitive(Agent),
    NotInstalled(Agent),
    AlreadyQueued,
}

impl Why {
    pub fn words(&self) -> String {
        match self {
            Why::Closed => String::from("it is done or cancelled"),
            Why::NotApproved => String::from("it is not approved"),
            Why::Blocked(by) => format!("it waits on {}", by.join(", ")),
            Why::Claimed(worker) => format!("{worker} is working on it"),
            Why::InReview => String::from("it is submitted and waits for your review"),
            Why::Sensitive(agent) => format!(
                "it is sensitive and {} does not run on this Mac",
                agent.label()
            ),
            Why::NotInstalled(agent) => format!("{} is not installed", agent.label()),
            Why::AlreadyQueued => String::from("it is already in the queue"),
        }
    }
}

/// Whether an issue may be queued: approved, open, not blocked, and not
/// already with a worker. `open` is the tracker's list of open issues.
pub fn may_queue(issue: &Issue, open: &[Issue]) -> Result<(), Why> {
    if matches!(issue.status.as_str(), "done" | "cancelled") {
        return Err(Why::Closed);
    }
    match readiness(issue, open) {
        Readiness::Ready => Ok(()),
        Readiness::NotApproved => Err(Why::NotApproved),
        Readiness::Blocked(by) => Err(Why::Blocked(by)),
        Readiness::Claimed(worker) => Err(Why::Claimed(worker)),
        Readiness::InReview => Err(Why::InReview),
    }
}

/// Whether an agent may be given an issue. A sensitive issue takes only
/// an agent whose model runs on this Mac, by the same rule as Start.
pub fn may_take(
    issue: &Issue,
    agent: Agent,
    available: &[Agent],
    runs_here: impl Fn(Agent) -> bool,
) -> Result<(), Why> {
    if !available.contains(&agent) {
        return Err(Why::NotInstalled(agent));
    }
    if agents_where(issue, available, runs_here).contains(&agent) {
        Ok(())
    } else {
        Err(Why::Sensitive(agent))
    }
}

/// What a queued item is now, against the tracker as last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Runnable,
    /// The person started a session on it from the queue.
    Started,
    /// No longer runnable, and why. The item stays in the list.
    Gone(Why),
}

impl Queue {
    pub fn position(&self, issue: &str) -> Option<usize> {
        self.items.iter().position(|item| item.issue == issue)
    }

    pub fn holds(&self, issue: &str) -> bool {
        self.position(issue).is_some()
    }

    /// Adds an issue at the end. An issue is in the list once.
    pub fn add(
        &mut self,
        issue: &Issue,
        agent: Agent,
        open: &[Issue],
        available: &[Agent],
        runs_here: impl Fn(Agent) -> bool,
    ) -> Result<(), Why> {
        if self.holds(&issue.id) {
            return Err(Why::AlreadyQueued);
        }
        may_queue(issue, open)?;
        may_take(issue, agent, available, runs_here)?;
        self.items.push(Item {
            issue: issue.id.clone(),
            agent,
            note: None,
            started: None,
        });
        Ok(())
    }

    /// Takes an issue out. Says whether it was there.
    pub fn remove(&mut self, issue: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.issue != issue);
        self.items.len() != before
    }

    /// Moves an item one place up or down. The first does not move up
    /// and the last does not move down.
    pub fn shift(&mut self, issue: &str, up: bool) -> bool {
        let Some(at) = self.position(issue) else {
            return false;
        };
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        match to.filter(|to| *to < self.items.len()) {
            Some(to) => {
                self.items.swap(at, to);
                true
            }
            None => false,
        }
    }

    /// Gives a queued issue to another agent, by the rule of [`may_take`].
    pub fn set_agent(
        &mut self,
        issue: &Issue,
        agent: Agent,
        available: &[Agent],
        runs_here: impl Fn(Agent) -> bool,
    ) -> Result<(), Why> {
        may_take(issue, agent, available, runs_here)?;
        if let Some(at) = self.position(&issue.id) {
            self.items[at].agent = agent;
        }
        Ok(())
    }

    /// A note of at most one line. An empty one clears it.
    pub fn set_note(&mut self, issue: &str, note: &str) {
        let line = note.lines().next().unwrap_or_default().trim();
        if let Some(at) = self.position(issue) {
            self.items[at].note = (!line.is_empty()).then(|| line.to_string());
        }
    }

    /// Records that the person started a session on a queued issue.
    pub fn mark_started(&mut self, issue: &str, started: Started) {
        if let Some(at) = self.position(issue) {
            self.items[at].started = Some(started);
        }
    }
}

/// What an item is now. An issue the open list does not hold is closed.
pub fn state(
    item: &Item,
    open: &[Issue],
    available: &[Agent],
    runs_here: impl Fn(Agent) -> bool,
) -> State {
    // A started item stays a started item when its issue closes: the
    // check-in says what became of it.
    if item.started.is_some() {
        return State::Started;
    }
    let Some(issue) = open.iter().find(|issue| issue.id == item.issue) else {
        return State::Gone(Why::Closed);
    };
    let checked =
        may_queue(issue, open).and_then(|()| may_take(issue, item.agent, available, runs_here));
    match checked {
        Ok(()) => State::Runnable,
        Err(why) => State::Gone(why),
    }
}

pub fn queue_file(dir: &Path) -> PathBuf {
    dir.join("plan-queue.json")
}

fn aside_file(dir: &Path) -> PathBuf {
    dir.join("plan-queue.unreadable.json")
}

/// The saved queue. A missing file is an empty queue. A file that does
/// not parse is an error, and the file is left where it is.
pub fn load(dir: &Path) -> Result<Queue, String> {
    let text = match std::fs::read_to_string(queue_file(dir)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Queue::default()),
        Err(error) => return Err(format!("plan-queue.json was not read: {error}")),
    };
    serde_json::from_str(&text).map_err(|error| format!("plan-queue.json does not parse: {error}"))
}

/// Writes the queue to a temporary file and renames it over the old one.
/// An old file that does not parse is first moved to
/// `plan-queue.unreadable.json`, so nothing a person might mend is lost.
pub fn save(dir: &Path, queue: &Queue) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if load(dir).is_err() {
        std::fs::rename(queue_file(dir), aside_file(dir))?;
    }
    let json = serde_json::to_vec_pretty(queue).map_err(std::io::Error::other)?;
    let temporary = dir.join("plan-queue.json.tmp");
    std::fs::write(&temporary, json)?;
    std::fs::rename(temporary, queue_file(dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::parse;

    const LISTING: &str = r#"[
      {"id":"DEMO-1","status":"todo","sensitivity":"normal","approved":true},
      {"id":"DEMO-2","status":"todo","sensitivity":"sensitive","approved":true},
      {"id":"DEMO-3","status":"in_progress","sensitivity":"normal","approved":true,"claimed_by":"codex"},
      {"id":"DEMO-4","status":"backlog","sensitivity":"normal","approved":false},
      {"id":"DEMO-5","status":"todo","sensitivity":"normal","approved":true,"blocked_by":["DEMO-3"]},
      {"id":"DEMO-6","status":"in_review","sensitivity":"normal","approved":true},
      {"id":"DEMO-7","status":"done","sensitivity":"normal","approved":true},
      {"id":"DEMO-8","status":"cancelled","sensitivity":"normal","approved":true},
      {"id":"DEMO-9","status":"todo","sensitivity":"normal","approved":true}
    ]"#;
    const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Qwen];

    fn issues() -> Vec<Issue> {
        parse(LISTING).unwrap_or_default()
    }

    fn local(agent: Agent) -> bool {
        agent == Agent::Qwen
    }

    fn add(queue: &mut Queue, issues: &[Issue], index: usize, agent: Agent) -> Result<(), Why> {
        queue.add(&issues[index], agent, issues, &AGENTS, local)
    }

    fn order(queue: &Queue) -> Vec<&str> {
        queue.items.iter().map(|item| item.issue.as_str()).collect()
    }

    #[test]
    fn only_an_approved_open_unblocked_issue_is_queued() {
        let (issues, mut queue) = (issues(), Queue::default());
        assert_eq!(add(&mut queue, &issues, 0, Agent::Claude), Ok(()));
        let refused = [
            (2, Why::Claimed("codex".into())),
            (3, Why::NotApproved),
            (4, Why::Blocked(vec!["DEMO-3".into()])),
            (5, Why::InReview),
            (6, Why::Closed),
            (7, Why::Closed),
        ];
        for (index, why) in refused {
            assert_eq!(add(&mut queue, &issues, index, Agent::Claude), Err(why));
        }
        assert_eq!(order(&queue), ["DEMO-1"]);
    }

    #[test]
    fn a_sensitive_issue_takes_only_an_agent_on_this_mac() {
        let (issues, mut queue) = (issues(), Queue::default());
        let hosted = add(&mut queue, &issues, 1, Agent::Claude);
        assert_eq!(hosted, Err(Why::Sensitive(Agent::Claude)));
        assert_eq!(add(&mut queue, &issues, 1, Agent::Qwen), Ok(()));
        // Changing the agent later follows the same rule.
        let changed = queue.set_agent(&issues[1], Agent::Codex, &AGENTS, local);
        assert_eq!(changed, Err(Why::Sensitive(Agent::Codex)));
        assert_eq!(queue.items[0].agent, Agent::Qwen);
        // An agent that is not installed is refused for any issue.
        let missing = add(&mut queue, &issues, 0, Agent::Gemini);
        assert_eq!(missing, Err(Why::NotInstalled(Agent::Gemini)));
        assert_eq!(add(&mut queue, &issues, 0, Agent::Claude), Ok(()));
        assert_eq!(
            queue.set_agent(&issues[0], Agent::Codex, &AGENTS, local),
            Ok(())
        );
        assert_eq!(queue.items[1].agent, Agent::Codex);
    }

    #[test]
    fn an_issue_is_queued_once_and_items_move_and_leave() {
        let (issues, mut queue) = (issues(), Queue::default());
        for index in [0, 1, 8] {
            assert_eq!(add(&mut queue, &issues, index, Agent::Qwen), Ok(()));
        }
        assert_eq!(
            add(&mut queue, &issues, 0, Agent::Claude),
            Err(Why::AlreadyQueued)
        );
        assert!(queue.shift("DEMO-9", true));
        assert_eq!(order(&queue), ["DEMO-1", "DEMO-9", "DEMO-2"]);
        assert!(queue.shift("DEMO-1", false));
        assert_eq!(order(&queue), ["DEMO-9", "DEMO-1", "DEMO-2"]);
        // The ends stay put, and so does an id that is not there.
        assert!(!queue.shift("DEMO-9", true));
        assert!(!queue.shift("DEMO-2", false));
        assert!(!queue.shift("DEMO-77", true));
        assert!(queue.remove("DEMO-1"));
        assert!(!queue.remove("DEMO-1"));
        assert_eq!(order(&queue), ["DEMO-9", "DEMO-2"]);
        queue.set_note("DEMO-9", "  after the demo \nsecond line");
        assert_eq!(queue.items[0].note.as_deref(), Some("after the demo"));
        queue.set_note("DEMO-9", " ");
        assert_eq!(queue.items[0].note, None);
    }

    #[test]
    fn an_item_that_stops_being_runnable_stays_and_says_why() {
        let (mut issues, mut queue) = (issues(), Queue::default());
        for index in [0, 1, 8] {
            assert_eq!(add(&mut queue, &issues, index, Agent::Qwen), Ok(()));
        }
        let state = |queue: &Queue, issues: &[Issue], at: usize| {
            state(&queue.items[at], issues, &AGENTS, local)
        };
        assert_eq!(state(&queue, &issues, 0), State::Runnable);
        issues[0].approved = false;
        assert_eq!(state(&queue, &issues, 0), State::Gone(Why::NotApproved));
        issues[0].approved = true;
        issues[0].blocked_by = vec![String::from("DEMO-3")];
        let blocked = State::Gone(Why::Blocked(vec!["DEMO-3".into()]));
        assert_eq!(state(&queue, &issues, 0), blocked);
        // The model moved off this Mac: the sensitive item may not go.
        let gone = super::state(&queue.items[1], &issues, &AGENTS, |_| false);
        assert_eq!(gone, State::Gone(Why::Sensitive(Agent::Qwen)));
        let gone = super::state(&queue.items[1], &issues, &[Agent::Claude], local);
        assert_eq!(gone, State::Gone(Why::NotInstalled(Agent::Qwen)));
        // Done: the open list no longer holds it.
        issues.remove(8);
        assert_eq!(state(&queue, &issues, 2), State::Gone(Why::Closed));
        assert_eq!(queue.items.len(), 3);
        // A started item is claimed by its worker, and that is expected.
        let started = Started {
            at: 5,
            path: "/Users/demo/wt".into(),
            branch: None,
        };
        queue.mark_started("DEMO-2", started);
        issues[1].claimed_by = Some(String::from("qwen-code"));
        assert_eq!(state(&queue, &issues, 1), State::Started);
        // It stays started when the issue closes.
        issues.remove(1);
        assert_eq!(state(&queue, &issues, 1), State::Started);
    }

    #[test]
    fn the_list_survives_a_round_trip_and_an_unreadable_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("krang-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), Ok(Queue::default()));
        let (issues, mut queue) = (issues(), Queue::default());
        assert_eq!(add(&mut queue, &issues, 0, Agent::Claude), Ok(()));
        queue.set_note("DEMO-1", "first");
        let started = Started {
            at: 9,
            path: "/Users/demo/wt".into(),
            branch: Some("fix/a".into()),
        };
        queue.mark_started("DEMO-1", started);
        assert!(save(&dir, &queue).is_ok());
        assert_eq!(load(&dir), Ok(queue.clone()));
        assert!(!dir.join("plan-queue.json.tmp").exists());
        // A half-written or hand-broken file is an error, and saving over
        // it keeps what was there.
        assert!(std::fs::write(queue_file(&dir), "{\"items\":[{\"iss").is_ok());
        assert!(load(&dir).is_err_and(|error| error.contains("does not parse")));
        assert!(save(&dir, &queue).is_ok());
        assert_eq!(load(&dir), Ok(queue));
        let kept = std::fs::read_to_string(aside_file(&dir)).unwrap_or_default();
        assert_eq!(kept, "{\"items\":[{\"iss");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
