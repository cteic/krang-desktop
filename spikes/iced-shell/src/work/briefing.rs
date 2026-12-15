//! What the dashboard shows, worked out from what `krang` printed. Nothing
//! here draws: the dashboard pane lays these out.

use std::path::Path;
use std::process::Command;

use super::{Issue, Readiness, listed, readiness};
use crate::chat::Agent;
use crate::shell::ledger::{Entry, Summary, Window};
use crate::shell::projects::{Project, Projects};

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

/// The date and hour on the wall, for the dashboard's first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub year: i64,
    /// From 1 to 12.
    pub month: usize,
    pub day: u64,
    /// From 0, a Monday, to 6.
    pub weekday: usize,
    pub hour: u64,
}

const DAY: u64 = 24 * 60 * 60;

/// Seconds since 1970 as a local date. `offset` is the seconds the local
/// time is ahead of UTC.
pub fn clock(seconds: u64, offset: i64) -> Clock {
    let local = seconds.saturating_add_signed(offset);
    let days = local / DAY;
    // Days to a date, counting eras of 400 years from 1 March of year 0.
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    Clock {
        year: i64::try_from(year).unwrap_or_default(),
        month: usize::try_from(month).unwrap_or(1),
        day: day_of_year - (153 * shifted_month + 2) / 5 + 1,
        // 1 January 1970 was a Thursday.
        weekday: usize::try_from((days + 3) % 7).unwrap_or_default(),
        hour: local % DAY / 3600,
    }
}

impl Clock {
    pub fn greeting(&self) -> &'static str {
        match self.hour {
            5..12 => "Good morning",
            12..18 => "Good afternoon",
            _ => "Good evening",
        }
    }

    /// The date in words, as in `Monday 2 March 2026`.
    pub fn date(&self) -> String {
        const DAYS: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let month = MONTHS[(self.month.max(1) - 1) % 12];
        format!(
            "{} {} {month} {}",
            DAYS[self.weekday % 7],
            self.day,
            self.year
        )
    }
}

/// What the chats did since local midnight.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Today {
    pub turns: u64,
    pub tokens: u64,
    /// The share of the tokens, from 0 to 1, that ran on a model on this
    /// machine. None when no tokens were counted.
    pub local: Option<f64>,
}

/// Sums the ledger's turns of today. The day starts at local midnight, not
/// 24 hours ago as the usage pane's first window does.
pub fn today(entries: &[Entry], now: u64, offset: i64) -> Today {
    let midnight = now - now.saturating_add_signed(offset) % DAY;
    let todays: Vec<Entry> = entries
        .iter()
        .filter(|entry| entry.at >= midnight)
        .cloned()
        .collect();
    let summary = Summary::of(&todays, Window::All, now);
    let tokens = summary.tokens();
    let local: u64 = summary
        .rows
        .iter()
        .filter(|row| row.agent.runs_locally())
        .map(|row| row.tokens())
        .sum();
    Today {
        turns: summary.rows.iter().map(|row| row.turns).sum(),
        tokens,
        // Token counts stay far below 2^52, where f64 stops being exact.
        local: (tokens > 0).then(|| local as f64 / tokens as f64),
    }
}

/// A count with commas between groups of three, as in 12,580.
pub fn count(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

impl Today {
    /// The dashboard's one line about today.
    pub fn line(&self) -> String {
        let turns = match self.turns {
            0 => return String::from("No chat turns yet today."),
            1 => String::from("1 chat turn"),
            turns => format!("{} chat turns", count(turns)),
        };
        let local = match self.local {
            Some(share) => format!(", {:.0}% on local models", share * 100.0),
            None => String::new(),
        };
        format!("{turns} and {} tokens today{local}.", count(self.tokens))
    }
}

/// Whether a tracker project belongs to a project folder of this name, by
/// the rule `listed` uses: `demo` holds `demo` and `demo-launch`.
fn holds(folder: &str, slug: &str) -> bool {
    slug == folder
        || slug
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('-'))
}

/// The folder of the project a tracker project belongs to, when the app
/// knows one: the longest name that matches.
pub fn folder_of<'a>(slug: &str, projects: &'a Projects) -> Option<&'a str> {
    let named = |project: &&Project| holds(&project.name(), slug);
    let best = projects
        .list
        .iter()
        .filter(named)
        .max_by_key(|project| project.name().len());
    best.map(|project| project.path.as_str())
}

/// A project on the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow<'a> {
    pub project: &'a Project,
    /// How many open issues it has. None while the issues are not known.
    pub open: Option<usize>,
}

