//! The one thing the app writes to the tracker: an issue's status, when
//! the person ticks the issue off in the dashboard, or undoes that. In
//! this tracker only the owner may mark work done, so nothing but a press
//! in the window may lead here: no `kd` command, tool, agent or timer. The
//! tests at the end hold the rest of the source to that.

use std::path::Path;
use std::process::Command;

/// The longest id the app passes on.
const ID_CHARS: usize = 40;

/// The statuses the tracker has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Backlog,
    Todo,
    InProgress,
    InReview,
    Done,
    Cancelled,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::Backlog,
        Status::Todo,
        Status::InProgress,
        Status::InReview,
        Status::Done,
        Status::Cancelled,
    ];

    /// The tracker's own word for it.
    pub fn word(self) -> &'static str {
        match self {
            Status::Backlog => "backlog",
            Status::Todo => "todo",
            Status::InProgress => "in_progress",
            Status::InReview => "in_review",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.word() == word)
    }

    /// Whether leaving this status ends an agent's claim. Going back to it
    /// does not bring the claim back.
    pub fn holds_claim(self) -> bool {
        matches!(self, Status::InProgress | Status::InReview)
    }
}

/// Whether a text has the shape of an issue's id, such as `DEMO-12`. An id
/// comes from what a program printed, so it is checked before it becomes
/// an argument: one that starts with a dash would be read as an option.
pub fn is_id(text: &str) -> bool {
    let Some((prefix, number)) = text.rsplit_once('-') else {
        return false;
    };
    text.len() <= ID_CHARS
        && prefix.starts_with(|c: char| c.is_ascii_alphabetic())
        && prefix.chars().all(|c| c.is_ascii_alphanumeric())
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Sets one issue's status. It blocks, so call it off the window's thread.
/// The error is the line the tracker printed. No shell sees the arguments.
pub fn set(program: &Path, id: &str, status: Status) -> Result<(), String> {
    if !is_id(id) {
        return Err(String::from(
            "the issue's id has a form the app does not know",
        ));
    }
    let output = Command::new(program)
        .args(["issue", "set", id, "--status", status.word()])
        .output()
        .map_err(|error| format!("start {}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let said =
        [output.stderr, output.stdout].map(|said| String::from_utf8_lossy(&said).into_owned());
    let line = said
        .iter()
        .flat_map(|said| said.lines())
        .find(|line| !line.trim().is_empty());
    Err(match line {
        Some(line) => line.trim().to_string(),
        None => format!("krang issue set failed with {}", output.status),
    })
}

#[cfg(test)]
pub mod tests {
    use std::path::PathBuf;

    use super::super::{Issue, fetch};
    use super::*;

    /// `scripts/fake-krang` over a copy of its made-up issues that a test
    /// may write to. The folder goes when the test ends.
    pub struct Tracker {
        dir: PathBuf,
        pub program: PathBuf,
    }

    impl Tracker {
        /// `also` is more of the fake's variables, as a shell writes them.
        pub fn new(name: &str, also: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir =
                std::env::temp_dir().join(format!("krang-tracker-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let program = dir.join("krang");
            let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-krang");
            let script = format!(
                "#!/bin/sh\n{also} FAKE_KRANG_DIR='{}' exec '{}' \"$@\"\n",
                dir.display(),
                fake.display()
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self { dir, program }
        }

        pub fn open(&self) -> Vec<Issue> {
            fetch(&self.program).unwrap()
        }

        /// Each `issue add` the fake was given, one line each.
        pub fn added(&self) -> String {
            std::fs::read_to_string(self.dir.join("added")).unwrap_or_default()
        }
    }

    impl Drop for Tracker {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn a_status_is_written_and_a_claim_that_ends_stays_ended() {
        let tracker = Tracker::new("set", "");
        let find = |id: &str| tracker.open().into_iter().find(|issue| issue.id == id);
        assert_eq!(set(&tracker.program, "DEMO-16", Status::Done), Ok(()));
        assert_eq!(find("DEMO-16"), None);
        assert_eq!(tracker.open().len(), 6);
        assert_eq!(set(&tracker.program, "DEMO-16", Status::Backlog), Ok(()));
        assert_eq!(
            find("DEMO-16").map(|issue| issue.status),
            Some("backlog".into())
        );
        let before = find("DEMO-9").and_then(|issue| issue.claimed_by);
        assert_eq!(before.as_deref(), Some("codex"));
        assert_eq!(set(&tracker.program, "DEMO-9", Status::Cancelled), Ok(()));
        assert_eq!(set(&tracker.program, "DEMO-9", Status::InProgress), Ok(()));
        let after = find("DEMO-9").map(|issue| (issue.status, issue.claimed_by));
        assert_eq!(after, Some(("in_progress".into(), None)));
        let refused = set(&tracker.program, "DEMO-99", Status::Done);
        assert_eq!(refused, Err("not_found: no issue DEMO-99".into()));
    }

    #[test]
    fn only_an_id_is_passed_on() {
        for id in ["DEMO-12", "CTE-1", "a2-7"] {
            assert!(is_id(id), "{id}");
        }
        let long = format!("DEMO-{}", "1".repeat(ID_CHARS));
        for id in [
            "",
            "DEMO",
            "DEMO-",
            "-12",
            "--status-1",
            "DEMO-1;ls",
            "DEMO 1",
            "DEMO-1\n",
            "../A-1",
            &long,
        ] {
            assert!(!is_id(id), "{id:?}");
            // `/usr/bin/true` says yes to anything, so only the check says no.
            assert!(set(Path::new("/usr/bin/true"), id, Status::Done).is_err());
        }
    }

    fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                found.push(path);
            }
        }
    }

    /// The files that may name the write are this one and the dashboard's.
    /// The `kd` tools, the chats, the timers and the plan are all elsewhere.
    #[test]
    fn nothing_but_the_dashboard_can_reach_the_write() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 50);
        for file in files {
            let name = file
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let text = std::fs::read_to_string(&file).unwrap();
            let names = [
                "work::write",
                "write::set",
                "write::Status",
                "DeskMessage",
                "\"set\", ",
            ];
            let reaches = names.iter().any(|name| text.contains(name));
            let allowed = name == "work/write.rs" || name.starts_with("app/dashboard");
            assert!(allowed || !reaches, "{name} names the tracker write");
        }
    }

    #[test]
    fn no_kd_tool_or_command_changes_an_issue() {
        for tool in crate::kd::mcp::tools() {
            let name = tool["name"].as_str().unwrap_or_default();
            let takes = tool["inputSchema"]["properties"].to_string();
            for word in ["issue", "status", "cancelled", "krang"] {
                assert!(!name.contains(word) && !takes.contains(word), "{tool}");
            }
        }
        let here = Path::new("/work/demo");
        for line in [
            "issue set DEMO-1 --status done",
            "set DEMO-1 done",
            "done DEMO-1",
            "cancel DEMO-1",
            "undo",
        ] {
            let words: Vec<String> = line.split(' ').map(String::from).collect();
            assert!(crate::kd::cli::parse(&words, here).is_err(), "kd {line}");
        }
    }
}
