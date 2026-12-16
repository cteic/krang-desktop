//! What git counted in a project's repository over a stretch of time.
//!
//! It reads the local repository only: `git log` over every branch, for
//! commits whose author is the repository's configured `user.email`. No
//! network is used.
//!
//! **Who typed a commit cannot be read from its author.** Commits made by
//! an agent are authored as the person, so "the agent's commits" and "the
//! person's commits" look the same. The one thing git does keep is where a
//! commit was made: each worktree has its own reflog. A commit made in a
//! worktree under the project's session folder, which is where the app
//! puts an agent's worktree, is counted as made in a session. That
//! worktree must still be there. Every other commit is not attributed.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use crate::shell::worktree;

/// Counts over a stretch of time. Merge commits are left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counted {
    pub commits: u64,
    /// Different files the commits changed.
    pub files: u64,
    pub added: u64,
    pub removed: u64,
    /// Commits made in a session worktree that is still there. The rest of
    /// `commits` are not attributed to anyone.
    pub in_sessions: u64,
}

impl Counted {
    /// Two counts added. A file changed in both is counted twice.
    pub fn plus(&self, other: &Counted) -> Counted {
        Counted {
            commits: self.commits + other.commits,
            files: self.files + other.files,
            added: self.added + other.added,
            removed: self.removed + other.removed,
            in_sessions: self.in_sessions + other.in_sessions,
        }
    }
}

/// The arguments for the day's commits: `--numstat` with a format that
/// starts each commit with a NUL and its hash. The author is matched as
/// plain text, never as a pattern.
pub fn log_args(author: &str, from: i64, to: i64) -> Vec<String> {
    vec![
        String::from("log"),
        String::from("--all"),
        String::from("--no-merges"),
        String::from("--fixed-strings"),
        format!("--author={author}"),
        format!("--since=@{from}"),
        format!("--until=@{}", to - 1),
        String::from("--numstat"),
        String::from("--format=%x00%H"),
    ]
}

