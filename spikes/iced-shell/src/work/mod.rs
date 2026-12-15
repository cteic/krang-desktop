//! Krang Work, the issue tracker, as this app reads it. The app asks the
//! `krang` command for the issues as JSON and never opens the store's
//! files. It reads only: approving an issue and accepting its result stay
//! with the owner, in `krang issue approve` and `krang issue review`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::chat::Agent;

pub mod briefing;

/// The variable that names another program to run as `krang`.
pub const ENV_BIN: &str = "KRANG_WORK_BIN";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Urgent,
    High,
    Medium,
    Low,
    None,
}

impl Priority {
    fn of(name: &str) -> Self {
        match name {
            "urgent" => Priority::Urgent,
            "high" => Priority::High,
            "medium" => Priority::Medium,
            "low" => Priority::Low,
            _ => Priority::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::Urgent => "urgent",
            Priority::High => "high",
            Priority::Medium => "medium",
            Priority::Low => "low",
            Priority::None => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub id: String,
    pub title: String,
    pub status: String,
    pub project: Option<String>,
    pub priority: Priority,
    /// A sensitive issue must not reach a hosted model.
    pub sensitive: bool,
    pub approved: bool,
    pub claimed_by: Option<String>,
    pub blocked_by: Vec<String>,
    pub criteria: Vec<String>,
    pub prs: Vec<String>,
    pub description: String,
    /// What a worker submitted to show the criteria are met.
    pub evidence: Vec<String>,
    pub handoff: Option<String>,
}

#[derive(Deserialize)]
struct RawLog {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    priority: Option<String>,
    #[serde(default)]
    sensitivity: Option<String>,
    #[serde(default)]
    approved: bool,
    #[serde(default)]
    claimed_by: Option<String>,
    #[serde(default)]
    blocked_by: Vec<String>,
    #[serde(default)]
    acceptance_criteria: Vec<String>,
    #[serde(default)]
    prs: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    log: Vec<RawLog>,
}

impl From<Raw> for Issue {
    fn from(raw: Raw) -> Self {
        let said = |kind: &str| -> Vec<String> {
            let of_kind = raw.log.iter().filter(|entry| entry.kind == kind);
            of_kind.map(|entry| entry.text.clone()).collect()
        };
        Issue {
            evidence: said("evidence"),
            handoff: said("handoff").pop(),
            id: raw.id,
            title: raw.title,
            status: raw.status,
            project: raw.project,
            priority: Priority::of(raw.priority.as_deref().unwrap_or_default()),
            // Anything not marked normal is treated as sensitive.
            sensitive: raw.sensitivity.as_deref() != Some("normal"),
            approved: raw.approved,
            claimed_by: raw.claimed_by,
            blocked_by: raw.blocked_by,
            criteria: raw.acceptance_criteria,
            prs: raw.prs,
            description: raw.description,
        }
    }
}

/// Reads what `krang issue ls --json` printed. The command prints a plain
/// line such as `not_found: no work directory` when it cannot answer, and
/// that line is the error.
pub fn parse(output: &str) -> Result<Vec<Issue>, String> {
    serde_json::from_str::<Vec<Raw>>(output)
        .map(|issues| issues.into_iter().map(Issue::from).collect())
        .map_err(
            |_| match output.lines().find(|line| !line.trim().is_empty()) {
                Some(line) => line.trim().to_string(),
                None => String::from("krang printed nothing"),
            },
        )
}

/// The `krang` program: the override, or the first match on the path.
pub fn program(overridden: Option<PathBuf>, path: &str) -> Option<PathBuf> {
    overridden.or_else(|| {
        path.split(':')
            .map(|dir| Path::new(dir).join("krang"))
            .find(|candidate| candidate.is_file())
    })
}

/// Asks `krang` for the open issues. It blocks, so call it off the
/// window's thread.
pub fn fetch(program: &Path) -> Result<Vec<Issue>, String> {
    let output = Command::new(program)
        .args(["issue", "ls", "--json", "--limit", "500"])
        .output()
        .map_err(|error| format!("start {}: {error}", program.display()))?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

/// Why an agent may or may not start on an issue now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// The owner has not approved it.
    NotApproved,
    /// Issues it waits on that are still open.
    Blocked(Vec<String>),
    Claimed(String),
    /// Submitted, and waiting for the owner to accept or reject.
    InReview,
}

/// An issue the list does not hold is closed, so it blocks nothing.
pub fn readiness(issue: &Issue, open: &[Issue]) -> Readiness {
    if issue.status == "in_review" {
        return Readiness::InReview;
    }
    if let Some(worker) = &issue.claimed_by {
        return Readiness::Claimed(worker.clone());
    }
    if !issue.approved {
        return Readiness::NotApproved;
    }
    let is_open = |id: &&String| open.iter().any(|other| other.id == **id);
    let waiting: Vec<String> = issue.blocked_by.iter().filter(is_open).cloned().collect();
    if waiting.is_empty() {
        Readiness::Ready
    } else {
        Readiness::Blocked(waiting)
    }
}

/// The headings the pane lists issues under, in order.
pub const SECTIONS: [&str; 4] = ["In progress", "In review", "Ready to start", "Waiting"];

/// Which heading an issue goes under.
pub fn section(issue: &Issue, open: &[Issue]) -> usize {
    match readiness(issue, open) {
        Readiness::InReview => 1,
        Readiness::Claimed(_) => 0,
        Readiness::Ready => 2,
        Readiness::NotApproved | Readiness::Blocked(_) => 3,
    }
}

/// The issues of one project, or all of them, by heading and then by
/// priority. `folder` is a project folder's name such as `tonnta`: it
/// matches the tracker's `tonnta` and `tonnta-expo-launch`.
pub fn listed<'a>(issues: &'a [Issue], folder: Option<&str>) -> Vec<(usize, &'a Issue)> {
    let belongs = |issue: &&Issue| match (folder, issue.project.as_deref()) {
        (None, _) => true,
        (Some(folder), Some(slug)) => {
            slug == folder
                || slug
                    .strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('-'))
        }
        (Some(_), None) => false,
    };
    let mut rows: Vec<(usize, &Issue)> = issues
        .iter()
        .filter(belongs)
        .map(|issue| (section(issue, issues), issue))
        .collect();
    rows.sort_by(|a, b| (a.0, a.1.priority, &a.1.id).cmp(&(b.0, b.1.priority, &b.1.id)));
    rows
}

