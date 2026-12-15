//! Checking in on a queued item the person started by hand: what its
//! folder's git history and its chat say now. It reads and changes
//! nothing, and it asks no network: `git log` only reads the folder.

use std::path::Path;
use std::process::Command;

use super::queue::Started;
use crate::shell::spend::standing::span;

/// The commits a session's folder has gained since the session started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commits {
    pub count: usize,
    /// The subject of the newest.
    pub last: Option<String>,
}

/// The local commits on a folder's current branch made at or after a
/// moment. It blocks, so call it off the window's thread.
pub fn commits_since(folder: &Path, at: u64) -> Result<Commits, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["log", &format!("--since=@{at} +0000"), "--format=%s"])
        .output()
        .map_err(|error| format!("git did not start: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let line = said.lines().next().unwrap_or("git log failed");
        return Err(line.trim().to_string());
    }
    let subjects = String::from_utf8_lossy(&output.stdout);
    Ok(Commits {
        count: subjects.lines().count(),
        last: subjects.lines().next().map(String::from),
    })
}

/// What the chat of a session is doing, when the window has it open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chat {
    Running,
    /// Its last turn failed.
    Failed,
    /// It asked the person something, or waits for a permission.
    Waiting,
    /// Its last turn ended and nothing is asked.
    Finished,
    /// The issue is typed in and was never sent.
    NotSent,
}

/// A chat pane in the window: the folder it works in and its state. The
/// window fills these in, because a pane cannot see the other panes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub directory: String,
    pub chat: Chat,
}

/// The state of the chat that works in a started item's folder.
pub fn chat_of(started: &Started, sessions: &[Session]) -> Option<Chat> {
    let here = |session: &&Session| Path::new(&session.directory) == Path::new(&started.path);
    sessions.iter().find(here).map(|session| session.chat)
}

/// A started item in one line: when it began and where, what git shows,
/// what the tracker says and what the chat is doing. `status` is the
/// issue's status in the tracker, or None when it is no longer open.
pub fn words(
    started: &Started,
    commits: Option<&Result<Commits, String>>,
    chat: Option<Chat>,
    status: Option<&str>,
    now: u64,
) -> String {
    let ago = span(now.saturating_sub(started.at));
    let mut said = vec![match &started.branch {
        Some(branch) => format!("Started {ago} ago on branch {branch}."),
        None => format!("Started {ago} ago in a folder that is no git repository."),
    }];
    match commits {
        Some(Ok(Commits { count: 0, .. })) => said.push(String::from("No commit since.")),
        Some(Ok(Commits { count, last })) => {
            let commits = if *count == 1 { "commit" } else { "commits" };
            // A subject that ends in a full stop gets no second one.
            let last = last.as_deref().unwrap_or_default().trim_end_matches('.');
            said.push(format!("{count} {commits} since, the last: {last}."));
        }
        Some(Err(error)) => said.push(format!("Git could not read it: {error}.")),
        None => {}
    }
    match status {
        Some("in_review") => said.push(String::from("Submitted for your review.")),
        None => said.push(String::from(
            "The tracker no longer lists it as open: done or cancelled.",
        )),
        _ => {}
    }
    said.push(String::from(match chat {
        Some(Chat::Running) => "The chat is running.",
        Some(Chat::Failed) => "The chat's last turn failed.",
        Some(Chat::Waiting) => "The chat waits on you.",
        Some(Chat::Finished) => "The chat's last turn finished.",
        Some(Chat::NotSent) => "The issue is typed into the chat and not sent.",
        None => "No chat is open on its folder.",
    }));
    said.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(branch: Option<&str>) -> Started {
        Started {
            at: 1_772_359_200,
            path: String::from("/Users/demo/src/demo-api-worktrees/demo-12"),
            branch: branch.map(String::from),
        }
    }

    fn git(dir: &Path, at: u64, args: &[&str]) {
        let date = format!("@{at} +0000");
        let ran = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Demo", "-c", "user.email=demo@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output();
        assert!(ran.is_ok_and(|ran| ran.status.success()), "git {args:?}");
    }

    #[test]
    fn git_counts_the_commits_made_since_the_start_and_names_the_last() {
        let dir = std::env::temp_dir().join(format!("krang-checkin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let start = started(None).at;
        git(&dir, start, &["init", "-q", "-b", "trunk"]);
        git(
            &dir,
            start - 3600,
            &["commit", "-q", "--allow-empty", "-m", "before"],
        );
        let none = Commits {
            count: 0,
            last: None,
        };
        assert_eq!(commits_since(&dir, start), Ok(none));
        git(
            &dir,
            start + 60,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "fix: keep blank dates",
            ],
        );
        git(
            &dir,
            start + 120,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "test: cover a blank date",
            ],
        );
        let two = Commits {
            count: 2,
            last: Some(String::from("test: cover a blank date")),
        };
        assert_eq!(commits_since(&dir, start), Ok(two));
        let _ = std::fs::remove_dir_all(&dir);
        // A folder that is gone is an error to show, not zero commits.
        assert!(commits_since(&dir, start).is_err());
    }

    #[test]
    fn a_check_in_says_where_it_started_what_git_shows_and_what_the_chat_does() {
        let now = started(None).at + 6 * 3600;
        let commits = Ok(Commits {
            count: 3,
            last: Some(String::from("fix: keep blank dates")),
        });
        assert_eq!(
            words(
                &started(Some("demo-12-keep-rows")),
                Some(&commits),
                Some(Chat::Waiting),
                Some("in_progress"),
                now
            ),
            "Started 6 h ago on branch demo-12-keep-rows. 3 commits since, the last: fix: keep blank dates. The chat waits on you."
        );
        let one = Ok(Commits {
            count: 1,
            last: Some(String::from("Added notes.")),
        });
        let said = words(&started(Some("b")), Some(&one), None, Some("todo"), now);
        assert!(said.contains(" 1 commit since, the last: Added notes. No chat"));
        let none = Ok(Commits {
            count: 0,
            last: None,
        });
        assert_eq!(
            words(&started(None), Some(&none), None, Some("in_review"), now),
            "Started 6 h ago in a folder that is no git repository. No commit since. Submitted for your review. No chat is open on its folder."
        );
        let failed = Err(String::from("fatal: not a git repository"));
        assert_eq!(
            words(
                &started(Some("b")),
                Some(&failed),
                Some(Chat::Failed),
                None,
                now
            ),
            "Started 6 h ago on branch b. Git could not read it: fatal: not a git repository. The tracker no longer lists it as open: done or cancelled. The chat's last turn failed."
        );
        let rest = [
            (Chat::Running, "The chat is running."),
            (Chat::Finished, "The chat's last turn finished."),
            (
                Chat::NotSent,
                "The issue is typed into the chat and not sent.",
            ),
        ];
        for (chat, said) in rest {
            assert!(
                words(&started(Some("b")), None, Some(chat), Some("todo"), now).ends_with(said)
            );
        }
    }

    #[test]
    fn a_chat_is_matched_to_a_started_item_by_its_folder() {
        let sessions = [
            Session {
                directory: String::from("/Users/demo/src/demo-api"),
                chat: Chat::Running,
            },
            Session {
                directory: String::from("/Users/demo/src/demo-api-worktrees/demo-12/"),
                chat: Chat::Waiting,
            },
        ];
        assert_eq!(chat_of(&started(None), &sessions), Some(Chat::Waiting));
        assert_eq!(chat_of(&started(None), &sessions[..1]), None);
    }
}
