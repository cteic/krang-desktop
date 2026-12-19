//! Each test commits in a made-up repository of its own, in the folder for
//! temporary files. None has a remote that could be reached.

use std::fs::write as put;
use std::path::PathBuf;

use super::super::local::tests::repository;
use super::*;

const BRANCH: &str = "fix/blank-dates";

struct Repository {
    root: PathBuf,
    tree: PathBuf,
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Repository {
    /// The branch `fix/blank-dates` in a worktree, with `rows.rs` changed
    /// and not staged, `notes.md` staged, and `scratch.txt` untracked.
    fn new(name: &str) -> Self {
        let root = repository(&format!("commit-{name}"));
        let tree = root.join("blank");
        let made = Self { root, tree };
        put(made.tree.join("rows.rs"), "fn rows() {}\n").unwrap();
        put(made.tree.join("notes.md"), "one\ntwo\nthree\n").unwrap();
        made.git(&["add", "notes.md"]);
        made
    }

    fn git(&self, arguments: &[&str]) -> String {
        git(&self.tree, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
    }

    fn hook(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let dir = self.root.join("demo-api/.git/hooks");
        std::fs::create_dir_all(&dir).unwrap();
        put(dir.join(name), format!("#!/bin/sh\n{script}\n")).unwrap();
        let may_run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.join(name), may_run).unwrap();
    }

    fn draft(&self, message: &str, paths: &[&str]) -> Draft {
        Draft {
            folder: self.tree.clone(),
            branch: BRANCH.into(),
            message: message.into(),
            paths: paths.iter().map(|path| path.to_string()).collect(),
        }
    }

    fn look(&self, message: &str, paths: &[&str]) -> Preview {
        look(self.draft(message, paths)).unwrap_or_else(|error| panic!("{error}"))
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    fn status(&self) -> String {
        self.git(&["status", "--porcelain", "--untracked-files=all"])
    }
}

/// A made-up preview, for the tests of the page that shows one.
pub fn shown() -> Preview {
    let change = |path: &str, staged| Change {
        path: path.into(),
        kind: Kind::Changed,
        staged,
        unstaged: !staged,
        untracked: false,
        barred: None,
    };
    Preview {
        draft: Draft {
            folder: "/Users/demo/src/demo-api-worktrees/blank".into(),
            branch: "fix/date-range".into(),
            message: "Added rows.\n\nWhy it matters.\n".into(),
            paths: vec!["src/import/rows.rs".into()],
        },
        head: "abc1234def".into(),
        author: "Demo Person <demo@example.com>".into(),
        files: vec![Chosen {
            change: change("src/import/rows.rs", false),
            lines: Some((7, 2)),
            print: 1,
        }],
        left: vec![change("docs/import.md", true)],
        hooks: vec!["pre-commit".into()],
    }
}

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

async fn sent(preview: &Preview) -> Result<Made, Failed> {
    send(&path(), preview).await
}

#[test]
fn each_unsaved_path_is_listed_and_a_new_or_half_staged_one_starts_unticked() {
    let repository = Repository::new("list");
    put(repository.tree.join("caf\u{e9} one.md"), "x\n").unwrap();
    put(repository.tree.join("half.md"), "one\n").unwrap();
    repository.git(&["add", "half.md"]);
    put(repository.tree.join("half.md"), "two\n").unwrap();
    let found = changes(&repository.tree).unwrap();
    let told: Vec<(&str, Kind, bool, bool, bool)> = found
        .iter()
        .map(|it| {
            (
                it.path.as_str(),
                it.kind,
                it.staged,
                it.untracked,
                it.ticked(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("caf\u{e9} one.md", Kind::New, false, true, false),
            ("half.md", Kind::New, true, false, false),
            ("notes.md", Kind::Changed, true, false, true),
            ("rows.rs", Kind::Changed, false, false, true),
            ("scratch.txt", Kind::New, false, true, false),
        ]
    );
}

#[test]
fn a_removed_a_nested_and_a_conflicted_path_are_told_apart() {
    let printed = "1 D. N... 100644 000000 000000 aaa 000 old.rs\0\
                   1 .M S.M. 160000 160000 160000 aaa aaa vendor/kit\0\
                   1 .A N... 000000 000000 100644 000 000 named only.md\0\
                   u UU N... 100644 100644 100644 100644 aaa bbb ccc both ways.rs\0\
                   ? tool/\0? old.rs\0";
    let found = parse(printed);
    let of = |path: &str| found.iter().find(|it| it.path == path).unwrap();
    assert_eq!(found.len(), 5);
    // Its removal is staged, and the file is there again.
    assert!(of("old.rs").in_part() && of("old.rs").kind == Kind::Changed);
    assert_eq!(of("vendor/kit").barred, Some(NESTED));
    assert_eq!(of("tool").barred, Some(NESTED));
    assert_eq!(of("both ways.rs").barred, Some(UNMERGED));
    assert!(!of("named only.md").ticked() && !of("named only.md").untracked);
}

#[tokio::test]
async fn only_the_chosen_files_go_in_and_what_was_staged_stays_staged() {
    let repository = Repository::new("only");
    let (before, status) = (repository.head(), repository.status());
    let message = "\nfix(import): drop the blank row\n\n# kept, and not a comment\n\n\n";
    let preview = repository.look(message, &["rows.rs", "scratch.txt"]);
    assert_eq!(preview.head(), before);
    assert_eq!(preview.author(), "Demo Person <demo@example.com>");
    let left: Vec<&str> = preview.left().iter().map(|it| it.path.as_str()).collect();
    assert_eq!(left, ["notes.md"]);
    let files: Vec<(&str, Option<(u32, u32)>)> = preview
        .files()
        .iter()
        .map(|file| (file.change.path.as_str(), file.lines))
        .collect();
    assert_eq!(
        files,
        [("rows.rs", Some((0, 1))), ("scratch.txt", Some((1, 0)))]
    );
    // Looking writes nothing.
    assert_eq!(repository.status(), status);
    let made = sent(&preview).await.unwrap();
    assert_eq!((made.files, made.altered), (2, None));
    assert_eq!(made.hash, repository.head());
    assert_eq!(repository.git(&["rev-parse", "HEAD~1"]).trim(), before);
    assert_eq!(
        repository.git(&["log", "-1", "--format=%B"]).trim_end(),
        preview.message().trim_end()
    );
    assert!(preview.message().contains("# kept, and not a comment"));
    assert_eq!(repository.status(), "M  notes.md\n");
}

#[tokio::test]
async fn a_name_is_never_a_pattern_and_a_deleted_file_can_be_committed() {
    let repository = Repository::new("names");
    for name in ["*.md", ":(top)x", "-a", "other.md"] {
        put(repository.tree.join(name), "x\n").unwrap();
    }
    std::fs::remove_file(repository.tree.join("rows.rs")).unwrap();
    let chosen = ["*.md", ":(top)x", "-a", "rows.rs"];
    let made = sent(&repository.look("chore: $(touch ran) `x`", &chosen)).await;
    assert_eq!(made.map(|made| made.files), Ok(4));
    assert!(!repository.tree.join("ran").exists());
    assert_eq!(
        repository.status(),
        "M  notes.md\n?? other.md\n?? scratch.txt\n"
    );
}

#[tokio::test]
async fn a_hook_that_fails_is_shown_and_leaves_everything_as_it_was() {
    let repository = Repository::new("hook");
    let (head, status) = (repository.head(), repository.status());
    repository.hook(
        "pre-commit",
        "echo 'lint: rows.rs is wrong'; echo 'and more' >&2; exit 1",
    );
    let preview = repository.look("fix: x", &["rows.rs", "scratch.txt"]);
    assert_eq!(preview.hooks(), ["pre-commit"]);
    let Err(Failed::Said(said)) = sent(&preview).await else {
        panic!("the hook was skipped");
    };
    assert!(
        said.contains("lint: rows.rs is wrong") && said.contains("and more"),
        "{said}"
    );
    // The new file is untracked again, and what was staged is staged.
    assert_eq!((repository.head(), repository.status()), (head, status));
}

#[tokio::test]
async fn a_hook_sees_patterns_as_in_a_terminal_and_what_it_changes_is_said() {
    let repository = Repository::new("patterns");
    let check = "git diff --cached --name-only -- '*.rs' | grep -q rows.rs || exit 1";
    repository.hook("pre-commit", check);
    repository.hook("commit-msg", "echo 'Reviewed: yes' >> \"$1\"");
    let made = sent(&repository.look("fix: x", &["rows.rs"]))
        .await
        .unwrap();
    assert_eq!(made.altered, Some("A hook changed the message."));
}

#[tokio::test]
async fn nothing_is_committed_when_a_file_or_the_branch_moved_since() {
    let repository = Repository::new("moved");
    let preview = repository.look("fix: x", &["rows.rs"]);
    let refused = |sent: Result<Made, Failed>, words: &str| match sent {
        Err(Failed::Refused(why)) => assert!(why.contains(words), "{why}"),
        other => panic!("{other:?}"),
    };
    // Another file may change: it is not in the commit.
    put(repository.tree.join("scratch.txt"), "other\n").unwrap();
    put(repository.tree.join("rows.rs"), "fn rowz() {}\n").unwrap();
    let head = repository.head();
    refused(
        sent(&preview).await,
        "rows.rs has changed since this was shown",
    );
    assert_eq!(repository.head(), head);
    put(repository.tree.join("rows.rs"), "fn rows() {}\n").unwrap();
    repository.git(&["commit", "-q", "-m", "docs: other work"]);
    let head = repository.head();
    refused(
        sent(&preview).await,
        "fix/blank-dates has moved since this was shown",
    );
    repository.git(&["switch", "-q", "-c", "feat/payroll"]);
    refused(sent(&preview).await, "has feat/payroll checked out");
    assert_eq!(repository.head(), head);
}

#[test]
fn a_commit_with_nothing_to_say_or_in_a_merge_is_not_shown() {
    let repository = Repository::new("refused");
    let asked = |message: &str, paths: &[&str]| look(repository.draft(message, paths));
    let why = |looked: Result<Preview, String>| looked.err().unwrap_or_default();
    assert_eq!(why(asked(" \n", &["rows.rs"])), "Write a message first.");
    assert_eq!(why(asked("fix: x", &[])), "Tick at least one file.");
    assert!(why(asked("fix: x", &["gone.rs"])).starts_with("gone.rs has no changes"));
    let head = repository.head();
    let merge = repository.git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "MERGE_HEAD",
    ]);
    put(merge.trim(), head).unwrap();
    assert!(why(asked("fix: x", &["rows.rs"])).contains("in the middle of a merge"));
}

#[test]
fn a_message_that_fails_the_checks_warns_and_is_still_shown() {
    let repository = Repository::new("warns");
    let message = "Added rows.\n\nCo-Authored-By: Other Tool <tool@example.org>";
    let warnings = repository.look(message, &["rows.rs"]).warnings();
    assert_eq!(warnings.len(), 2);
    assert!(warnings[1].contains("Co-Authored-By: Other Tool"));
    assert!(
        repository
            .look("fix: x", &["rows.rs"])
            .warnings()
            .is_empty()
    );
}

#[test]
fn git_is_never_asked_to_skip_a_hook_or_to_take_more_than_the_files() {
    let arguments = arguments(&["a.rs".into(), "--no-verify".into()]);
    let end = arguments.iter().position(|it| it == "--").unwrap();
    assert_eq!(
        arguments[..end],
        ["commit", "--only", "--cleanup=verbatim", "--file=-"]
    );
    assert_eq!(
        arguments[end + 1..],
        [":(literal)a.rs", ":(literal)--no-verify"]
    );
}
