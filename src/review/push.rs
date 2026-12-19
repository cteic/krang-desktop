//! Pushing one branch to its repository on GitHub. [`look`] asks the
//! remote what it has and gives a [`Preview`], and only a preview can be
//! handed to [`send`], which asks again first: when the branch or the
//! remote is not as it was shown, nothing is pushed.
//!
//! What it can do is narrow on purpose, and [`refspec`] is the only place
//! that names what goes where:
//!
//! - one commit goes to the branch of the same name on `origin`, and only
//!   when that branch is new or has nothing this Mac does not have;
//! - never a forced push, and never past a hook;
//! - never to `main`, `master` or the branch the remote calls its default;
//! - never for an owner outside [`NAMESPACES`](super::repo::NAMESPACES),
//!   by the address git really pushes to.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::local::{self, Commit, git};
use super::repo::{Repo, of_remote};
use super::write;

/// How long the remote may take to say what it has.
const ASK: Duration = Duration::from_secs(30);

/// Branches that are never pushed to, whatever the remote says.
const NEVER: [&str; 2] = ["main", "master"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The branch's worktree, or the project when it has none.
    pub folder: PathBuf,
    pub repo: Repo,
    pub branch: String,
}

/// One push, exactly as it will be made. Only [`look`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    draft: Draft,
    /// The address git pushes to.
    address: String,
    /// The commit that goes.
    head: String,
    /// What the remote's branch is at. None when it is a new branch there.
    there: Option<String>,
    /// The commits the remote does not have on it, newest first.
    commits: Vec<Commit>,
    hooks: Vec<String>,
}

impl Preview {
    pub fn repo(&self) -> &Repo {
        &self.draft.repo
    }
    pub fn branch(&self) -> &str {
        &self.draft.branch
    }
    pub fn address(&self) -> &str {
        &self.address
    }
    pub fn head(&self) -> &str {
        &self.head
    }
    pub fn there(&self) -> Option<&str> {
        self.there.as_deref()
    }
    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }
    /// The hooks that run and may refuse the push.
    pub fn hooks(&self) -> &[String] {
        &self.hooks
    }
}

/// Why a branch may not be pushed to, when it may not. `default` is what
/// the remote calls its default branch.
pub fn protected(branch: &str, default: Option<&str>) -> Option<String> {
    let is = |name: &str| branch.eq_ignore_ascii_case(name);
    if NEVER.iter().any(|name| is(name)) {
        return Some(format!("Nothing is pushed to {branch} from here."));
    }
    match default {
        Some(default) if is(default) => Some(format!(
            "{branch} is the repository's default branch. Nothing is pushed to it from here."
        )),
        _ => None,
    }
}

/// The address git pushes `origin` to, when it is the repository the
/// project is listed under and nothing else. A push address of its own, or
/// a rule that rewrites addresses, counts: git says what it will use.
fn address(draft: &Draft) -> Result<String, String> {
    if !draft.repo.allowed() {
        let slug = draft.repo.slug();
        return Err(format!("{slug} is outside the allowed namespaces"));
    }
    let asked = ["remote", "get-url", "--push", "--all", "origin"];
    let printed = git(&draft.folder, &asked)?;
    let addresses: Vec<&str> = printed.lines().map(str::trim).collect();
    let [address] = addresses[..] else {
        return Err(String::from("origin pushes to more than one place."));
    };
    let same = |repo: &Repo| repo.slug().eq_ignore_ascii_case(&draft.repo.slug());
    match of_remote(address).filter(Repo::allowed).filter(same) {
        Some(_) => Ok(address.to_string()),
        None => Err(format!(
            "origin does not push to {} on github.com.",
            draft.repo.slug()
        )),
    }
}

/// A test and the self-test read and draw the real app, so they may reach
/// a stand-in for the remote only: one that git is told to connect with.
fn reachable(folder: &Path) -> Result<(), String> {
    let staged = std::env::var_os("KRANG_SELFTEST").is_some_and(|value| !value.is_empty());
    let stand_in = || git(folder, &["config", "--get", "core.sshCommand"]).is_ok();
    match (cfg!(test) || staged) && !stand_in() {
        true => Err(String::from("a test never reaches a real remote")),
        false => Ok(()),
    }
}

/// What the remote has: the name of its default branch, and the commit its
/// branch of this name is at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct There {
    default: Option<String>,
    tip: Option<String>,
}

/// What `git ls-remote --symref origin HEAD refs/heads/<branch>` printed.
fn parse(printed: &str, branch: &str) -> There {
    let wanted = format!("refs/heads/{branch}");
    let mut there = There {
        default: None,
        tip: None,
    };
    for (value, name) in printed.lines().filter_map(|line| line.split_once('\t')) {
        match value.strip_prefix("ref: refs/heads/") {
            Some(default) if name == "HEAD" => there.default = Some(default.to_string()),
            None if name == wanted => there.tip = Some(value.to_string()),
            _ => {}
        }
    }
    there
}

