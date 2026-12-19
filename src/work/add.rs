//! Making an issue for a follow-up: a note the person posted to a pull
//! request and marked to be fixed later. It runs `krang issue add` once,
//! after GitHub said the note was posted, and only from that press. The
//! issue is made unapproved, as every new issue is, so no agent can start
//! on it until the owner approves it.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

/// The label every such issue carries.
pub const LABEL: &str = "pr-feedback";

/// The longest title made from a note.
const TITLE_CHARS: usize = 80;

/// The `krang` program: `KRANG_WORK_BIN`, or the first on the path.
pub fn found() -> Option<PathBuf> {
    let path = crate::chat::runner::agent_path(
        dirs::home_dir().as_deref(),
        std::env::var("PATH").ok().as_deref(),
    );
    let named = std::env::var_os(super::ENV_BIN).filter(|value| !value.is_empty());
    super::program(named.map(Into::into), &path)
}

/// The issue's title: the note's first line, cut short. A title never
/// starts with a dash, which `krang` would read as an option.
pub fn title(text: &str, repo: &str, number: u32) -> String {
    let first = text.lines().map(str::trim).find(|line| !line.is_empty());
    let first = first.unwrap_or_default().trim_start_matches('-').trim();
    if first.is_empty() {
        return format!("Follow-up on {repo}#{number}");
    }
    let mut title: String = first.chars().take(TITLE_CHARS).collect();
    if first.chars().count() > TITLE_CHARS {
        title.push_str("...");
    }
    title
}

/// What the issue says: where the note is, and the note.
pub fn description(url: &str, path: &str, line: u32, text: &str) -> String {
    format!("A follow-up from a review note on {url}\n\nFile: {path}, line {line}\n\n{text}")
}

#[derive(Deserialize)]
struct Made {
    #[serde(default)]
    id: String,
}

/// Makes the issue and gives its id. It blocks, so call it off the
/// window's thread. The error is the line `krang` printed. No shell sees
/// the arguments.
pub fn issue(program: &Path, title: &str, description: &str) -> Result<String, String> {
    let output = Command::new(program)
        .args(["issue", "add", title, "--description", description])
        .args(["--label", LABEL, "--json"])
        .output()
        .map_err(|error| format!("start {}: {error}", program.display()))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    if output.status.success() {
        let made = serde_json::from_str::<Made>(&printed).ok();
        let id = made
            .map(|made| made.id)
            .filter(|id| super::write::is_id(id));
        return id.ok_or_else(|| String::from("krang did not say which issue it made"));
    }
    let said = [
        String::from_utf8_lossy(&output.stderr).into_owned(),
        printed.into_owned(),
    ];
    let line = said
        .iter()
        .flat_map(|said| said.lines())
        .find(|line| !line.trim().is_empty());
    Err(match line {
        Some(line) => line.trim().to_string(),
        None => format!("krang issue add failed with {}", output.status),
    })
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::Tracker;
    use super::*;

    #[test]
    fn a_title_is_the_first_line_of_the_note_and_never_an_option() {
        assert_eq!(
            title(
                "\n  Return before the range check.\nMore.",
                "cteic/demo-api",
                41
            ),
            "Return before the range check."
        );
        assert_eq!(title("--status done", "cteic/demo-api", 41), "status done");
        assert_eq!(
            title("  ", "cteic/demo-api", 41),
            "Follow-up on cteic/demo-api#41"
        );
        let long = "a".repeat(100);
        assert_eq!(title(&long, "cteic/demo-api", 41).chars().count(), 83);
    }

    #[test]
    fn an_issue_is_made_once_with_the_label_and_its_id_comes_back() {
        let tracker = Tracker::new("add", "");
        let text = description(
            "https://github.com/cteic/demo-api/pull/41",
            "src/import/rows.rs",
            88,
            "Return before the range check.",
        );
        let made = issue(&tracker.program, "Return before the range check.", &text);
        assert_eq!(made, Ok("DEMO-20".into()));
        let added = tracker.added();
        assert_eq!(added.lines().count(), 1);
        assert!(added.contains("issue add Return before the range check. --description"));
        assert!(added.contains("--label pr-feedback --json"));
    }

    #[test]
    fn what_krang_says_when_it_cannot_is_the_error() {
        let tracker = Tracker::new("add-fail", "FAKE_KRANG_ADD=fail");
        let refused = issue(&tracker.program, "Return early", "words");
        assert_eq!(refused, Err("conflict: the work store is busy".into()));
        assert_eq!(tracker.added(), "");
        let missing = issue(Path::new("/nowhere/krang"), "Return early", "words");
        assert!(missing.is_err_and(|why| why.starts_with("start /nowhere/krang: ")));
    }
}
