//! The open issues sorted for a person who has to get through them: what
//! each one waits for, how long it has been left alone, and which of them
//! a filter keeps. Nothing here draws and nothing here writes.

use std::fmt;

use super::{Issue, Readiness, readiness};
use crate::shell::spend::day_of;

/// How many days without a change make an issue stale.
pub const STALE_DAYS: i64 = 30;

/// What an issue waits for, in the order the owner should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Submitted: the owner accepts or rejects it.
    Review,
    /// The owner has not approved it, so no agent may start on it.
    Approve,
    /// Approved, and waiting on issues that are still open.
    Blocked,
    /// An agent has claimed it.
    Claimed,
    /// Approved and free to start.
    Ready,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Review => "To review",
            Group::Approve => "To approve",
            Group::Blocked => "Blocked",
            Group::Claimed => "In progress",
            Group::Ready => "Ready to start",
        }
    }

    /// The command the owner runs about an issue in this group. The app
    /// shows it and never runs it.
    pub fn command(self, id: &str) -> Option<String> {
        match self {
            Group::Review => Some(format!("krang issue review {id} --accept")),
            Group::Approve => Some(format!("krang issue approve {id}")),
            Group::Blocked | Group::Claimed | Group::Ready => None,
        }
    }

    fn needs_you(self) -> bool {
        matches!(self, Group::Review | Group::Approve | Group::Blocked)
    }
}

/// Days since an issue changed, or since it was made when the tracker
/// gives no date of a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Age {
    pub days: i64,
    pub changed: bool,
}

impl Age {
    /// From the dates the tracker gave. None when it gave none that reads.
    fn of(issue: &Issue, today: i64) -> Option<Self> {
        let read = |date: &Option<String>| date.as_deref().and_then(day_number);
        let (day, changed) = match (read(&issue.updated_at), read(&issue.created_at)) {
            (Some(day), _) => (day, true),
            (None, Some(day)) => (day, false),
            (None, None) => return None,
        };
        Some(Self {
            days: (today - day).max(0),
            changed,
        })
    }

    pub fn is_stale(self) -> bool {
        self.days >= STALE_DAYS
    }

    pub fn words(self) -> String {
        let span = match self.days {
            days @ ..14 => format!("{days} days"),
            days @ 14..60 => format!("{} weeks", days / 7),
            days => format!("{} months", days / 30),
        };
        match self.changed {
            true => format!("no change for {span}"),
            false => format!("made {span} ago"),
        }
    }
}

/// The day count since 1970 of a date such as `2026-01-08` or a time that
/// starts with one. None for any other form.
fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let sound = parts.next().is_none() && (1..=12).contains(&month) && (1..=31).contains(&day);
    sound.then(|| day_of(year, month, day))
}

/// An open issue with what the list says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<'a> {
    pub issue: &'a Issue,
    pub group: Group,
    pub waits_on: Vec<String>,
    pub age: Option<Age>,
}

/// Every open issue, by group, then priority, then id. `today` is a day
/// count since 1970.
pub fn rows(issues: &[Issue], today: i64) -> Vec<Row<'_>> {
    let mut rows: Vec<Row> = issues
        .iter()
        .map(|issue| {
            let (group, waits_on) = match readiness(issue, issues) {
                Readiness::InReview => (Group::Review, Vec::new()),
                Readiness::NotApproved => (Group::Approve, Vec::new()),
                Readiness::Blocked(by) => (Group::Blocked, by),
                Readiness::Claimed(_) => (Group::Claimed, Vec::new()),
                Readiness::Ready => (Group::Ready, Vec::new()),
            };
            Row {
                issue,
                group,
                waits_on,
                age: Age::of(issue, today),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        let key = |row: &Row| (row.group, row.issue.priority);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.issue.id.cmp(&b.issue.id))
    });
    rows
}

/// Which issues the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    NeedsYou,
    InProgress,
    Ready,
    Stale,
    All,
}

impl Filter {
    pub const ALL: [Filter; 5] = [
        Filter::NeedsYou,
        Filter::InProgress,
        Filter::Ready,
        Filter::Stale,
        Filter::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::NeedsYou => "Needs you",
            Filter::InProgress => "In progress",
            Filter::Ready => "Ready",
            Filter::Stale => "Stale",
            Filter::All => "All",
        }
    }

    pub fn keeps(self, row: &Row) -> bool {
        match self {
            Filter::NeedsYou => row.group.needs_you(),
            Filter::InProgress => row.group == Group::Claimed,
            Filter::Ready => row.group == Group::Ready,
            Filter::Stale => row.age.is_some_and(Age::is_stale),
            Filter::All => true,
        }
    }

    /// What the list says when the filter keeps nothing.
    pub fn empty(self) -> &'static str {
        match self {
            Filter::NeedsYou => "Nothing waits on you.",
            Filter::InProgress => "No agent has an issue.",
            Filter::Ready => "Nothing is approved and free to start.",
            Filter::Stale => "Nothing has been left alone for 30 days.",
            Filter::All => "No open issues.",
        }
    }
}

/// Whether the tracker dates its issues, so "stale" can be answered.
pub fn dated(rows: &[Row]) -> bool {
    rows.iter().any(|row| row.age.is_some())
}

/// Puts the issues left alone longest first.
pub fn oldest_first(rows: &mut [Row]) {
    rows.sort_by_key(|row| std::cmp::Reverse(row.age.map(|age| age.days)));
}