async fn ask(path: &str, draft: &Draft) -> Result<There, String> {
    reachable(&draft.folder)?;
    let wanted = format!("refs/heads/{}", draft.branch);
    let arguments = ["ls-remote", "--symref", "origin", "HEAD", &wanted].map(String::from);
    let printed = write::git(&draft.folder, path, &arguments, None, Some(ASK)).await?;
    match printed.ok {
        true => Ok(parse(&printed.out, &draft.branch)),
        false => Err(format!("origin did not answer: {}", printed.said)),
    }
}

/// The commits that go, or why they cannot. It blocks.
fn going(draft: &Draft, head: &str, there: &There) -> Result<Vec<Commit>, String> {
    let folder = draft.folder.as_path();
    let branch = &draft.branch;
    let Some(tip) = &there.tip else {
        // A new branch there: what no branch of the remote had when this
        // Mac last fetched.
        let commits = local::log(folder, &[head, "--not", "--remotes=origin"])?;
        return match commits.is_empty() {
            true => Err(format!(
                "Nothing to push: {branch} has no commits of its own."
            )),
            false => Ok(commits),
        };
    };
    if tip == head {
        return Err(format!(
            "Nothing to push: origin has {branch} at the same commit."
        ));
    }
    let known = git(folder, &["cat-file", "-e", &format!("{tip}^{{commit}}")]).is_ok();
    let within = || git(folder, &["merge-base", "--is-ancestor", tip, head]).is_ok();
    if !known || !within() {
        return Err(format!(
            "origin has commits on {branch} that this branch does not. Fetch and join them in a terminal first: nothing here overwrites them."
        ));
    }
    local::log(folder, &[head, "--not", tip])
}

/// Asks the remote what it has and gives what would be pushed. It writes
/// nothing, here or there.
pub async fn look(path: &str, draft: Draft) -> Result<Preview, String> {
    let asked = draft.clone();
    let read = move || {
        let address = address(&asked)?;
        // What this Mac knows is enough to refuse before anything is asked.
        let default = local::default_base(&asked.folder);
        let default = default
            .as_deref()
            .and_then(|name| name.strip_prefix("origin/"));
        if let Some(why) = protected(&asked.branch, default) {
            return Err(why);
        }
        Ok(address)
    };
    let address = write::off_thread(read).await?;
    let there = ask(path, &draft).await?;
    let Some(default) = &there.default else {
        return Err(String::from(
            "origin did not say which branch is its default, so nothing is pushed.",
        ));
    };
    if let Some(why) = protected(&draft.branch, Some(default)) {
        return Err(why);
    }
    let read = move || {
        let head = local::tip(&draft.folder, &draft.branch)?;
        let commits = going(&draft, &head, &there)?;
        Ok(Preview {
            hooks: write::hooks(&draft.folder, &["pre-push"]),
            address,
            head,
            there: there.tip,
            commits,
            draft,
        })
    };
    write::off_thread(read).await
}

/// What goes where: the commit that was shown, by its full name, to the
/// branch of the same name. With no plus sign in front, the remote takes it
/// only when it adds to what is there.
fn refspec(preview: &Preview) -> String {
    format!("{}:refs/heads/{}", preview.head, preview.draft.branch)
}

/// What git is given. A person's settings may add tags or submodules to
/// every push: neither was shown, so neither goes.
fn arguments(preview: &Preview) -> Vec<String> {
    let mut arguments = [
        "push",
        "--porcelain",
        "--no-follow-tags",
        "--recurse-submodules=no",
        "origin",
    ]
    .map(String::from)
    .to_vec();
    arguments.push(refspec(preview));
    arguments
}

/// Why nothing was pushed, or why it is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// The app did not ask git: something is not as it was shown.
    Refused(String),
    /// Git, a hook or the remote said no. This is what they printed.
    Said(String),
}

/// Pushes what was shown.
pub async fn send(path: &str, preview: &Preview) -> Result<(), Failed> {
    let now = look(path, preview.draft.clone())
        .await
        .map_err(Failed::Refused)?;
    let moved = match &now {
        now if now.head != preview.head => format!("{} has moved", preview.draft.branch),
        now if now.address != preview.address => String::from("The address of origin has changed"),
        now if now.there != preview.there => {
            format!("{} has moved on origin", preview.draft.branch)
        }
        _ => {
            let arguments = arguments(preview);
            let printed = write::git(&preview.draft.folder, path, &arguments, None, None).await;
            let printed = printed.map_err(Failed::Said)?;
            return match printed.ok {
                true => Ok(()),
                false => Err(Failed::Said(match printed.said.is_empty() {
                    true => String::from("git failed and printed nothing"),
                    false => printed.said,
                })),
            };
        }
    };
    Err(Failed::Refused(format!(
        "{moved} since this was shown. Look at it again."
    )))
}

#[cfg(test)]
#[path = "push_tests.rs"]
pub(crate) mod tests;