/// The first few projects in the sidebar's order, favourites first, each
/// with its count of open issues.
pub fn project_rows<'a>(
    projects: &'a Projects,
    issues: Option<&[Issue]>,
    limit: usize,
) -> Vec<ProjectRow<'a>> {
    let ordered = projects.ordered().into_iter().take(limit);
    ordered
        .map(|project| ProjectRow {
            project,
            open: issues.map(|issues| listed(issues, Some(&project.name())).len()),
        })
        .collect()
}

/// What a chat in the window is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveState {
    Running,
    /// Its last turn failed.
    Failed,
    /// It asked the person something and waits for the answer.
    Waiting,
}

/// A chat in the window that the dashboard lists under "In progress". The
/// window fills these in: a pane cannot see the other panes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    /// The folder of the chat's project, when it has one.
    pub project: Option<String>,
    /// What the chat is about: its tab's or its pane's title.
    pub title: String,
    pub agent: Agent,
    pub state: LiveState,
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

    #[test]
    fn seconds_become_a_local_date_and_a_greeting() {
        // 2026-03-02 09:00 UTC, a Monday.
        let at = 1_772_442_000;
        let morning = clock(at, 0);
        assert_eq!(morning.date(), "Monday 2 March 2026");
        assert_eq!(morning.greeting(), "Good morning");
        // Ten hours behind, it is still Sunday evening.
        let behind = clock(at, -10 * 3600);
        assert_eq!(behind.date(), "Sunday 1 March 2026");
        assert_eq!(behind.greeting(), "Good evening");
        assert_eq!(clock(at, 5 * 3600).greeting(), "Good afternoon");
        assert_eq!(clock(0, 0).date(), "Thursday 1 January 1970");
        // A leap day, and the last day of a year.
        assert_eq!(clock(1_709_164_800, 0).date(), "Thursday 29 February 2024");
        assert_eq!(clock(1_767_225_599, 0).date(), "Wednesday 31 December 2025");
    }

    fn turn(at: u64, agent: Agent, tokens: u64) -> Entry {
        let usage = crate::chat::event::Usage {
            cost_usd: None,
            input_tokens: Some(tokens),
            output_tokens: Some(0),
        };
        Entry {
            at,
            agent,
            model: None,
            directory: None,
            usage,
        }
    }

    #[test]
    fn today_starts_at_local_midnight_and_counts_the_local_share() {
        let now = 1_772_442_000;
        let midnight = now - 9 * 3600;
        let entries = [
            turn(midnight - 1, Agent::Claude, 9000),
            turn(midnight, Agent::Claude, 1000),
            turn(now - 60, Agent::Local, 2500),
            turn(now - 30, Agent::Qwen, 500),
        ];
        let today = today(&entries, now, 0);
        assert_eq!((today.turns, today.tokens), (3, 4000));
        assert_eq!(today.local, Some(0.75));
        assert_eq!(
            today.line(),
            "3 chat turns and 4,000 tokens today, 75% on local models."
        );
        // Two hours ahead, midnight came two hours sooner.
        assert_eq!(super::today(&entries, now, 2 * 3600).turns, 4);
        let none = super::today(&[], now, 0);
        assert_eq!(none.local, None);
        assert_eq!(none.line(), "No chat turns yet today.");
        assert_eq!(count(1_234_567), "1,234,567");
    }

    #[test]
    fn projects_carry_their_open_issues_and_a_tracker_project_finds_its_folder() {
        let json = r#"{"list":[
            {"path":"/src/demo-api","favourite":false,"opened":5},
            {"path":"/src/tide-times","favourite":true,"opened":1},
            {"path":"/src/demo","favourite":false,"opened":9}]}"#;
        let projects: Projects = serde_json::from_str(json).unwrap_or_default();
        let issues = issues();
        let rows = |limit| -> Vec<(String, Option<usize>)> {
            let rows = project_rows(&projects, Some(&issues), limit);
            rows.iter()
                .map(|row| (row.project.name(), row.open))
                .collect()
        };
        // `demo` holds every `demo-api` issue too, as the work pane lists it.
        assert_eq!(
            rows(8),
            [
                (String::from("tide-times"), Some(2)),
                (String::from("demo"), Some(6)),
                (String::from("demo-api"), Some(6)),
            ]
        );
        assert_eq!(rows(1).len(), 1);
        assert_eq!(project_rows(&projects, None, 8)[0].open, None);
        assert_eq!(folder_of("demo-api", &projects), Some("/src/demo-api"));
        assert_eq!(
            folder_of("demo-api-launch", &projects),
            Some("/src/demo-api")
        );
        assert_eq!(folder_of("demo-web", &projects), Some("/src/demo"));
        assert_eq!(folder_of("other", &projects), None);
    }
}
