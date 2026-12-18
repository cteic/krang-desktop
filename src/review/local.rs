//! Local work that has no pull request yet: a project's branches that are
//! ahead of their base, read with plain git. Nothing here fetches, pushes
//! or writes, and nothing leaves the machine.

use std::path::Path;
use std::process::Command;

/// A branch with commits its base does not have, or with unsaved work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    /// Where it is checked out, when it is.
    pub worktree: Option<String>,
    /// The commit it points at.
    pub head: String,
    /// What it is compared with: its upstream, or the default branch.
    pub base: String,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<FileChange>,
    /// Paths with uncommitted changes. None when it is not checked out.
    pub dirty: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// Lines added and removed. None for a file git treats as binary.
    pub lines: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub email: String,
    pub subject: String,
    pub body: String,
}

impl Branch {
    pub fn added(&self) -> u32 {
        self.files
            .iter()
            .filter_map(|file| file.lines)
            .map(|lines| lines.0)
            .sum()
    }

    pub fn removed(&self) -> u32 {
        self.files
            .iter()
            .filter_map(|file| file.lines)
            .map(|lines| lines.1)
            .sum()
    }

    /// The folder to run a command for this branch in.
    pub fn folder<'a>(&'a self, project: &'a str) -> &'a str {
        self.worktree.as_deref().unwrap_or(project)
    }
}

/// Runs git in a folder and returns what it printed. It never takes
/// git's index lock, so it cannot get in the way of other work there.
pub fn git(folder: &Path, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| format!("start git: {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(said
        .lines()
        .next()
        .unwrap_or("git failed")
        .trim()
        .to_string())
}

/// What `git worktree list --porcelain` printed: each folder and the
/// branch checked out there. A detached worktree has no branch.
pub fn parse_worktrees(listing: &str) -> Vec<(String, Option<String>)> {
    let mut trees: Vec<(String, Option<String>)> = Vec::new();
    for line in listing.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            trees.push((path.to_string(), None));
        } else if let (Some(branch), Some(tree)) =
            (line.strip_prefix("branch refs/heads/"), trees.last_mut())
        {
            tree.1 = Some(branch.to_string());
        }
    }
    trees
}

/// What `git for-each-ref` printed with [`REF_FORMAT`]: each branch, its
/// upstream when it has one, and its commit.
pub fn parse_refs(listing: &str) -> Vec<(String, Option<String>, String)> {
    let row = |line: &str| {
        let mut parts = line.split('\t');
        let (name, upstream, head) = (parts.next()?, parts.next()?, parts.next()?);
        let upstream = Some(upstream.to_string()).filter(|upstream| !upstream.is_empty());
        Some((name.to_string(), upstream, head.to_string()))
    };
    listing.lines().filter_map(row).collect()
}

const REF_FORMAT: &str = "--format=%(refname:short)%09%(upstream:short)%09%(objectname)";

/// What `git rev-list --left-right --count base...branch` printed: how
/// far the branch is behind its base, then how far ahead.
pub fn parse_counts(printed: &str) -> Option<(u32, u32)> {
    let mut parts = printed.split_whitespace();
    let behind = parts.next()?.parse().ok()?;
    Some((behind, parts.next()?.parse().ok()?))
}

/// What `git diff --numstat -z` printed: each file with its added and
/// removed lines. A binary file has a dash for each. With `-z` git writes
/// each path as it is: without it, `café.md` comes as `"caf\\303\\251.md"`,
/// which names no file.
pub fn parse_numstat(printed: &str) -> Vec<FileChange> {
    let row = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
        Some(FileChange {
            path: path.to_string(),
            lines: added.parse().ok().zip(removed.parse().ok()),
        })
    };
    printed.split('\0').filter_map(row).collect()
}

/// A moved file is listed as one file gone and one added, so each row
/// names a file that its diff can be asked for.
const NUMSTAT: [&str; 4] = ["diff", "--numstat", "-z", "--no-renames"];

