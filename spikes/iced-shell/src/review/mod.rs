//! Pull requests, as this app reads them. The app asks the `gh` command
//! for one repository's open pull requests as JSON. `gh` holds the sign-in:
//! the app never sees a token. It reads only, and it asks only about the
//! repositories that [`repo`] lets through.

use serde::Deserialize;

/// The variable that names another program to run as `gh`.
pub const ENV_BIN: &str = "KRANG_GH_BIN";

/// How many characters of a thread's line are kept.
const EXCERPT_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    Pending,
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
    pub url: String,
    pub draft: bool,
    /// The branch it merges into.
    pub base: String,
    /// The branch it comes from.
    pub head: String,
    pub additions: u32,
    pub deletions: u32,
    pub conflicting: bool,
    /// GitHub says the head is behind its base.
    pub behind: bool,
    /// `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED`, when set.
    pub decision: Option<String>,
    pub updated: String,
    /// The date of the newest commit. GitHub gives no time of the push.
    pub committed: Option<String>,
    pub checks: Vec<Check>,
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
            (Some("COMPLETED"), Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) => CheckState::Passed,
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
        let checks = rollup
            .map(|rollup| rollup.contexts.nodes)
            .unwrap_or_default();
        let reviews = raw.reviews.nodes.into_iter().filter_map(|review| {
            Some(Review {
                author: review.author.map(|author| author.login).unwrap_or_default(),
                at: review.submitted_at?,
            })
        });
        Pull {
            number: raw.number,
            title: raw.title,
            url: raw.url,
            draft: raw.is_draft,
            base: raw.base_ref_name,
            head: raw.head_ref_name,
            additions: raw.additions,
            deletions: raw.deletions,
            conflicting: raw.mergeable.as_deref() == Some("CONFLICTING"),
            behind: raw.merge_state_status.as_deref() == Some("BEHIND"),
            decision: raw.review_decision.filter(|decision| !decision.is_empty()),
            updated: raw.updated_at,
            committed,
            checks: checks.into_iter().map(Check::from).collect(),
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
    let Some(repository) = reply.data.and_then(|data| data.repository) else {
        return Err(refused.unwrap_or_else(|| String::from("GitHub sent no repository")));
    };
    let pulls = repository.pull_requests;
    Ok(Page {
        total: pulls.total_count,
        next: pulls
            .page_info
            .end_cursor
            .filter(|_| pulls.page_info.has_next_page),
        pulls: pulls.nodes.into_iter().map(Pull::from).collect(),
    })
}