/// The agents that may be given an issue. A sensitive issue goes only to
/// an agent whose model runs on this machine, whatever else is installed.
/// Each agent's endpoint is read from its settings as they are now.
pub fn agents_for(issue: &Issue, available: &[Agent]) -> Vec<Agent> {
    let endpoints = crate::chat::harness::Endpoints::read();
    agents_where(issue, available, |agent| {
        crate::chat::harness::runs_here(agent, &endpoints)
    })
}

/// [`agents_for`] with the answer to "does this agent's model run on this
/// machine" passed in.
pub fn agents_where(
    issue: &Issue,
    available: &[Agent],
    runs_here: impl Fn(Agent) -> bool,
) -> Vec<Agent> {
    let allowed = |agent: &Agent| !issue.sensitive || runs_here(*agent);
    available.iter().copied().filter(allowed).collect()
}

/// The first message of a session on an issue. The app puts it in the
/// chat's message box and the person sends it, so nothing starts unseen.
pub fn brief(issue: &Issue, agent: Agent) -> String {
    let mut text = format!("Work on Krang Work issue {}: {}\n", issue.id, issue.title);
    if !issue.description.trim().is_empty() {
        text.push_str(&format!("\n{}\n", issue.description.trim()));
    }
    if !issue.criteria.is_empty() {
        text.push_str("\nAcceptance criteria:\n");
        for criterion in &issue.criteria {
            text.push_str(&format!("- {criterion}\n"));
        }
    }
    text.push_str(&format!(
        "\nRules:\n\
         1. Claim the issue first, as actor \"{actor}\", with the krang-work tool issue_claim. If the claim is refused, stop and say why.\n\
         2. Work on a new branch in its own git worktree. Never discard or overwrite work that is already there.\n\
         3. When the criteria are met, add evidence with issue_update and set the status to in_review.\n\
         4. Do not approve the issue or mark it done. Only the owner does that.\n",
        actor = agent.actor()
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"[
      {"id":"DEMO-1","title":"Fix blank dates","status":"todo","project":"demo-api",
       "priority":"high","sensitivity":"normal","approved":true,"blocked_by":["DEMO-9"],
       "acceptance_criteria":["A row with a blank date is kept"],"description":"Rows are dropped.",
       "log":[{"kind":"comment","text":"a note"}]},
      {"id":"DEMO-2","title":"Payroll export","status":"todo","project":"demo-api-launch",
       "priority":"urgent","approved":true,"blocked_by":["DEMO-3"]},
      {"id":"DEMO-3","title":"Schema","status":"in_progress","project":"demo-api",
       "priority":"low","sensitivity":"normal","approved":true,"claimed_by":"codex"},
      {"id":"DEMO-4","title":"Idea","status":"backlog","project":"demo-apiary",
       "sensitivity":"normal","approved":false},
      {"id":"DEMO-5","title":"Docs","status":"in_review","project":"demo-api",
       "sensitivity":"normal","approved":true,"claimed_by":"claude-code","prs":["https://example.org/pr/1"],
       "log":[{"kind":"evidence","text":"cargo test: 12 passed"},{"kind":"handoff","text":"Review the wording."}]}
    ]"#;

    fn issues() -> Vec<Issue> {
        parse(LISTING).unwrap_or_default()
    }

    #[test]
    fn a_listing_is_read_and_a_plain_line_is_the_error() {
        let issues = issues();
        assert_eq!(issues.len(), 5);
        assert_eq!(issues[0].priority, Priority::High);
        assert_eq!(issues[4].evidence, ["cargo test: 12 passed"]);
        assert_eq!(issues[4].handoff.as_deref(), Some("Review the wording."));
        // No sensitivity given is treated as sensitive.
        assert!(issues[1].sensitive);
        assert!(!issues[0].sensitive);
        assert_eq!(
            parse("not_found: no work directory at /x; run krang work init\n"),
            Err("not_found: no work directory at /x; run krang work init".into())
        );
        assert_eq!(parse(""), Err("krang printed nothing".into()));
    }

    #[test]
    fn only_an_approved_unclaimed_unblocked_issue_is_ready() {
        let issues = issues();
        let state = |index: usize| readiness(&issues[index], &issues);
        // DEMO-9 is not in the listing, so it is closed and blocks nothing.
        assert_eq!(state(0), Readiness::Ready);
        assert_eq!(state(1), Readiness::Blocked(vec!["DEMO-3".into()]));
        assert_eq!(state(2), Readiness::Claimed("codex".into()));
        assert_eq!(state(3), Readiness::NotApproved);
        assert_eq!(state(4), Readiness::InReview);
    }

    #[test]
    fn a_project_lists_its_own_issues_by_heading_then_priority() {
        let issues = issues();
        let ids = |folder: Option<&str>| -> Vec<(usize, &str)> {
            let rows = listed(&issues, folder);
            rows.into_iter()
                .map(|(heading, issue)| (heading, issue.id.as_str()))
                .collect()
        };
        // `demo-apiary` is another project, `demo-api-launch` is this one.
        assert_eq!(
            ids(Some("demo-api")),
            [(0, "DEMO-3"), (1, "DEMO-5"), (2, "DEMO-1"), (3, "DEMO-2")]
        );
        assert_eq!(ids(None).len(), 5);
        assert_eq!(ids(Some("other")), []);
    }

    #[test]
    fn a_sensitive_issue_is_offered_only_agents_that_run_on_this_machine() {
        let issues = issues();
        let installed = [
            Agent::Claude,
            Agent::Codex,
            Agent::Antigravity,
            Agent::Local,
        ];
        assert_eq!(agents_for(&issues[0], &installed), installed);
        assert_eq!(agents_for(&issues[1], &installed), [Agent::Local]);
        assert_eq!(agents_for(&issues[1], &[Agent::Claude, Agent::Codex]), []);
    }

    #[test]
    fn an_agent_is_local_by_its_endpoint_now_and_not_by_its_name() {
        let issues = issues();
        let installed = [Agent::Claude, Agent::Qwen, Agent::OpenCode, Agent::Local];
        // OpenCode is set up on a local model, Qwen Code on a hosted one.
        let local = |agent: Agent| matches!(agent, Agent::OpenCode | Agent::Local);
        assert_eq!(
            agents_where(&issues[1], &installed, local),
            [Agent::OpenCode, Agent::Local]
        );
        // An issue that is not sensitive never asks.
        assert_eq!(agents_where(&issues[0], &installed, |_| false), installed);
        assert_eq!(agents_where(&issues[1], &installed, |_| false), []);
    }

    #[test]
    fn the_brief_names_the_issue_the_criteria_the_actor_and_the_owner_only_steps() {
        let issues = issues();
        let brief = brief(&issues[0], Agent::Codex);
        assert!(brief.starts_with("Work on Krang Work issue DEMO-1: Fix blank dates\n"));
        assert!(brief.contains("Rows are dropped."));
        assert!(brief.contains("- A row with a blank date is kept"));
        assert!(brief.contains("as actor \"codex\""));
        assert!(brief.contains("Do not approve the issue or mark it done."));
        assert!(!super::brief(&issues[3], Agent::Claude).contains("Acceptance criteria"));
    }
}
