//! What the dashboard shows, worked out from what `krang` printed. Nothing
//! here draws: the dashboard pane lays these out.

use std::path::Path;
use std::process::Command;

use super::{Issue, Readiness, readiness};

/// Stands in for the title of a sensitive issue.
pub const HIDDEN: &str = "Title hidden";

/// An issue's title as the dashboard shows it. A dashboard is the screen
/// most likely to be seen by someone else, so a sensitive title is shown
/// only when the person asked for it.
pub fn title(issue: &Issue, reveal: bool) -> &str {
    if issue.sensitive && !reveal {
        HIDDEN
    } else {
        &issue.title
    }
}

/// Asks `krang` for the daily briefing. It blocks, so call it off the
/// window's thread. The command prints text and has no JSON form.
pub fn fetch(program: &Path) -> Result<String, String> {
    let output = Command::new(program)
        .arg("briefing")
        .output()
        .map_err(|error| format!("start {}: {error}", program.display()))?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() && !said.trim().is_empty() {
        return Ok(said);
    }
    let complaint = String::from_utf8_lossy(&output.stderr).into_owned() + &said;
    Err(
        match complaint.lines().find(|line| !line.trim().is_empty()) {
            Some(line) => line.trim().to_string(),
            None => String::from("krang briefing printed nothing"),
        },
    )
}

fn names(line: &str, id: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '-';
    line.match_indices(id)
        .any(|(at, _)| !line[..at].ends_with(inside) && !line[at + id.len()..].starts_with(inside))
}

