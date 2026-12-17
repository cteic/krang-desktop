//! Each test pushes to a bare repository in the folder for temporary
//! files. `origin` reads as a repository on GitHub, and git is told to
//! connect with `scripts/fake-ssh`, which opens that folder instead. So the
//! real address rules run, and nothing reaches the network.

use super::super::local::tests::repository;
use super::*;

const BRANCH: &str = "fix/blank-dates";

struct Repository {
    root: PathBuf,
    tree: PathBuf,
    there: PathBuf,
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn run(folder: &Path, arguments: &[&str]) -> String {
    git(folder, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
}

impl Repository {
    /// The branch `fix/blank-dates`, two commits ahead of `trunk`, with a
    /// remote that has `trunk` only and calls it the default.
    fn new(name: &str) -> Self {
        let root = repository(&format!("push-{name}"));
        let (tree, there) = (root.join("blank"), root.join("there.git"));
        let main = root.join("demo-api");
        let (from, to) = (main.to_string_lossy(), there.to_string_lossy());
        run(
            &root,
            &["clone", "-q", "--bare", "--single-branch", &from, &to],
        );
        run(
            &main,
            &[
                "remote",
                "add",
                "origin",
                "git@github.com:cteic/demo-api.git",
            ],
        );
        let ssh = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-ssh");
        let ssh = format!("'{}' '{}'", ssh.display(), there.display());
        run(&main, &["config", "core.sshCommand", &ssh]);
        run(&main, &["config", "ssh.variant", "simple"]);
        Self { root, tree, there }
    }

    fn draft(&self, branch: &str) -> Draft {
        Draft {
            folder: self.tree.clone(),
            repo: Repo {
                owner: "cteic".into(),
                name: "demo-api".into(),
            },
            branch: branch.into(),
        }
    }

    async fn look(&self) -> Result<Preview, String> {
        look(&path(), self.draft(BRANCH)).await
    }

    /// Every branch of the remote and its commit.
    fn remote(&self) -> String {
        run(
            &self.there,
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        )
    }

    fn hook(&self, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let dir = self.root.join("demo-api/.git/hooks");
        std::fs::create_dir_all(&dir).unwrap();
        let hook = dir.join("pre-push");
        std::fs::write(&hook, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A made-up preview, for the tests of the page that shows one.
pub fn shown() -> Preview {
    Preview {
        draft: Draft {
            folder: "/Users/demo/src/demo-api-worktrees/blank".into(),
            repo: Repo {
                owner: "cteic".into(),
                name: "demo-api".into(),
            },
            branch: "fix/date-range".into(),
        },
        address: "git@github.com:cteic/demo-api.git".into(),
        head: "abc1234def".into(),
        there: None,
        commits: local::parse_commits(
            "aaa1111111\u{1f}Demo\u{1f}demo@example.com\u{1f}fix: keep blank dates\u{1f}\u{1e}",
        ),
        hooks: Vec::new(),
    }
}

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

fn refused<T: std::fmt::Debug>(sent: Result<T, Failed>, words: &str) {
    match sent {
        Err(Failed::Refused(why)) => assert!(why.contains(words), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_new_branch_is_shown_with_its_commits_and_only_it_goes() {
    let repository = Repository::new("new");
    // Neither a tag nor the person's other branches go with it.
    run(&repository.tree, &["tag", "-a", "v1", "-m", "one"]);
    run(&repository.tree, &["config", "push.followTags", "true"]);
    run(&repository.tree, &["config", "push.default", "matching"]);
    let before = repository.remote();
    let preview = repository.look().await.unwrap();
    assert_eq!(repository.remote(), before, "looking wrote to the remote");
    assert_eq!(preview.there(), None);
    assert_eq!(preview.address(), "git@github.com:cteic/demo-api.git");
    let subjects: Vec<&str> = preview
        .commits()
        .iter()
        .map(|it| it.subject.as_str())
        .collect();
    assert_eq!(subjects, ["Added notes.", "fix(import): keep blank dates"]);
    assert_eq!(send(&path(), &preview).await, Ok(()));
    let added = format!("refs/heads/{BRANCH} {}\n{before}", preview.head());
    assert_eq!(repository.remote(), added);
    // Then there is nothing left to push.
    let again = repository.look().await.unwrap_err();
    assert!(again.starts_with("Nothing to push"), "{again}");
    run(
        &repository.tree,
        &["commit", "-q", "--allow-empty", "-m", "fix: more"],
    );
    let more = repository.look().await.unwrap();
    assert_eq!(
        (more.there(), more.commits().len()),
        (Some(preview.head()), 1)
    );
}

#[tokio::test]
async fn commits_on_the_remote_are_never_overwritten() {
    let repository = Repository::new("diverged");
    let preview = repository.look().await.unwrap();
    assert_eq!(send(&path(), &preview).await, Ok(()));
    let before = repository.remote();
    run(
        &repository.tree,
        &["commit", "-q", "--amend", "-m", "docs: rewritten"],
    );
    let refused = repository.look().await.unwrap_err();
    assert!(
        refused.contains("nothing here overwrites them"),
        "{refused}"
    );
    assert_eq!(repository.remote(), before);
}

#[tokio::test]
async fn nothing_goes_when_the_branch_or_the_remote_moved_since() {
    let repository = Repository::new("moved");
    let preview = repository.look().await.unwrap();
    let before = repository.remote();
    run(
        &repository.tree,
        &["commit", "-q", "--allow-empty", "-m", "fix: more"],
    );
    refused(
        send(&path(), &preview).await,
        "fix/blank-dates has moved since",
    );
    assert_eq!(repository.remote(), before);
    let preview = repository.look().await.unwrap();
    let copy = format!("refs/heads/{BRANCH}");
    run(
        &repository.there,
        &["update-ref", &copy, "refs/heads/trunk"],
    );
    let before = repository.remote();
    refused(send(&path(), &preview).await, "has moved on origin since");
    assert_eq!(repository.remote(), before);
}

#[tokio::test]
async fn the_default_branch_main_and_master_are_never_pushed_to() {
    let repository = Repository::new("protected");
    for branch in ["trunk", "main", "master", "Main"] {
        let refused = look(&path(), repository.draft(branch)).await.unwrap_err();
        assert!(refused.contains("from here"), "{branch}: {refused}");
    }
    // The remote's own word counts, not only what was once fetched.
    run(
        &repository.there,
        &["symbolic-ref", "HEAD", &format!("refs/heads/{BRANCH}")],
    );
    run(
        &repository.there,
        &[
            "update-ref",
            &format!("refs/heads/{BRANCH}"),
            "refs/heads/trunk",
        ],
    );
    let refused = repository.look().await.unwrap_err();
    assert!(refused.contains("default branch"), "{refused}");
    // A remote that names no default is not guessed about.
    run(
        &repository.there,
        &["symbolic-ref", "HEAD", "refs/heads/gone"],
    );
    let refused = repository.look().await.unwrap_err();
    assert!(
        refused.contains("did not say which branch is its default"),
        "{refused}"
    );
}

#[tokio::test]
async fn only_the_listed_repository_of_an_allowed_owner_is_pushed_to() {
    let repository = Repository::new("owner");
    let mut outside = repository.draft(BRANCH);
    outside.repo.owner = "acme-labs".into();
    assert_eq!(
        look(&path(), outside).await,
        Err("acme-labs/demo-api is outside the allowed namespaces".into())
    );
    // The address to push to is another one than the address to read from.
    let preview = repository.look().await.unwrap();
    for elsewhere in [
        "git@github.com:acme-labs/demo-api.git",
        "git@github.com:cteic/other.git",
    ] {
        run(
            &repository.tree,
            &["config", "remote.origin.pushurl", elsewhere],
        );
        let why = "origin does not push to cteic/demo-api on github.com.";
        assert_eq!(repository.look().await, Err(why.into()));
        refused(send(&path(), &preview).await, why);
    }
    run(
        &repository.tree,
        &["config", "--unset", "remote.origin.pushurl"],
    );
    let rule = "url.git@github.com:acme-labs/.pushInsteadOf";
    run(&repository.tree, &["config", rule, "git@github.com:cteic/"]);
    assert!(repository.look().await.is_err());
}

#[tokio::test]
async fn a_hook_that_fails_stops_the_push_and_its_words_are_kept() {
    let repository = Repository::new("hook");
    repository.hook("echo 'tests: 1 failed'; exit 1");
    let before = repository.remote();
    let preview = repository.look().await.unwrap();
    assert_eq!(preview.hooks(), ["pre-push"]);
    match send(&path(), &preview).await {
        Err(Failed::Said(said)) => assert!(said.contains("tests: 1 failed"), "{said}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(repository.remote(), before);
}

#[tokio::test]
async fn git_is_never_asked_to_force_to_skip_a_hook_or_to_take_more() {
    let repository = Repository::new("arguments");
    let preview = repository.look().await.unwrap();
    let arguments = arguments(&preview);
    let goes = format!("{}:refs/heads/{BRANCH}", preview.head());
    assert_eq!(
        arguments,
        [
            "push",
            "--porcelain",
            "--no-follow-tags",
            "--recurse-submodules=no",
            "origin",
            &goes
        ]
    );
    // With no stand-in to connect with, a test asks no remote at all.
    run(&repository.tree, &["config", "--unset", "core.sshCommand"]);
    let refused = repository.look().await;
    assert_eq!(refused, Err("a test never reaches a real remote".into()));
}

#[test]
fn what_the_remote_lists_is_read_by_its_whole_name() {
    let printed = "ref: refs/heads/trunk\tHEAD\naaa\tHEAD\nbbb\trefs/heads/fix/blank-dates\n\
                   ccc\trefs/heads/old/refs/heads/fix/blank-dates\n";
    let there = parse(printed, BRANCH);
    assert_eq!(there.default.as_deref(), Some("trunk"));
    assert_eq!(there.tip.as_deref(), Some("bbb"));
    assert_eq!(parse("aaa\tHEAD\n", BRANCH).default, None);
}