/// The tracker's project the list is kept to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Every,
    Project(String),
    /// Issues that name no project.
    None,
}

impl Scope {
    pub fn keeps(&self, issue: &Issue) -> bool {
        match self {
            Scope::Every => true,
            Scope::Project(name) => issue.project.as_ref() == Some(name),
            Scope::None => issue.project.is_none(),
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Scope::Every => "Every project",
            Scope::Project(name) => name,
            Scope::None => "No project",
        })
    }
}

/// The scopes there are issues in, every project first, then by name.
pub fn scopes(issues: &[Issue]) -> Vec<Scope> {
    let mut names: Vec<&String> = issues
        .iter()
        .filter_map(|issue| issue.project.as_ref())
        .collect();
    names.sort();
    names.dedup();
    let mut scopes = vec![Scope::Every];
    scopes.extend(names.into_iter().cloned().map(Scope::Project));
    if issues.iter().any(|issue| issue.project.is_none()) {
        scopes.push(Scope::None);
    }
    scopes
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;

    const LISTING: &str = r#"[
      {"id":"DEMO-1","status":"todo","project":"demo-api","priority":"low","approved":true,
       "created_at":"2025-01-01T09:00:00.000Z","updated_at":"2026-03-01T09:00:00.000Z"},
      {"id":"DEMO-2","status":"todo","project":"demo-api","priority":"urgent","approved":true,
       "created_at":"2026-01-05T09:00:00+01:00"},
      {"id":"DEMO-3","status":"in_progress","project":"demo-api","approved":true,"claimed_by":"codex",
       "updated_at":"last week"},
      {"id":"DEMO-4","status":"backlog","project":"tide-times","approved":false,
       "updated_at":"2025-11-20T09:00:00.000Z"},
      {"id":"DEMO-5","status":"in_review","project":"demo-api","priority":"low","approved":true},
      {"id":"DEMO-6","status":"todo","priority":"high","approved":true,"blocked_by":["DEMO-3"]},
      {"id":"DEMO-7","status":"in_review","project":"demo-api","priority":"high","approved":true}
    ]"#;

    fn ids(rows: &[Row], filter: Filter) -> Vec<String> {
        let kept = rows.iter().filter(|row| filter.keeps(row));
        kept.map(|row| row.issue.id.clone()).collect()
    }

    #[test]
    fn what_needs_the_owner_is_review_then_approval_then_blocked() {
        let issues = parse(LISTING).unwrap_or_default();
        let rows = rows(&issues, day_of(2026, 3, 2));
        assert_eq!(
            ids(&rows, Filter::NeedsYou),
            ["DEMO-7", "DEMO-5", "DEMO-4", "DEMO-6"]
        );
        assert_eq!(ids(&rows, Filter::InProgress), ["DEMO-3"]);
        assert_eq!(ids(&rows, Filter::Ready), ["DEMO-2", "DEMO-1"]);
        assert_eq!(ids(&rows, Filter::All).len(), 7);
        assert_eq!(rows[3].waits_on, ["DEMO-3"]);
        let command = |at: usize| rows[at].group.command(&rows[at].issue.id);
        assert_eq!(
            command(0).as_deref(),
            Some("krang issue review DEMO-7 --accept")
        );
        assert_eq!(command(2).as_deref(), Some("krang issue approve DEMO-4"));
        assert_eq!(command(3), None);
    }

    #[test]
    fn an_issue_is_stale_only_on_a_date_the_tracker_gave() {
        let issues = parse(LISTING).unwrap_or_default();
        let mut all = rows(&issues, day_of(2026, 3, 2));
        assert!(dated(&all));
        oldest_first(&mut all);
        // DEMO-1 is old but changed yesterday. DEMO-3 has a date that does
        // not read, and DEMO-5 has none, so neither has an age.
        assert_eq!(ids(&all, Filter::Stale), ["DEMO-4", "DEMO-2"]);
        let words = |id: &str| {
            let row = all.iter().find(|row| row.issue.id == id);
            row.and_then(|row| row.age).map(Age::words)
        };
        assert_eq!(words("DEMO-4").as_deref(), Some("no change for 3 months"));
        assert_eq!(words("DEMO-2").as_deref(), Some("made 8 weeks ago"));
        assert_eq!((words("DEMO-3"), words("DEMO-5")), (None, None));
        // The day the limit is reached counts, and the day before does not.
        let on = |day| ids(&rows(&issues, day), Filter::Stale);
        assert!(on(day_of(2026, 2, 4)).contains(&String::from("DEMO-2")));
        assert!(!on(day_of(2026, 2, 3)).contains(&String::from("DEMO-2")));
        let bare = parse(r#"[{"id":"DEMO-1","status":"todo"}]"#).unwrap_or_default();
        assert!(!dated(&rows(&bare, day_of(2026, 3, 2))));
    }

    #[test]
    fn a_scope_keeps_one_project_or_the_issues_with_none() {
        let issues = parse(LISTING).unwrap_or_default();
        let names: Vec<String> = scopes(&issues).iter().map(Scope::to_string).collect();
        assert_eq!(
            names,
            ["Every project", "demo-api", "tide-times", "No project"]
        );
        let kept = |scope: &Scope| issues.iter().filter(|issue| scope.keeps(issue)).count();
        let counts: Vec<usize> = scopes(&issues).iter().map(kept).collect();
        assert_eq!(counts, [7, 5, 1, 1]);
    }
}