/// The briefing with every line that names a sensitive issue, by its id or
/// by its title, cut down to the id. The briefing lists issues too, and
/// without this it would show the titles the lists below it hide.
pub fn redact(briefing: &str, issues: &[Issue]) -> String {
    let sensitive: Vec<&Issue> = issues.iter().filter(|issue| issue.sensitive).collect();
    let mut out = String::new();
    for line in briefing.lines() {
        let lower = line.to_lowercase();
        let named = sensitive.iter().find(|issue| {
            let title = issue.title.trim().to_lowercase();
            names(line, &issue.id) || (!title.is_empty() && lower.contains(&title))
        });
        match named {
            Some(issue) => {
                let indent = line.len() - line.trim_start().len();
                out.push_str(&line[..indent]);
                out.push_str(&format!(
                    "{}  {} (sensitive)",
                    issue.id,
                    HIDDEN.to_lowercase()
                ));
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// Whether a line is one of the briefing's own headings: it starts at the
/// margin with a word in capitals, such as `WAITING ON YOU, in review (3)`.
fn heading(line: &str) -> bool {
    let capitals = |word: &str| {
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase())
    };
    let mut words = line.split_whitespace();
    let first = words.next().is_some_and(capitals);
    let second = words
        .next()
        .is_none_or(|word| capitals(word) || !word.chars().any(char::is_alphabetic));
    first && second && !line.starts_with(char::is_whitespace)
}

/// The briefing as Markdown. `krang briefing` prints headings in capitals
/// with indented rows under them, and Markdown from the person's own notes
/// in between. A heading becomes a strong line and each row under it a list
/// item, so the rows do not run together into one paragraph. Everything
/// else passes through as it is.
pub fn prepare(briefing: &str) -> String {
    let mut out = String::new();
    // True from a heading until the first line of the person's own notes.
    let mut rows = false;
    let mut fenced = false;
    for line in briefing.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let indented = line.starts_with("  ") && !line.trim().is_empty();
        if !fenced && line.trim().is_empty() && out.ends_with("\n\n") {
            continue;
        }
        if fenced {
            out.push_str(line);
        } else if heading(line) {
            rows = true;
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(&format!("**{}**\n", line.trim()));
        } else if rows && indented {
            let words: Vec<&str> = line.split_whitespace().collect();
            out.push_str(&format!("- {}", words.join(" ")));
        } else {
            rows = rows && line.trim().is_empty();
            out.push_str(line);
        }
        out.push('\n');
    }
    out.trim().to_string()
}

/// What the owner is asked to do about an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Submitted: accept or reject it.
    Review,
    /// Not approved yet, so no agent may start on it.
    Approve,
    /// Approved, and waiting on these open issues.
    Blocked(Vec<String>),
}

impl Ask {
    /// The headings the dashboard lists these under, in order.
    pub const HEADINGS: [&'static str; 3] = ["To review", "To approve", "Blocked"];

    pub fn heading(&self) -> usize {
        match self {
            Ask::Review => 0,
            Ask::Approve => 1,
            Ask::Blocked(_) => 2,
        }
    }

    /// What to show beside the issue: the command the owner runs, or what
    /// the issue waits on. The app never runs these commands.
    pub fn note(&self, id: &str) -> String {
        match self {
            Ask::Review => format!("krang issue review {id} --accept"),
            Ask::Approve => format!("krang issue approve {id}"),
            Ask::Blocked(by) => format!("waits on {}", by.join(", ")),
        }
    }

    /// Whether the note is a command to type.
    pub fn is_command(&self) -> bool {
        !matches!(self, Ask::Blocked(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need<'a> {
    pub issue: &'a Issue,
    pub ask: Ask,
}

/// The issues that wait on the owner: to review, then to approve, then
/// blocked, each by priority.
pub fn needs_you(issues: &[Issue]) -> Vec<Need<'_>> {
    let mut needs: Vec<Need> = issues
        .iter()
        .filter_map(|issue| {
            let ask = match readiness(issue, issues) {
                Readiness::InReview => Ask::Review,
                Readiness::NotApproved => Ask::Approve,
                Readiness::Blocked(by) => Ask::Blocked(by),
                Readiness::Ready | Readiness::Claimed(_) => return None,
            };
            Some(Need { issue, ask })
        })
        .collect();
    needs.sort_by(|a, b| {
        let key = |need: &Need| (need.ask.heading(), need.issue.priority);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.issue.id.cmp(&b.issue.id))
    });
    needs
}

/// The issues an agent has claimed, with who has each, by worker and then
/// by priority.
pub fn in_progress(issues: &[Issue]) -> Vec<(String, &Issue)> {
    let mut claimed: Vec<(String, &Issue)> = issues
        .iter()
        .filter_map(|issue| match readiness(issue, issues) {
            Readiness::Claimed(worker) => Some((worker, issue)),
            _ => None,
        })
        .collect();
    claimed.sort_by(|a, b| (&a.0, a.1.priority, &a.1.id).cmp(&(&b.0, b.1.priority, &b.1.id)));
    claimed
}

/// The first few issues an agent may start on now, by priority.
pub fn ready(issues: &[Issue], limit: usize) -> Vec<&Issue> {
    let mut ready: Vec<&Issue> = issues
        .iter()
        .filter(|issue| readiness(issue, issues) == Readiness::Ready)
        .collect();
    ready.sort_by(|a, b| (a.priority, &a.id).cmp(&(b.priority, &b.id)));
    ready.truncate(limit);
    ready
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;

    const LISTING: &str = r#"[
      {"id":"DEMO-1","title":"Fix blank dates","status":"todo","project":"demo-api",
       "priority":"low","sensitivity":"normal","approved":true},
      {"id":"DEMO-2","title":"Payroll export","status":"todo","project":"demo-api",
       "priority":"urgent","sensitivity":"sensitive","approved":true},
      {"id":"DEMO-3","title":"Schema","status":"in_progress","project":"demo-api",
       "priority":"low","sensitivity":"normal","approved":true,"claimed_by":"codex"},
      {"id":"DEMO-4","title":"Idea","status":"backlog","project":"tide-times",
       "sensitivity":"normal","approved":false},
      {"id":"DEMO-5","title":"Docs","status":"in_review","project":"demo-api",
       "sensitivity":"normal","approved":true,"claimed_by":"claude-code"},
      {"id":"DEMO-6","title":"Retry","status":"todo","project":"demo-api",
       "priority":"high","sensitivity":"normal","approved":true,"blocked_by":["DEMO-3"]},
      {"id":"DEMO-7","title":"Salary letter","status":"in_review","project":"demo-api",
       "priority":"high","approved":true,"claimed_by":"local"},
      {"id":"DEMO-8","title":"Tide chart","status":"in_progress","project":"tide-times",
       "priority":"high","sensitivity":"normal","approved":true,"claimed_by":"codex"}
    ]"#;

    fn issues() -> Vec<Issue> {
        parse(LISTING).unwrap_or_default()
    }

    #[test]
    fn a_sensitive_title_is_hidden_until_asked_for() {
        let issues = issues();
        assert_eq!(title(&issues[0], false), "Fix blank dates");
        assert_eq!(title(&issues[1], false), HIDDEN);
        assert_eq!(title(&issues[1], true), "Payroll export");
        // Every list the dashboard draws goes through `title`.
        for issue in issues.iter().filter(|issue| issue.sensitive) {
            assert!(!title(issue, false).contains(&issue.title));
        }
    }

    #[test]
    fn the_briefing_never_names_a_sensitive_title() {
        let briefing = "WAITING ON YOU, in review (2)\n  DEMO-5  Docs  @claude-code\n  \
                        DEMO-7  Salary letter  @local\n\nFinish the payroll export first.\n\
                        DEMO-20 and XDEMO-2 are not DEMO-2.\n";
        let hidden = redact(briefing, &issues());
        assert!(!hidden.to_lowercase().contains("salary letter"));
        assert!(!hidden.to_lowercase().contains("payroll export"));
        assert!(hidden.contains("  DEMO-7  title hidden (sensitive)\n"));
        assert!(hidden.contains("DEMO-2  title hidden (sensitive)\n"));
        assert!(hidden.contains("  DEMO-5  Docs  @claude-code\n"));
        // An id inside a longer id is another issue.
        assert!(names("DEMO-2: go", "DEMO-2"));
        assert!(!names("DEMO-20 and XDEMO-2", "DEMO-2"));
        assert_eq!(redact("Nothing here.\n", &issues()), "Nothing here.\n");
    }

    #[test]
    fn capital_headings_and_their_rows_become_markdown() {
        let plain = "DEMO BRIEF\n\nTOP PRIORITIES\n  LAST CHANGED 3 DAYS AGO.\n\n# Today\n\n\
                     1. Ship it.\n   Then rest.\n\nAPI keys rotate.\n\n\
                     WAITING ON YOU, in review (1)\n  DEMO-5  Docs  @claude-code\n";
        assert_eq!(
            prepare(plain),
            "**DEMO BRIEF**\n\n**TOP PRIORITIES**\n\n- LAST CHANGED 3 DAYS AGO.\n\n# Today\n\n\
             1. Ship it.\n   Then rest.\n\nAPI keys rotate.\n\n\
             **WAITING ON YOU, in review (1)**\n\n- DEMO-5 Docs @claude-code"
        );
        // Markdown alone passes through, and so does a code block.
        let notes = "Two things.\n\n- one\n  more\n\n```\nRUN THIS\n  now\n```";
        assert_eq!(prepare(notes), notes);
    }

    #[test]
    fn what_waits_on_the_owner_is_review_then_approval_then_blocked() {
        let issues = issues();
        let needs = needs_you(&issues);
        let rows: Vec<(&str, usize)> = needs
            .iter()
            .map(|need| (need.issue.id.as_str(), need.ask.heading()))
            .collect();
        assert_eq!(
            rows,
            [("DEMO-7", 0), ("DEMO-5", 0), ("DEMO-4", 1), ("DEMO-6", 2)]
        );
        assert_eq!(
            needs[0].ask.note("DEMO-7"),
            "krang issue review DEMO-7 --accept"
        );
        assert_eq!(needs[2].ask.note("DEMO-4"), "krang issue approve DEMO-4");
        assert_eq!(needs[3].ask.note("DEMO-6"), "waits on DEMO-3");
        assert!(needs[0].ask.is_command() && !needs[3].ask.is_command());
    }

    #[test]
    fn claimed_issues_are_listed_by_worker_and_ready_ones_by_priority() {
        let issues = issues();
        let claimed = in_progress(&issues);
        let claimed: Vec<(&str, &str)> = claimed
            .iter()
            .map(|(worker, issue)| (worker.as_str(), issue.id.as_str()))
            .collect();
        assert_eq!(claimed, [("codex", "DEMO-8"), ("codex", "DEMO-3")]);
        let ids = |limit| -> Vec<&str> {
            let ready = ready(&issues, limit);
            ready.into_iter().map(|issue| issue.id.as_str()).collect()
        };
        assert_eq!(ids(5), ["DEMO-2", "DEMO-1"]);
        assert_eq!(ids(1), ["DEMO-2"]);
    }
}