/// Counts what `git log --numstat --format=%x00%H` printed. `sessions`
/// holds the hashes of commits made in session worktrees. A binary file
/// has no line counts and adds none.
pub fn counted(log: &str, sessions: &BTreeSet<String>) -> Counted {
    let mut counted = Counted::default();
    let mut files = BTreeSet::new();
    for commit in log.split('\0').filter(|commit| !commit.trim().is_empty()) {
        let mut lines = commit.lines();
        let hash = lines.next().unwrap_or_default().trim();
        counted.commits += 1;
        if sessions.contains(hash) {
            counted.in_sessions += 1;
        }
        for line in lines {
            let mut parts = line.splitn(3, '\t');
            let (Some(added), Some(removed), Some(file)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            counted.added += added.parse::<u64>().unwrap_or(0);
            counted.removed += removed.parse::<u64>().unwrap_or(0);
            files.insert(file);
        }
    }
    counted.files = files.len() as u64;
    counted
}

/// The commits a worktree's reflog says were made in it, from what
/// `git log -g --format=%H%x09%gs HEAD` printed. A checkout, a reset or a
/// rebase moves `HEAD` and makes no commit there.
pub fn made_here(reflog: &str) -> impl Iterator<Item = &str> {
    reflog.lines().filter_map(|line| {
        let (hash, what) = line.split_once('\t')?;
        what.starts_with("commit").then_some(hash)
    })
}

fn git(dir: &Path, args: &[String]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("git could not be run: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(said.lines().next().unwrap_or("git failed").to_string())
    }
}

/// Counts a project's repository from one moment up to another. An error
/// says why nothing was counted, such as a folder that is not a
/// repository or a repository with no `user.email`.
pub fn read(
    project: &Path,
    from: i64,
    to: i64,
    settings: &worktree::Settings,
) -> Result<Counted, String> {
    let words = |words: &[&str]| {
        words
            .iter()
            .map(|word| word.to_string())
            .collect::<Vec<_>>()
    };
    let author = git(project, &words(&["config", "user.email"]))
        .map_err(|_| String::from("the repository has no user.email"))?;
    let log = git(project, &log_args(author.trim(), from, to))?;
    let mut sessions = BTreeSet::new();
    if log.trim().is_empty() {
        return Ok(Counted::default());
    }
    let folder = worktree::sessions_folder(project, settings)?;
    for entry in worktree::list(project)? {
        if !entry.path.starts_with(&folder) || entry.prunable {
            continue;
        }
        let reflog = words(&["log", "-g", "--format=%H%x09%gs", "HEAD"]);
        if let Ok(reflog) = git(&entry.path, &reflog) {
            sessions.extend(made_here(&reflog).map(String::from));
        }
    }
    Ok(counted(&log, &sessions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_files_and_lines_are_counted_and_a_binary_file_adds_no_lines() {
        let log = "\0aaa\n\n3\t1\tsrc/import.rs\n10\t0\tREADME.md\n\0bbb\n\n-\t-\tlogo.png\n2\t2\tsrc/import.rs\n\0ccc\n";
        let sessions = BTreeSet::from([String::from("bbb")]);
        let counted = counted(log, &sessions);
        assert_eq!((counted.commits, counted.in_sessions), (3, 1));
        assert_eq!((counted.added, counted.removed), (15, 3));
        assert_eq!(counted.files, 3, "import.rs is one file changed twice");
        assert_eq!(super::counted("", &sessions), Counted::default());
    }

    #[test]
    fn only_a_commit_made_in_a_worktree_counts_as_made_there() {
        let reflog = "ccc\tcommit: add the range check\nbbb\tcommit (amend): fix\naaa\treset: moving to HEAD\naaa\tcheckout: moving from main to feat/x\nddd\trebase (finish): returning\n";
        assert_eq!(made_here(reflog).collect::<Vec<_>>(), ["ccc", "bbb"]);
    }

    #[test]
    fn the_author_is_matched_as_text_and_the_day_by_its_seconds() {
        let args = log_args("demo@example.org", 100, 200);
        assert!(args.contains(&String::from("--fixed-strings")));
        assert!(args.contains(&String::from("--author=demo@example.org")));
        assert!(args.contains(&String::from("--since=@100")));
        assert!(args.contains(&String::from("--until=@199")));
        assert!(!args.iter().any(|arg| arg == "fetch" || arg == "pull"));
    }

    fn run(dir: &Path, at: u64, args: &[&str]) {
        let date = format!("@{at} +0000");
        let done = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .unwrap();
        assert!(done.status.success(), "git {args:?} failed");
    }

    /// A made-up repository laid out as `<project>/main` with a session
    /// worktree beside it, read as the pane reads it.
    #[test]
    fn a_real_repository_is_counted_and_a_session_worktree_is_told_apart() {
        let root = std::env::temp_dir().join(format!("krang-gitlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let main = root.join("demo-api/main");
        std::fs::create_dir_all(&main).unwrap();
        let main = main.canonicalize().unwrap();
        let day = 1_772_409_600;
        run(&main, day, &["init", "-q", "-b", "main"]);
        run(&main, day, &["config", "user.email", "demo@example.org"]);
        run(&main, day, &["config", "user.name", "Demo Person"]);
        std::fs::write(main.join("a.txt"), "one\ntwo\n").unwrap();
        run(&main, day + 3600, &["add", "."]);
        run(&main, day + 3600, &["commit", "-q", "-m", "feat: add a"]);
        let session = main.parent().unwrap().join("worktrees/range-check");
        let session_text = session.to_string_lossy().into_owned();
        run(
            &main,
            day + 3700,
            &[
                "worktree",
                "add",
                "-q",
                &session_text,
                "-b",
                "feat/range-check",
            ],
        );
        std::fs::write(session.join("b.txt"), "three\n").unwrap();
        std::fs::write(session.join("a.txt"), "one\n").unwrap();
        run(&session, day + 7200, &["add", "."]);
        run(&session, day + 7200, &["commit", "-q", "-m", "fix: check"]);
        // Someone else's commit, and one of the next day, are left out.
        std::fs::write(main.join("c.txt"), "x\n").unwrap();
        run(&main, day + 7300, &["add", "."]);
        let other = [
            "commit",
            "-q",
            "-m",
            "other",
            "--author=Other <o@example.org>",
        ];
        run(&main, day + 7300, &other);
        std::fs::write(main.join("d.txt"), "x\n").unwrap();
        run(&main, day + 90_000, &["add", "."]);
        run(&main, day + 90_000, &["commit", "-q", "-m", "next day"]);

        let settings = worktree::Settings::default();
        let counted = read(&main, day as i64, day as i64 + 86_400, &settings).unwrap();
        assert_eq!((counted.commits, counted.in_sessions), (2, 1));
        assert_eq!((counted.files, counted.added, counted.removed), (2, 3, 1));
        let quiet = read(&main, 0, 86_400, &settings).unwrap();
        assert_eq!(quiet, Counted::default());
        assert!(read(&root, 0, 1, &settings).is_err(), "not a repository");
        let _ = std::fs::remove_dir_all(&root);
    }
}
