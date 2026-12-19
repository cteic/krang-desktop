//! Running `gh`. One request reads one page of one repository's open pull
//! requests, with a time limit. Every request is a GraphQL query: nothing
//! here can change anything on GitHub.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::repo::Repo;
use super::{Pull, parse};

/// How long one request may take.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// How many pages of [`QUERY`] are read for one repository: 400 pull
/// requests. The pane says so when there are more.
pub const MAX_PAGES: usize = 10;

/// One page of a repository's open pull requests, oldest first. Review
/// threads are asked for here because `gh pr list --json` does not say
/// which are resolved.
pub const QUERY: &str = "query($owner: String!, $name: String!, $after: String) {
  viewer { login }
  repository(owner: $owner, name: $name) {
    pullRequests(states: OPEN, first: 40, after: $after, orderBy: {field: CREATED_AT, direction: ASC}) {
      totalCount
      pageInfo { hasNextPage endCursor }
      nodes {
        number title body url isDraft baseRefName headRefName additions deletions
        author { login } headRefOid baseRefOid changedFiles
        mergeable mergeStateStatus reviewDecision updatedAt
        commits(last: 1) { nodes { commit { committedDate statusCheckRollup { contexts(first: 50) { totalCount nodes {
          __typename
          ... on CheckRun { name status conclusion }
          ... on StatusContext { context state }
        } } } } } }
        reviews(last: 20) { nodes { author { login } submittedAt } }
        reviewThreads(first: 50) { totalCount nodes { isResolved path line diffSide
          comments(first: 1) { nodes { author { login } body } } } }
      }
    }
  }
}";

/// The `gh` program: the override, or the first match on the path.
pub fn program(overridden: Option<PathBuf>, path: &str) -> Option<PathBuf> {
    overridden.or_else(|| {
        path.split(':')
            .map(|dir| Path::new(dir).join("gh"))
            .find(|candidate| candidate.is_file())
    })
}

/// What `gh` is given for one page. Each value goes in with `-f`, which
/// sends it as text: `-F` would read a value that starts with `@` as a
/// file name.
pub fn arguments(repo: &Repo, after: Option<&str>) -> Vec<String> {
    let mut arguments = vec![String::from("api"), String::from("graphql")];
    let mut field = |name: &str, value: &str| {
        arguments.push(String::from("-f"));
        arguments.push(format!("{name}={value}"));
    };
    field("query", QUERY);
    field("owner", &repo.owner);
    field("name", &repo.name);
    if let Some(after) = after {
        field("after", after);
    }
    arguments
}

/// A repository's open pull requests, as far as they were read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub pulls: Vec<Pull>,
    /// How many are open in all, which is more than `pulls` when the read
    /// stopped at [`MAX_PAGES`].
    pub total: usize,
    /// The account `gh` is signed in as.
    pub viewer: String,
}

/// What one run of `gh` left behind.
pub(super) struct Printed {
    pub ok: bool,
    pub out: String,
    /// The first line it wrote on standard error, such as why it failed.
    pub said: Option<String>,
}

/// Why a run of `gh` gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Lost {
    /// It never started, so it asked GitHub nothing.
    NotStarted(String),
    /// It started and gave no answer. A write may have arrived.
    NoAnswer(String),
}

impl From<Lost> for String {
    fn from(lost: Lost) -> Self {
        match lost {
            Lost::NotStarted(why) | Lost::NoAnswer(why) => why,
        }
    }
}

