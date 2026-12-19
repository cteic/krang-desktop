//! Every write here goes to `scripts/fake-gh`, which opens nothing. It
//! answers from a bare repository in the folder for temporary files.

use super::super::local::{git, tests::repository};
use super::*;

const BRANCH: &str = "fix/blank-dates";

struct Repository {
    root: PathBuf,
    tree: PathBuf,
    there: PathBuf,
    /// `scripts/fake-gh`, told which repository stands for GitHub.
    program: PathBuf,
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
    /// The branch `fix/blank-dates` and `trunk`, the same here and there.
    fn new(name: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let root = repository(&format!("propose-{name}"));
        let (tree, there) = (root.join("blank"), root.join("there.git"));
        let (from, to) = (tree.to_string_lossy(), there.to_string_lossy());
        run(&root, &["clone", "-q", "--bare", &from, &to]);
        let program = root.join("scripts/fake-gh");
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-gh");
        let script = format!(
            "#!/bin/sh\nexport KRANG_FAKE_GH_THERE='{}' KRANG_FAKE_GH_LOG='{}'\nexec '{}' \"$@\"\n",
            there.display(),
            root.join("log").display(),
            real.display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            root,
            tree,
            there,
            program,
        }
    }

    fn draft(&self) -> Draft {
        Draft {
            folder: self.tree.clone(),
            repo: Repo {
                owner: "cteic".into(),
                name: "demo-api".into(),
            },
            branch: BRANCH.into(),
            base: " trunk ".into(),
            title: "fix(import): keep blank dates".into(),
            body: "Why. -f \"x\" @file $(id)\n".into(),
            draft: true,
        }
    }

    async fn look(&self, draft: Draft) -> Result<Preview, String> {
        look(&self.program, &path(), draft).await
    }

    async fn send(&self, preview: &Preview) -> Result<String, Failed> {
        send(&self.program, &path(), preview).await
    }

    /// What GitHub was asked to write.
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.join("log")).unwrap_or_default()
    }
}

/// A made-up preview, for the tests of the page that shows one. Nothing
/// could be checked.
pub fn shown() -> Preview {
    Preview {
        draft: Draft {
            folder: "/Users/demo/src/demo-api-worktrees/blank".into(),
            repo: Repo {
                owner: "cteic".into(),
                name: "demo-api".into(),
            },
            branch: "fix/date-range".into(),
            base: "trunk".into(),
            title: "Check the date range".into(),
            body: "Why it matters.".into(),
            draft: true,
        },
        standing: Standing {
            viewer: "demo-owner".into(),
            head: "abc1234def".into(),
            base: "bbb1234def".into(),
        },
        work: None,
    }
}

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

#[tokio::test]
async fn it_is_shown_with_its_checks_and_opened_to_the_letter() {
    let repository = Repository::new("open");
    let preview = repository.look(repository.draft()).await.unwrap();
    assert_eq!(preview.viewer(), "demo-owner");
    assert_eq!(
        preview.head(),
        run(&repository.tree, &["rev-parse", "HEAD"]).trim()
    );
    let work = preview.work().unwrap();
    assert_eq!(
        (work.commits.len(), work.files.len(), work.older),
        (2, 2, false)
    );
    // A failed check is shown and does not stand in the way.
    assert!(work.checks.iter().any(|check| !check.passed));
    assert_eq!(repository.log(), "", "looking wrote to GitHub");
    assert_eq!(
        repository.send(&preview).await.as_deref(),
        Ok("https://github.com/cteic/demo-api/pull/47")
    );
    let log = repository.log();
    let (address, body) = log.trim().split_once(' ').unwrap();
    assert_eq!(address, "repos/cteic/demo-api/pulls");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).unwrap(),
        serde_json::json!({
            "title": "fix(import): keep blank dates", "head": BRANCH, "base": "trunk",
            "body": "Why. -f \"x\" @file $(id)", "draft": true,
        })
    );
}

