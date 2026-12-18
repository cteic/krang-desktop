//! Pull requests, as this app reads them. The app asks the `gh` command
//! for one repository's open pull requests as JSON. `gh` holds the sign-in:
//! the app never sees a token. It reads only, and it asks only about the
//! repositories that [`repo`] lets through.

use serde::Deserialize;

pub mod checks;
pub mod commit;
pub mod diff;
pub mod feedback;
pub mod gh;
pub mod local;
pub mod marks;
pub mod merge;
pub mod noise;
pub mod outcome;
pub mod post;
pub mod propose;
pub mod push;
pub mod rabbit;
pub mod repo;
pub mod rules;
pub mod source;
pub mod words;
mod write;

/// The variable that names another program to run as `gh`.
pub const ENV_BIN: &str = "KRANG_GH_BIN";

/// How many characters of a thread's line are kept.
const EXCERPT_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    Pending,
    /// It was skipped, or it ended and gave no verdict. It did not pass.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
}

/// A review conversation on a line of the diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub resolved: bool,
    pub path: String,
    pub line: Option<u32>,
    /// On a removed line, so `line` is a number in the old file.
    pub old: bool,
    /// Who wrote the first comment. Empty when the account is gone.
    pub author: String,
    /// The first two lines of the first comment that hold words.
    pub excerpt: Vec<String>,
}

impl Thread {
    /// CodeRabbit, the automated reviewer, signs in as `coderabbitai`.
    pub fn from_coderabbit(&self) -> bool {
        self.author.starts_with("coderabbitai")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub author: String,
    /// When it was submitted, as GitHub writes it: `2026-03-02T09:00:00Z`.
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    pub number: u32,
    pub title: String,
    /// What its author wrote about it, as Markdown.
    pub body: String,
    /// Who opened it. Empty when the account is gone.
    pub author: String,
    pub url: String,
    pub draft: bool,
    /// The newest commits of the two branches, as GitHub knows them.
    pub head_commit: String,
    pub base_commit: String,
    pub files: usize,
    /// The branch it merges into.
    pub base: String,
    /// The branch it comes from.
    pub head: String,
    pub additions: u32,
    pub deletions: u32,
    pub conflicting: bool,
    /// Whether it merges with no conflict. None until GitHub has worked
    /// that out.
    pub mergeable: Option<bool>,
    /// GitHub says the head is behind its base.
    pub behind: bool,
    /// `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED`, when set.
    pub decision: Option<String>,
    pub updated: String,
    /// The date of the newest commit. GitHub gives no time of the push.
    pub committed: Option<String>,
    pub checks: Vec<Check>,
    /// How many checks GitHub has, which may be more than were read.
    pub check_count: usize,
    pub reviews: Vec<Review>,
    pub threads: Vec<Thread>,
    /// How many threads GitHub has, which may be more than were read.
    pub thread_count: usize,
}

/// One page of a repository's open pull requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// How many are open in all.
    pub total: usize,
    pub pulls: Vec<Pull>,
    /// The account `gh` is signed in as. Empty when GitHub did not say.
    pub viewer: String,
    /// Where the next page starts, when there is one.
    pub next: Option<String>,
}