/// Runs `gh` once, with a time limit. `input` goes in on standard input,
/// so a person's words are never part of the command line.
pub(super) async fn run(
    program: &Path,
    path: &str,
    arguments: &[String],
    input: Option<&str>,
) -> Result<Printed, Lost> {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .env("PATH", path)
        .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let started = command.spawn();
    let mut child = started
        .map_err(|error| Lost::NotStarted(format!("start {}: {error}", program.display())))?;
    let stdin = child.stdin.take();
    let answer = async move {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            // When `gh` stops before it reads this, its own words say why.
            let _ = stdin.write_all(input.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    let output = match tokio::time::timeout(TIMEOUT, answer).await {
        Err(_) => {
            let seconds = TIMEOUT.as_secs();
            return Err(Lost::NoAnswer(format!(
                "gh did not answer in {seconds} seconds"
            )));
        }
        Ok(Err(error)) => return Err(Lost::NoAnswer(error.to_string())),
        Ok(Ok(output)) => output,
    };
    let said = String::from_utf8_lossy(&output.stderr);
    let line = said.lines().map(str::trim).find(|line| !line.is_empty());
    Ok(Printed {
        ok: output.status.success(),
        out: String::from_utf8_lossy(&output.stdout).into_owned(),
        said: line.map(String::from),
    })
}

async fn ask(
    program: &Path,
    path: &str,
    repo: &Repo,
    after: Option<&str>,
) -> Result<String, String> {
    let printed = run(program, path, &arguments(repo, after), None).await?;
    if printed.ok || !printed.out.trim().is_empty() {
        return Ok(printed.out);
    }
    Err(printed
        .said
        .unwrap_or_else(|| String::from("gh failed and said nothing")))
}

/// Reads a repository's open pull requests, a page at a time. `path` is
/// the search path `gh` runs with.
pub async fn fetch(program: &Path, path: &str, repo: &Repo) -> Result<Listing, String> {
    if !repo.allowed() {
        return Err(format!("{} is outside the allowed namespaces", repo.slug()));
    }
    let mut listing = Listing {
        pulls: Vec::new(),
        total: 0,
        viewer: String::new(),
    };
    let mut after: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let page = parse(&ask(program, path, repo, after.as_deref()).await?)?;
        listing.total = page.total.max(listing.pulls.len() + page.pulls.len());
        listing.viewer = page.viewer;
        listing.pulls.extend(page.pulls);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok(listing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-gh")
    }

    fn repo(owner: &str, name: &str) -> Repo {
        Repo {
            owner: owner.into(),
            name: name.into(),
        }
    }

    fn path() -> String {
        std::env::var("PATH").unwrap_or_default()
    }

    #[test]
    fn the_request_is_one_read_only_query_with_text_fields() {
        let arguments = arguments(&repo("cteic", "demo-api"), Some("@cursor"));
        assert_eq!(arguments[..3], ["api", "graphql", "-f"]);
        assert!(arguments[3].starts_with("query=query("));
        assert_eq!(
            arguments[4..],
            [
                "-f",
                "owner=cteic",
                "-f",
                "name=demo-api",
                "-f",
                "after=@cursor"
            ]
        );
        assert!(!QUERY.contains("mutation"));
        assert_eq!(super::arguments(&repo("cteic", "demo-api"), None).len(), 8);
    }

    #[test]
    fn the_override_names_the_program_and_the_path_finds_it_otherwise() {
        let named = Some(PathBuf::from("/opt/demo/gh"));
        assert_eq!(program(named.clone(), ""), named);
        assert_eq!(program(None, "/nowhere/at/all"), None);
    }

    #[tokio::test]
    async fn every_page_of_a_repository_is_read_in_order() {
        let listing = fetch(&fake(), &path(), &repo("cteic", "demo-api")).await;
        let listing = listing.unwrap_or_else(|error| panic!("{error}"));
        let numbers: Vec<u32> = listing.pulls.iter().map(|pull| pull.number).collect();
        assert_eq!(numbers, [41, 42, 43, 44, 45, 46]);
        assert_eq!(listing.total, 6);
        assert_eq!(listing.pulls[1].base, listing.pulls[0].head);
    }

    #[tokio::test]
    async fn a_repository_outside_the_namespaces_is_refused_before_gh_runs() {
        // The fake fails with other words when it is asked about this one.
        let program = fake();
        let asked = fetch(&program, &path(), &repo("acme-labs", "ledger-app")).await;
        assert_eq!(
            asked,
            Err("acme-labs/ledger-app is outside the allowed namespaces".into())
        );
    }

    #[tokio::test]
    async fn what_gh_says_when_it_fails_is_the_error() {
        let gone = fetch(&fake(), &path(), &repo("cteic", "gone")).await;
        assert_eq!(
            gone,
            Err("Could not resolve to a Repository with the name 'cteic/gone'.".into())
        );
        let missing = fetch(
            Path::new("/nowhere/gh"),
            &path(),
            &repo("cteic", "demo-api"),
        )
        .await;
        assert!(missing.is_err_and(|error| error.starts_with("start /nowhere/gh: ")));
    }

    /// A read of a real repository, for a person to run by hand:
    /// `KRANG_REVIEW_LIVE=owner/name cargo test live_ -- --ignored --nocapture`.
    /// It prints counts and times only, never a title or a comment.
    #[tokio::test]
    #[ignore = "asks GitHub: run it by hand with KRANG_REVIEW_LIVE=owner/name"]
    async fn live_repository_reads_every_page() {
        let named = std::env::var("KRANG_REVIEW_LIVE").unwrap_or_default();
        let (owner, name) = named.split_once('/').unwrap_or(("", ""));
        let path = crate::chat::runner::agent_path(dirs::home_dir().as_deref(), Some(&path()));
        let program = program(None, &path).unwrap_or_else(|| panic!("gh is not installed"));
        let started = std::time::Instant::now();
        let listing = fetch(&program, &path, &repo(owner, name)).await;
        let listing = listing.unwrap_or_else(|error| panic!("{error}"));
        let threads: usize = listing.pulls.iter().map(|pull| pull.threads.len()).sum();
        let stacked = crate::review::rules::stacked(&listing.pulls);
        let deepest = stacked.iter().map(|row| row.depth).max().unwrap_or(0);
        println!(
            "{} open, {} read, {threads} threads, deepest stack {}, {:.1} s",
            listing.total,
            listing.pulls.len(),
            deepest + 1,
            started.elapsed().as_secs_f32()
        );
        assert_eq!(stacked.len(), listing.pulls.len());
    }
}