#[tokio::test]
async fn a_branch_that_is_not_pushed_or_already_has_one_is_not_shown() {
    let repository = Repository::new("refused");
    type Change = fn(&mut Draft);
    let cases: [(&str, Change); 5] = [
        ("Write a title first.", |draft| draft.title = " ".into()),
        ("GitHub has no branch named gone.", |draft| {
            draft.base = "gone".into()
        }),
        ("GitHub does not have feat/new. Push it first.", |draft| {
            draft.branch = "feat/new".into()
        }),
        (
            "feat/import-report already has an open pull request: #42.",
            |draft| {
                draft.branch = "feat/import-report".into();
            },
        ),
        (
            "acme-labs/demo-api is outside the allowed namespaces",
            |draft| {
                draft.repo.owner = "acme-labs".into();
            },
        ),
    ];
    for (why, change) in cases {
        let mut draft = repository.draft();
        change(&mut draft);
        assert_eq!(repository.look(draft).await, Err(why.into()));
    }
    run(
        &repository.tree,
        &["commit", "-q", "--allow-empty", "-m", "fix: more"],
    );
    let refused = repository.look(repository.draft()).await.unwrap_err();
    assert!(
        refused.ends_with("than on this Mac. Push it first."),
        "{refused}"
    );
}

#[tokio::test]
async fn nothing_is_opened_when_either_side_moved_since() {
    let repository = Repository::new("moved");
    let preview = repository.look(repository.draft()).await.unwrap();
    run(
        &repository.tree,
        &["commit", "-q", "--allow-empty", "-m", "fix: more"],
    );
    let sent = repository.send(&preview).await;
    assert!(matches!(sent, Err(Failed::Not(why)) if why.contains("another commit")));
    let copy = format!("refs/heads/{BRANCH}");
    run(
        &repository.there,
        &["update-ref", &copy, "refs/heads/trunk"],
    );
    let sent = repository.send(&preview).await;
    assert!(matches!(sent, Err(Failed::Not(why)) if why.contains("changed on GitHub")));
    assert_eq!(repository.log(), "");
}

#[tokio::test]
async fn checks_against_an_older_base_or_none_say_so() {
    let repository = Repository::new("older");
    // The base has a commit there that was never fetched.
    let other = repository.root.join("other");
    let (from, to) = (repository.there.to_string_lossy(), other.to_string_lossy());
    run(
        &repository.root,
        &["clone", "-q", "--branch", "trunk", &from, &to],
    );
    let made = ["-c", "user.name=Demo", "-c", "user.email=demo@example.com"];
    let commit = ["commit", "-q", "--allow-empty", "-m", "docs: later"];
    run(&other, &[&made[..], &commit[..]].concat());
    run(&other, &["push", "-q", "origin", "trunk"]);
    let preview = repository.look(repository.draft()).await.unwrap();
    assert!(
        preview
            .work()
            .is_some_and(|work| work.older && work.commits.len() == 2)
    );
    run(
        &repository.tree,
        &["update-ref", "-d", "refs/remotes/origin/trunk"],
    );
    let preview = repository.look(repository.draft()).await.unwrap();
    assert_eq!(preview.work(), None);
}

#[tokio::test]
async fn an_attribution_line_in_the_text_fails_its_check() {
    let repository = Repository::new("credit");
    run(&repository.tree, &["reset", "-q", "--hard", "HEAD~1"]);
    let copy = format!("+{BRANCH}:{BRANCH}");
    let there = repository.there.to_string_lossy().into_owned();
    run(&repository.tree, &["push", "-q", &there, &copy]);
    let failed = |preview: &Preview| -> Vec<&'static str> {
        let checks = preview.work().map(|work| work.checks.clone());
        let failed = checks.into_iter().flatten().filter(|check| !check.passed);
        failed.map(|check| check.name).collect()
    };
    let mut draft = repository.draft();
    assert!(failed(&repository.look(draft.clone()).await.unwrap()).is_empty());
    draft.body = "Generated with a tool".into();
    assert_eq!(
        failed(&repository.look(draft).await.unwrap()),
        [checks::CREDITS]
    );
}

#[tokio::test]
async fn what_github_says_no_to_is_the_error_and_a_test_cannot_open_one() {
    let repository = Repository::new("no");
    let mut draft = repository.draft();
    draft.title = "feat: refused".into();
    let preview = repository.look(draft).await.unwrap();
    let why = "Validation Failed: No commits between trunk and here";
    assert_eq!(
        repository.send(&preview).await,
        Err(Failed::Not(why.into()))
    );
    let real = send(Path::new("/opt/demo/bin/gh"), &path(), &preview).await;
    assert_eq!(real, Err(Failed::Not("a test never posts".into())));
}