#[derive(Deserialize)]
struct Reply {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<Problem>,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default)]
    viewer: Option<Login>,
    repository: Option<RawRepository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepository {
    pull_requests: RawPulls,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPulls {
    #[serde(default)]
    total_count: usize,
    page_info: PageInfo,
    #[serde(default)]
    nodes: Vec<RawPull>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    #[serde(default)]
    has_next_page: bool,
    #[serde(default)]
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    #[serde(default = "Vec::new")]
    nodes: Vec<T>,
    #[serde(default, rename = "totalCount")]
    total_count: usize,
}

impl<T> Default for Nodes<T> {
    fn default() -> Self {
        Nodes {
            nodes: Vec::new(),
            total_count: 0,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    number: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    author: Option<Login>,
    #[serde(default)]
    head_ref_oid: String,
    #[serde(default)]
    base_ref_oid: String,
    #[serde(default)]
    changed_files: usize,
    #[serde(default)]
    url: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    base_ref_name: String,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    merge_state_status: Option<String>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    commits: Nodes<RawCommitNode>,
    #[serde(default)]
    reviews: Nodes<RawReview>,
    #[serde(default)]
    review_threads: Nodes<RawThread>,
}

#[derive(Deserialize)]
struct RawCommitNode {
    commit: RawCommit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    #[serde(default)]
    committed_date: Option<String>,
    #[serde(default)]
    status_check_rollup: Option<RawRollup>,
}

#[derive(Deserialize)]
struct RawRollup {
    #[serde(default)]
    contexts: Nodes<RawCheck>,
}

/// A check run has a `name`, a `status` and a `conclusion`. A commit
/// status has a `context` and a `state`.
#[derive(Deserialize)]
struct RawCheck {
    name: Option<String>,
    context: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReview {
    author: Option<Login>,
    #[serde(default)]
    submitted_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThread {
    #[serde(default)]
    is_resolved: bool,
    #[serde(default)]
    path: String,
    #[serde(default)]
    line: Option<u32>,
    #[serde(default)]
    diff_side: Option<String>,
    #[serde(default)]
    comments: Nodes<RawComment>,
}

#[derive(Deserialize)]
struct RawComment {
    author: Option<Login>,
    #[serde(default)]
    body: String,
}

impl From<RawCheck> for Check {
    fn from(raw: RawCheck) -> Self {
        let state = match (raw.status.as_deref(), raw.conclusion.as_deref()) {
            // A commit status: it has no `status`, only a `state`.
            (None, None) => match raw.state.as_deref() {
                Some("SUCCESS") => CheckState::Passed,
                Some("FAILURE" | "ERROR") => CheckState::Failed,
                _ => CheckState::Pending,
            },
            (Some("COMPLETED"), Some("SUCCESS")) => CheckState::Passed,
            (Some("COMPLETED"), None | Some("NEUTRAL" | "SKIPPED" | "STALE")) => {
                CheckState::Unknown
            }
            (Some("COMPLETED"), _) => CheckState::Failed,
            _ => CheckState::Pending,
        };
        Check {
            name: raw.name.or(raw.context).unwrap_or_default(),
            state,
        }
    }
}

/// The first two lines of a comment that hold words, without Markdown
/// marks or pictures: the text font has no glyph for an emoji.
pub fn excerpt(body: &str) -> Vec<String> {
    let plain = |line: &str| -> String {
        let kept: String = line
            .chars()
            .filter(|c| (c.is_ascii() || c.is_alphanumeric()) && !matches!(c, '*' | '_' | '`'))
            .collect();
        let words: Vec<&str> = kept.split_whitespace().collect();
        let joined = words.join(" ");
        let joined = joined.trim_matches(|c| matches!(c, '|' | ' ' | '#' | '>'));
        joined.chars().take(EXCERPT_CHARS).collect()
    };
    let lines = body
        .lines()
        .filter(|line| !line.trim_start().starts_with('<'));
    let mut kept: Vec<String> = lines.map(plain).filter(|line| !line.is_empty()).collect();
    kept.truncate(2);
    kept
}

impl From<RawThread> for Thread {
    fn from(raw: RawThread) -> Self {
        let first = raw.comments.nodes.into_iter().next();
        let (author, body) = match first {
            Some(comment) => (
                comment
                    .author
                    .map(|author| author.login)
                    .unwrap_or_default(),
                comment.body,
            ),
            None => (String::new(), String::new()),
        };
        Thread {
            resolved: raw.is_resolved,
            path: raw.path,
            line: raw.line,
            old: raw.diff_side.as_deref() == Some("LEFT"),
            author,
            excerpt: excerpt(&body),
        }
    }
}

impl From<RawPull> for Pull {
    fn from(raw: RawPull) -> Self {
        let commit = raw.commits.nodes.into_iter().next().map(|node| node.commit);
        let (committed, rollup) = match commit {
            Some(commit) => (commit.committed_date, commit.status_check_rollup),
            None => (None, None),
        };
        let checks = rollup.map(|rollup| rollup.contexts).unwrap_or_default();
        let reviews = raw.reviews.nodes.into_iter().filter_map(|review| {
            Some(Review {
                author: review.author.map(|author| author.login).unwrap_or_default(),
                at: review.submitted_at?,
            })
        });
        Pull {
            number: raw.number,
            title: raw.title,
            body: raw.body,
            author: raw.author.map(|author| author.login).unwrap_or_default(),
            head_commit: raw.head_ref_oid,
            base_commit: raw.base_ref_oid,
            files: raw.changed_files,
            url: raw.url,
            draft: raw.is_draft,
            base: raw.base_ref_name,
            head: raw.head_ref_name,
            additions: raw.additions,
            deletions: raw.deletions,
            conflicting: raw.mergeable.as_deref() == Some("CONFLICTING"),
            mergeable: match raw.mergeable.as_deref() {
                Some("MERGEABLE") => Some(true),
                Some("CONFLICTING") => Some(false),
                _ => None,
            },
            behind: raw.merge_state_status.as_deref() == Some("BEHIND"),
            decision: raw.review_decision.filter(|decision| !decision.is_empty()),
            updated: raw.updated_at,
            committed,
            check_count: checks.total_count,
            checks: checks.nodes.into_iter().map(Check::from).collect(),
            reviews: reviews.collect(),
            thread_count: raw.review_threads.total_count,
            threads: raw
                .review_threads
                .nodes
                .into_iter()
                .map(Thread::from)
                .collect(),
        }
    }
}

/// Reads what `gh api graphql` printed for [`gh::QUERY`]. When GitHub
/// refuses, its own message is the error.
pub fn parse(output: &str) -> Result<Page, String> {
    let reply: Reply = serde_json::from_str(output).map_err(|_| {
        match output.lines().find(|line| !line.trim().is_empty()) {
            Some(line) => line.trim().to_string(),
            None => String::from("gh printed nothing"),
        }
    })?;
    let refused = reply
        .errors
        .into_iter()
        .next()
        .map(|problem| problem.message);
    let (viewer, repository) = match reply.data {
        Some(data) => (data.viewer, data.repository),
        None => (None, None),
    };
    let Some(repository) = repository else {
        return Err(refused.unwrap_or_else(|| String::from("GitHub sent no repository")));
    };
    let pulls = repository.pull_requests;
    Ok(Page {
        total: pulls.total_count,
        viewer: viewer.map(|viewer| viewer.login).unwrap_or_default(),
        next: pulls
            .page_info
            .end_cursor
            .filter(|_| pulls.page_info.has_next_page),
        pulls: pulls.nodes.into_iter().map(Pull::from).collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two made-up pull requests in the shape GitHub answers with.
    pub const PAGE: &str = r#"{"data":{"viewer":{"login":"demo-owner"},"repository":{"pullRequests":{
      "totalCount":7,"pageInfo":{"hasNextPage":true,"endCursor":"cursor-2"},
      "nodes":[
       {"number":41,"title":"Keep rows with a blank date","body":"Keeps the row.",
        "author":{"login":"demo-owner"},"headRefOid":"aaaa1111","baseRefOid":"bbbb2222","changedFiles":3,"url":"https://github.com/cteic/demo-api/pull/41",
        "isDraft":false,"baseRefName":"trunk","headRefName":"fix/blank-dates","additions":120,"deletions":14,
        "mergeable":"MERGEABLE","mergeStateStatus":"BEHIND","reviewDecision":"CHANGES_REQUESTED",
        "updatedAt":"2026-03-02T08:40:00Z",
        "commits":{"nodes":[{"commit":{"committedDate":"2026-03-02T08:30:00Z","statusCheckRollup":{"state":"FAILURE",
          "contexts":{"nodes":[
            {"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"FAILURE"},
            {"__typename":"CheckRun","name":"docs","status":"COMPLETED","conclusion":"SKIPPED"},
            {"__typename":"CheckRun","name":"unit tests","status":"IN_PROGRESS","conclusion":null},
            {"__typename":"StatusContext","context":"CodeRabbit","state":"SUCCESS"},
            {"__typename":"StatusContext","context":"deploy preview","state":"ERROR"}]}}}}]},
        "reviews":{"nodes":[{"author":{"login":"coderabbitai"},"state":"COMMENTED","submittedAt":"2026-03-01T17:00:00Z"},
                            {"author":null,"state":"PENDING","submittedAt":null}]},
        "reviewThreads":{"totalCount":3,"nodes":[
          {"isResolved":false,"isOutdated":false,"path":"src/import.rs","line":88,
           "comments":{"nodes":[{"author":{"login":"coderabbitai"},
             "body":"_⚠️ Potential issue_ | _🟠 Major_\n\n**A blank date still fails the range check.**\n\nMore words."}]}},
          {"isResolved":true,"isOutdated":true,"path":"src/import.rs","line":null,"diffSide":"LEFT",
           "comments":{"nodes":[{"author":{"login":"demo-reviewer"},"body":"Name this constant."}]}},
          {"isResolved":false,"isOutdated":false,"path":"README.md","line":12,"comments":{"nodes":[]}}]}},
       {"number":42,"title":"Count kept rows in the report","url":"https://github.com/cteic/demo-api/pull/42",
        "isDraft":true,"baseRefName":"fix/blank-dates","headRefName":"feat/import-report","additions":30,"deletions":2,
        "mergeable":"CONFLICTING","mergeStateStatus":"DIRTY","reviewDecision":null,"updatedAt":"2026-03-02T08:45:00Z",
        "commits":{"nodes":[{"commit":{"committedDate":"2026-03-02T08:44:00Z","statusCheckRollup":null}}]},
        "reviews":{"nodes":[]},"reviewThreads":{"totalCount":0,"nodes":[]}}
      ]}}}}"#;

    pub fn pulls() -> Vec<Pull> {
        parse(PAGE).map(|page| page.pulls).unwrap_or_default()
    }

    #[test]
    fn a_page_is_read_with_its_count_and_where_the_next_starts() {
        let page = parse(PAGE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((page.total, page.pulls.len()), (7, 2));
        assert_eq!(page.next.as_deref(), Some("cursor-2"));
        let first = &page.pulls[0];
        assert_eq!((first.number, first.draft), (41, false));
        assert_eq!(
            (first.base.as_str(), first.head.as_str()),
            ("trunk", "fix/blank-dates")
        );
        assert_eq!((first.additions, first.deletions), (120, 14));
        assert_eq!(
            (page.viewer.as_str(), first.author.as_str(), first.files),
            ("demo-owner", "demo-owner", 3)
        );
        assert_eq!(
            (first.head_commit.as_str(), first.base_commit.as_str()),
            ("aaaa1111", "bbbb2222")
        );
        assert_eq!(first.body, "Keeps the row.");
        assert!(first.threads[1].old && !first.threads[0].old);
        assert!(first.behind && !first.conflicting);
        assert_eq!(first.decision.as_deref(), Some("CHANGES_REQUESTED"));
        assert_eq!(first.committed.as_deref(), Some("2026-03-02T08:30:00Z"));
        // A review that was never submitted is not a review.
        assert_eq!(first.reviews.len(), 1);
        let second = &page.pulls[1];
        assert!(second.draft && second.conflicting && !second.behind);
        assert_eq!(second.decision, None);
        assert!(second.checks.is_empty() && second.threads.is_empty());
    }

    #[test]
    fn a_check_run_and_a_commit_status_each_read_as_passed_failed_or_pending() {
        let states: Vec<(String, CheckState)> = pulls()[0]
            .checks
            .iter()
            .map(|check| (check.name.clone(), check.state))
            .collect();
        let expected = [
            ("build", CheckState::Passed),
            ("lint", CheckState::Failed),
            // Skipped, so it did not run.
            ("docs", CheckState::Unknown),
            ("unit tests", CheckState::Pending),
            ("CodeRabbit", CheckState::Passed),
            ("deploy preview", CheckState::Failed),
        ];
        let expected: Vec<(String, CheckState)> = expected
            .iter()
            .map(|(name, state)| (name.to_string(), *state))
            .collect();
        assert_eq!(states, expected);
    }

    #[test]
    fn a_thread_keeps_who_began_it_where_and_its_first_words() {
        let threads = &pulls()[0].threads;
        assert_eq!(pulls()[0].thread_count, 3);
        assert!(threads[0].from_coderabbit() && !threads[0].resolved);
        assert_eq!(
            (threads[0].path.as_str(), threads[0].line),
            ("src/import.rs", Some(88))
        );
        assert_eq!(
            threads[0].excerpt,
            [
                "Potential issue | Major",
                "A blank date still fails the range check."
            ]
        );
        assert!(threads[1].resolved && !threads[1].from_coderabbit());
        assert_eq!(threads[1].line, None);
        // A thread whose comment could not be read still counts.
        assert_eq!(
            (threads[2].author.as_str(), threads[2].excerpt.len()),
            ("", 0)
        );
    }

    #[test]
    fn a_refusal_or_a_plain_line_is_the_error() {
        let refused = r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND",
          "message":"Could not resolve to a Repository with the name 'cteic/gone'."}]}"#;
        assert_eq!(
            parse(refused),
            Err("Could not resolve to a Repository with the name 'cteic/gone'.".into())
        );
        assert_eq!(
            parse("gh: not signed in\n"),
            Err("gh: not signed in".into())
        );
        assert_eq!(parse(""), Err("gh printed nothing".into()));
        assert_eq!(
            parse(r#"{"data":null}"#),
            Err("GitHub sent no repository".into())
        );
    }

    #[test]
    fn an_excerpt_drops_markup_pictures_and_long_tails() {
        assert_eq!(
            excerpt("<!-- note -->\n\n> **Use** `one` name\n"),
            ["Use one name"]
        );
        assert_eq!(excerpt(&"a".repeat(500))[0].len(), EXCERPT_CHARS);
        assert!(excerpt("\n \n").is_empty());
    }
}