/// Fields end with the unit separator and commits with the record one.
const LOG_FORMAT: &str = "--format=%H%x1f%an%x1f%ae%x1f%s%x1f%b%x1e";

pub fn parse_commits(printed: &str) -> Vec<Commit> {
    let commit = |record: &str| {
        let mut parts = record.trim_start_matches('\n').splitn(5, '\u{1f}');
        Some(Commit {
            hash: parts.next().filter(|hash| !hash.is_empty())?.to_string(),
            author: parts.next()?.to_string(),
            email: parts.next()?.to_string(),
            subject: parts.next()?.to_string(),
            body: parts.next().unwrap_or_default().trim().to_string(),
        })
    };
    printed.split('\u{1e}').filter_map(commit).collect()
}

/// The repository's default branch as `origin/HEAD` names it, such as
/// `origin/trunk`. None when the remote's head was never recorded.
pub fn default_base(folder: &Path) -> Option<String> {
    let named = git(
        folder,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()?;
    Some(named.trim().to_string()).filter(|name| !name.is_empty())
}

/// A project's branches that are ahead of their base or have unsaved
/// work, by name. A branch with no upstream and no default branch to
/// compare with is left out. It blocks: call it off the window's thread.
pub fn branches(folder: &Path) -> Result<Vec<Branch>, String> {
    let trees = parse_worktrees(&git(folder, &["worktree", "list", "--porcelain"])?);
    let refs = parse_refs(&git(folder, &["for-each-ref", REF_FORMAT, "refs/heads"])?);
    let default = default_base(folder);
    let mut found = Vec::new();
    for (name, upstream, head) in refs {
        // A branch that was pushed under its own name is compared with what
        // it will merge into. Against its own copy it would be level, and
        // would leave the list before its pull request is opened.
        let own = format!("origin/{name}");
        let pushed = match upstream.as_deref() == Some(own.as_str()) {
            true => match git(folder, &["rev-parse", "--verify", "--quiet", &own]) {
                Ok(there) => Some(there.trim().to_string()),
                // It was deleted there, as it is after a merge.
                Err(_) => continue,
            },
            false => None,
        };
        let base = match pushed {
            Some(_) => default.clone().or(upstream),
            None => upstream.or_else(|| default.clone()),
        };
        let Some(base) = base else {
            continue;
        };
        let range = format!("{base}...{name}");
        let counts = git(folder, &["rev-list", "--left-right", "--count", &range]);
        let Some((behind, ahead)) = counts.ok().and_then(|printed| parse_counts(&printed)) else {
            continue;
        };
        let worktree = trees
            .iter()
            .find(|tree| tree.1.as_deref() == Some(name.as_str()));
        let worktree = worktree.map(|tree| tree.0.clone());
        // Wholly pushed and not checked out, so nobody works on it here.
        if worktree.is_none() && pushed.as_ref() == Some(&head) {
            continue;
        }
        let dirty = worktree.as_deref().and_then(|tree| {
            let status = git(Path::new(tree), &["status", "--porcelain"]).ok()?;
            Some(status.lines().count())
        });
        if ahead == 0 && dirty.unwrap_or(0) == 0 {
            continue;
        }
        let files = match ahead {
            0 => Vec::new(),
            _ => files(folder, &base, &name).unwrap_or_default(),
        };
        found.push(Branch {
            name,
            worktree,
            head,
            base,
            ahead,
            behind,
            files,
            dirty,
        });
    }
    Ok(found)
}

/// The files a branch changed since it left its base.
pub fn files(folder: &Path, base: &str, branch: &str) -> Result<Vec<FileChange>, String> {
    let range = format!("{base}...{branch}");
    let arguments = [&NUMSTAT[..], &[range.as_str()]].concat();
    git(folder, &arguments).map(|printed| parse_numstat(&printed))
}

/// The commits a branch has that its base does not, newest first.
pub fn commits(folder: &Path, base: &str, branch: &str) -> Result<Vec<Commit>, String> {
    log(folder, &[&format!("{base}..{branch}")])
}

/// The commits a range names, newest first.
pub(super) fn log(folder: &Path, range: &[&str]) -> Result<Vec<Commit>, String> {
    let arguments = [&["log", LOG_FORMAT][..], range].concat();
    git(folder, &arguments).map(|printed| parse_commits(&printed))
}

/// The commit a local branch points at now.
pub(super) fn tip(folder: &Path, branch: &str) -> Result<String, String> {
    let named = format!("refs/heads/{branch}^{{commit}}");
    git(folder, &["rev-parse", "--verify", "--quiet", &named])
        .map(|head| head.trim().to_string())
        .map_err(|_| format!("{branch} is gone"))
}

/// What a branch changed in one file since it left its base.
pub fn diff(folder: &Path, base: &str, branch: &str, path: &str) -> Result<String, String> {
    let range = format!("{base}...{branch}");
    let plain = ["--literal-pathspecs", "-c", "core.quotepath=off"];
    let asked = ["diff", "--no-renames", &range, "--", path];
    git(folder, &[&plain[..], &asked[..]].concat())
}

/// Whether a folder still has a branch checked out at the commit it was
/// read at. A command that works on whatever is checked out would
/// otherwise send another branch than the one the person chose.
pub fn unmoved(folder: &Path, branch: &str, head: &str) -> Result<(), String> {
    let now = git(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    let now = now.unwrap_or_default();
    if now.trim() != branch {
        let now = match now.trim() {
            "" => String::from("no branch"),
            now => now.to_string(),
        };
        return Err(format!(
            "Not sent: the folder now has {now} checked out and not {branch}. Refresh and choose again."
        ));
    }
    if git(folder, &["rev-parse", "HEAD"])?.trim() != head {
        return Err(format!(
            "Not sent: {branch} has moved since it was read. Refresh and look at it again."
        ));
    }
    Ok(())
}

/// The name and email this folder's commits are made with.
pub fn identity(folder: &Path) -> (String, String) {
    let read = |key: &str| git(folder, &["config", "--get", key]).unwrap_or_default();
    (
        read("user.name").trim().to_string(),
        read("user.email").trim().to_string(),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn worktrees_and_branches_are_read_from_what_git_prints() {
        let listing = "worktree /Users/demo/src/demo-api\nHEAD 1111\nbranch refs/heads/trunk\n\n\
                       worktree /Users/demo/src/demo-api-worktrees/blank\nHEAD 2222\nbranch refs/heads/fix/blank-dates\n\n\
                       worktree /Users/demo/src/demo-api-worktrees/look\nHEAD 3333\ndetached\n";
        let trees = parse_worktrees(listing);
        assert_eq!(trees.len(), 3);
        assert_eq!(trees[1].1.as_deref(), Some("fix/blank-dates"));
        assert_eq!(
            trees[2],
            ("/Users/demo/src/demo-api-worktrees/look".into(), None)
        );
        let refs = parse_refs("trunk\torigin/trunk\t1111\nfix/blank-dates\t\t2222\nodd line\n");
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].1.as_deref(), Some("origin/trunk"));
        assert_eq!(refs[1], ("fix/blank-dates".into(), None, "2222".into()));
    }

    #[test]
    fn counts_and_changed_files_are_read_and_a_binary_file_has_no_lines() {
        assert_eq!(parse_counts("2\t5\n"), Some((2, 5)));
        assert_eq!(parse_counts("nonsense"), None);
        let files = parse_numstat(
            "12\t3\tsrc/import/rows.rs\0-\t-\tdocs/shot.png\x000\t9\tname with\ttab.md\0",
        );
        assert_eq!(files[0].lines, Some((12, 3)));
        assert_eq!(
            (files[1].path.as_str(), files[1].lines),
            ("docs/shot.png", None)
        );
        assert_eq!(files[2].path, "name with\ttab.md");
    }

    #[test]
    fn commits_are_read_with_their_author_subject_and_body() {
        let printed = "aaa1\u{1f}Demo Person\u{1f}demo@example.com\u{1f}fix(import): keep blank dates\u{1f}Why it matters.\n\nTrailer: x\n\u{1e}\n\
                       bbb2\u{1f}Demo Person\u{1f}demo@example.com\u{1f}wip\u{1f}\u{1e}\n";
        let commits = parse_commits(printed);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].subject, "fix(import): keep blank dates");
        assert_eq!(commits[0].body, "Why it matters.\n\nTrailer: x");
        assert_eq!(
            (commits[1].hash.as_str(), commits[1].body.as_str()),
            ("bbb2", "")
        );
    }

    /// A made-up repository: `trunk` with one commit, known as
    /// `origin/trunk`, and a branch two commits ahead in a worktree with
    /// one unsaved file. Returns the folder that holds it.
    pub fn repository(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("krang-local-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let main = root.join("demo-api");
        std::fs::create_dir_all(&main).unwrap_or_else(|error| panic!("{error}"));
        let run = |folder: &Path, arguments: &[&str]| {
            git(folder, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
        };
        run(&main, &["init", "-q", "-b", "trunk"]);
        run(&main, &["config", "user.name", "Demo Person"]);
        run(&main, &["config", "user.email", "demo@example.com"]);
        run(&main, &["config", "commit.gpgsign", "false"]);
        std::fs::write(main.join("rows.rs"), "fn rows() {}\n").unwrap_or_default();
        run(&main, &["add", "."]);
        run(&main, &["commit", "-q", "-m", "feat(import): read rows"]);
        run(&main, &["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
        run(
            &main,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
            ],
        );
        let tree = root.join("blank");
        let tree_text = tree.to_string_lossy().into_owned();
        run(
            &main,
            &["worktree", "add", "-q", "-b", "fix/blank-dates", &tree_text],
        );
        std::fs::write(tree.join("rows.rs"), "fn rows() {}\nfn blank() {}\n").unwrap_or_default();
        run(
            &tree,
            &["commit", "-q", "-am", "fix(import): keep blank dates"],
        );
        std::fs::write(tree.join("notes.md"), "one\ntwo\n").unwrap_or_default();
        run(&tree, &["add", "."]);
        let author = "--author=Other Tool <tool@example.org>";
        run(
            &tree,
            &[
                "commit",
                "-q",
                author,
                "-m",
                "Added notes.",
                "-m",
                "Co-Authored-By: Other Tool <tool@example.org>",
            ],
        );
        std::fs::write(tree.join("scratch.txt"), "unsaved\n").unwrap_or_default();
        root
    }

    #[test]
    fn a_branch_ahead_of_the_default_branch_is_listed_with_its_work() {
        let root = repository("list");
        let main = root.join("demo-api");
        assert_eq!(default_base(&main).as_deref(), Some("origin/trunk"));
        let found = branches(&main).unwrap_or_else(|error| panic!("{error}"));
        // `trunk` is level with its base and clean, so it is not listed.
        assert_eq!(found.len(), 1);
        let branch = &found[0];
        assert_eq!(
            (branch.name.as_str(), branch.base.as_str()),
            ("fix/blank-dates", "origin/trunk")
        );
        assert_eq!((branch.ahead, branch.behind, branch.dirty), (2, 0, Some(1)));
        assert_eq!(
            (branch.added(), branch.removed(), branch.files.len()),
            (3, 0, 2)
        );
        assert!(
            branch
                .worktree
                .as_deref()
                .is_some_and(|tree| tree.ends_with("/blank"))
        );
        let commits = commits(&main, &branch.base, &branch.name).unwrap_or_default();
        let subjects: Vec<&str> = commits
            .iter()
            .map(|commit| commit.subject.as_str())
            .collect();
        assert_eq!(subjects, ["Added notes.", "fix(import): keep blank dates"]);
        assert_eq!(commits[0].email, "tool@example.org");
        let changed = diff(&main, &branch.base, &branch.name, "rows.rs").unwrap_or_default();
        assert!(changed.contains("+fn blank() {}") && !changed.contains("notes.md"));
        assert_eq!(
            identity(&main),
            ("Demo Person".into(), "demo@example.com".into())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Pushed with `git push -u`, a branch tracks its own copy.
    #[test]
    fn a_pushed_branch_stays_listed_while_it_is_checked_out() {
        let root = repository("pushed");
        let main = root.join("demo-api");
        let tree = root.join("blank");
        let run = |folder: &Path, arguments: &[&str]| {
            git(folder, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
        };
        std::fs::remove_file(tree.join("scratch.txt")).unwrap_or_default();
        run(
            &main,
            &[
                "remote",
                "add",
                "origin",
                "git@github.com:cteic/demo-api.git",
            ],
        );
        let copy = "refs/remotes/origin/fix/blank-dates";
        run(&tree, &["update-ref", copy, "HEAD"]);
        run(
            &tree,
            &["branch", "-q", "--set-upstream-to=origin/fix/blank-dates"],
        );
        let listed = || branches(&main).unwrap_or_default();
        let found = listed();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].base.as_str(), found[0].ahead),
            ("origin/trunk", 2)
        );
        // Nobody works on it here any more.
        run(&tree, &["switch", "-q", "--detach"]);
        assert!(listed().is_empty());
        // It has a commit that was not pushed, checked out or not.
        run(&main, &["update-ref", copy, "fix/blank-dates~1"]);
        assert_eq!(listed().len(), 1);
        // Its copy was deleted, as it is after a merge.
        run(&main, &["update-ref", "-d", copy]);
        assert!(listed().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn every_listed_file_has_a_diff_when_it_moved_or_has_an_accent() {
        let root = repository("names");
        let tree = root.join("blank");
        let run = |arguments: &[&str]| {
            git(&tree, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
        };
        // As it was on the base, so git would call it a move.
        std::fs::write(tree.join("rows.rs"), "fn rows() {}\n").unwrap_or_default();
        run(&["mv", "rows.rs", "lines.rs"]);
        for name in ["caf\u{e9}.md", "two words.md", "*.md"] {
            std::fs::write(tree.join(name), "one\n").unwrap_or_default();
        }
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "refactor(import): move rows"]);
        let found = branches(&tree).unwrap_or_default();
        let branch = &found[0];
        let paths: Vec<&str> = branch.files.iter().map(|file| file.path.as_str()).collect();
        for path in ["caf\u{e9}.md", "lines.rs", "rows.rs", "*.md"] {
            assert!(paths.contains(&path), "{path} is not in {paths:?}");
        }
        for path in paths {
            let shown = diff(&tree, &branch.base, &branch.name, path).unwrap_or_default();
            assert!(shown.contains(path), "{path} has no diff");
            assert_eq!(shown.matches("diff --git").count(), 1, "{path}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A read of a real checkout, for a person to run by hand:
    /// `KRANG_REVIEW_LIVE_FOLDER=/path cargo test live_ -- --ignored --nocapture`.
    /// It prints counts and a time only, never a branch name.
    #[test]
    #[ignore = "reads a real checkout: run it by hand with KRANG_REVIEW_LIVE_FOLDER"]
    fn live_checkout_lists_its_branches() {
        let folder = std::env::var("KRANG_REVIEW_LIVE_FOLDER").unwrap_or_default();
        let started = std::time::Instant::now();
        let found = branches(Path::new(&folder)).unwrap_or_else(|error| panic!("{error}"));
        let trees = found
            .iter()
            .filter(|branch| branch.worktree.is_some())
            .count();
        println!(
            "{} branches ahead or unsaved, {trees} checked out, {:.1} s",
            found.len(),
            started.elapsed().as_secs_f32()
        );
    }
}
