//! Every repository and pull request here is made up. GitHub is the
//! stand-in `scripts/fake-gh`, and nothing here writes to it.

use std::path::{Path, PathBuf};

use super::*;
use crate::review::outcome;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("krang-feedback-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A note on pull request `number` of `repo`, posted on commit `head`.
pub fn posted(repo: &str, number: u32, head: u32, line: u32, text: &str) -> Posted {
    Posted {
        id: id(
            repo,
            number,
            "src/import/rows.rs",
            line,
            text,
            1_772_442_000,
        ),
        repo: repo.into(),
        number,
        title: "Keep rows with a blank date on import".into(),
        url: format!("https://github.com/{repo}/pull/{number}"),
        review_url: format!("https://github.com/{repo}/pull/{number}#pullrequestreview-1"),
        head: format!("{head:040}"),
        path: "src/import/rows.rs".into(),
        old: false,
        start: line,
        end: line,
        text: text.into(),
        label: Label::default(),
        posted_at: 1_772_442_000,
        outcome: Outcome::default(),
        caught_by: Vec::new(),
        issue: None,
        issue_error: None,
    }
}

#[test]
fn a_day_and_a_moment_are_written_in_utc() {
    assert_eq!(date(0), "1970-01-01");
    assert_eq!(moment(1_772_442_000), "2026-03-02T09:00:00Z");
    assert_eq!(date(951_782_400), "2000-02-29");
}

#[test]
fn notes_come_back_as_kept_and_a_torn_line_is_kept_aside() {
    let dir = folder("store");
    assert_eq!(load(&dir), []);
    let first = posted("cteic/demo-api", 41, 41, 88, "Why?");
    assert!(add(&dir, std::slice::from_ref(&first)).is_ok());
    let second = posted("cteic/demo-api", 41, 41, 140, "And here?");
    assert!(add(&dir, std::slice::from_ref(&second)).is_ok());
    assert_eq!(load(&dir), [first.clone(), second.clone()]);
    let changed = change(&dir, |note| {
        if note.id == first.id {
            note.issue = Some("DEMO-20".into());
        }
    });
    assert!(changed.is_ok());
    assert_eq!(load(&dir)[0].issue.as_deref(), Some("DEMO-20"));
    // A line that cannot be read is not written over.
    let file = dir.join(FILE);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(std::fs::write(&file, format!("{text}{{ torn\n")).is_ok());
    assert_eq!(load(&dir).len(), 2);
    assert!(add(&dir, &[posted("cteic/demo-api", 45, 45, 3, "Say so")]).is_ok());
    assert_eq!(load(&dir).len(), 3);
    let aside = std::fs::read_to_string(file.with_extension("unreadable-1"));
    assert!(aside.is_ok_and(|aside| aside.ends_with("{ torn\n")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_finding_within_three_lines_catches_a_note_and_one_further_does_not() {
    let mut notes = vec![
        posted("cteic/demo-api", 41, 41, 88, "Within"),
        posted("cteic/demo-api", 41, 41, 92, "Four away"),
        posted("cteic/demo-api", 41, 41, 85, "Below"),
    ];
    notes[2].old = true;
    let found = [
        Found {
            reviewer: ON_GITHUB,
            path: "src/import/rows.rs".into(),
            line: 85,
        },
        Found {
            reviewer: RUN_HERE,
            path: "src/import/report.rs".into(),
            line: 88,
        },
        Found {
            reviewer: RUN_HERE,
            path: "src/import/rows.rs".into(),
            line: 91,
        },
    ];
    catch(&mut notes, &found);
    assert_eq!(notes[0].caught_by, [ON_GITHUB, RUN_HERE]);
    assert_eq!(notes[1].caught_by, [RUN_HERE]);
    // A note on a removed line is in the old file: no finding is near it.
    assert_eq!(notes[2].caught_by, Vec::<String>::new());
    // Catching twice names the reviewer once.
    catch(&mut notes, &found);
    assert_eq!(notes[0].caught_by.len(), 2);
}

#[test]
fn an_export_writes_csv_and_json_lines_and_drops_other_owners() {
    let dir = folder("export").join("data/feedback");
    let mut kept = posted(
        "cteic/demo-api",
        41,
        41,
        88,
        "Blank ends, \"both\"?\nSee the test.",
    );
    kept.label = Label {
        kind: Kind::FollowUp,
        category: Some(Category::TestGap),
        severity: Some(Severity::High),
    };
    kept.caught_by = vec![ON_GITHUB.into()];
    kept.issue = Some("DEMO-20".into());
    let tide = posted("pete-watters/tide-times", 7, 7, 3, "Round it");
    let outside = posted("acme-labs/ledger-app", 4, 4, 9, "Not ours");
    let odd = posted("cteic", 4, 4, 9, "No name");
    let written = export(&[kept.clone(), outside, tide.clone(), odd], &dir);
    assert_eq!(written.ok(), Some(2));
    let csv = std::fs::read_to_string(dir.join("pr-feedback.csv")).unwrap_or_default();
    let mut rows = csv.lines();
    assert_eq!(rows.next(), Some(COLUMNS.join(",").as_str()));
    assert!(csv.contains(",\"Blank ends, \"\"both\"\"?\nSee the test.\",follow-up,test-gap,high,"));
    assert!(csv.contains(",coderabbit-github,true,DEMO-20\n"));
    assert!(csv.contains(",Round it,fix-now,,,2026-03-02T09:00:00Z,,,,,,,false,\n"));
    assert!(!csv.contains("acme-labs") && !csv.contains("No name"));
    let lines = std::fs::read_to_string(dir.join("pr-feedback.jsonl")).unwrap_or_default();
    let read: Vec<Posted> = lines
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    assert_eq!(read, [kept, tide]);
    let _ = std::fs::remove_dir_all(folder("export"));
}

fn fake() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-gh")
}

/// The stand-in, behind a script that writes down every command it is
/// given.
fn watched(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::create_dir_all(dir);
    let program = dir.join("gh");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$1 $2 $3\" >> '{}'\nexec '{}' \"$@\"\n",
        dir.join("asked").display(),
        fake().display()
    );
    assert!(std::fs::write(&program, script).is_ok());
    let executable = std::fs::Permissions::from_mode(0o755);
    assert!(std::fs::set_permissions(&program, executable).is_ok());
    program
}

#[tokio::test]
async fn an_outcome_is_read_from_github_and_nothing_is_written_there() {
    let dir = folder("outcome");
    let program = watched(&dir);
    let path = std::env::var("PATH").unwrap_or_default();
    let notes = vec![
        // A later commit rewrote line 88, and the thread was answered.
        posted(
            "cteic/demo-api",
            41,
            41,
            88,
            "What keeps a blank end date from the range check?",
        ),
        // Nothing touched line 140. CodeRabbit wrote on line 76.
        posted("cteic/demo-api", 41, 41, 140, "Name the two formats once."),
        posted("cteic/demo-api", 41, 41, 78, "Return before it."),
        posted("cteic/demo-api", 45, 45, 3, "Say what a blank date does."),
        posted("acme-labs/ledger-app", 4, 4, 9, "Never asked"),
    ];
    let read = outcome::read(&program, &path, notes, 1_772_445_600).await;
    let answered = &read[0].outcome;
    assert_eq!(answered.fixed, Some(true));
    assert_eq!(answered.resolved, Some(true));
    assert_eq!(answered.replied, Some(true));
    assert_eq!(answered.merged, Some(false));
    assert_eq!(answered.read_at, Some(1_772_445_600));
    assert_eq!(answered.words(), "fixed, resolved, replied");
    assert_eq!(read[0].caught_by, Vec::<String>::new());
    let untouched = &read[1].outcome;
    assert_eq!(untouched.fixed, Some(false));
    // Its words are not in any thread, so the thread's state is unknown.
    assert_eq!((untouched.resolved, untouched.replied), (None, None));
    assert_eq!(untouched.words(), "open");
    assert_eq!(read[2].caught_by, [ON_GITHUB]);
    assert_eq!(read[3].outcome.merged, Some(true));
    assert_eq!(read[3].outcome.fixed, Some(false));
    assert_eq!(read[4].outcome, Outcome::default());
    assert_eq!(read[4].outcome.words(), "not read yet");
    // Two queries and one compare, all reads.
    let asked = std::fs::read_to_string(dir.join("asked")).unwrap_or_default();
    let asked: Vec<&str> = asked.lines().collect();
    assert_eq!(
        asked,
        [
            "api graphql -f",
            "api -H Accept: application/vnd.github.diff",
            "api graphql -f"
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_outcome_read_holds_no_write() {
    assert!(!outcome::QUERY.contains("mutation"));
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for name in [
        "review/outcome.rs",
        "review/feedback.rs",
        "app/reviews/feedback.rs",
        "work/add.rs",
    ] {
        let text = std::fs::read_to_string(src.join(name)).unwrap_or_default();
        for write in ["POST", "--method", "PATCH", "post::send", "mutation {"] {
            assert!(!text.contains(write), "{name} holds {write}");
        }
    }
}

#[test]
fn the_made_up_notes_for_the_pictures_are_all_read() {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-feedback.jsonl");
    let text = std::fs::read_to_string(kept).unwrap_or_default();
    let dir = folder("pictures");
    assert!(std::fs::create_dir_all(&dir).is_ok());
    assert!(std::fs::write(dir.join(FILE), &text).is_ok());
    let read = load(&dir);
    assert_eq!(read.len(), text.lines().count());
    assert!(read.len() >= 4 && read.iter().all(Posted::allowed));
    let _ = std::fs::remove_dir_all(dir);
}
