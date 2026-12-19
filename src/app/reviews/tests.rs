//! These tests lay the reviews pane out without a window, with iced's own
//! test simulator, on made-up projects. No `gh` runs. Only the last test runs
//! git, in a made-up repository, and the stand-in for `coderabbit`.

use std::sync::Arc;

use iced_test::simulator;

use super::*;
use crate::review::checks;
use crate::review::local::FileChange;
use crate::review::rabbit::Finding;
use crate::review::tests::pulls;

pub const PANE: u64 = 9;
pub const FOLDER: &str = "/Users/demo/src/demo-api";
const AGENTS: [Agent; 2] = [Agent::Claude, Agent::Codex];

pub fn branch() -> Branch {
    Branch {
        name: "fix/date-range".into(),
        worktree: Some("/Users/demo/src/demo-api-worktrees/blank".into()),
        head: "abc1234def".into(),
        base: "origin/trunk".into(),
        ahead: 2,
        behind: 1,
        files: vec![
            FileChange {
                path: "src/import/rows.rs".into(),
                lines: Some((410, 30)),
            },
            FileChange {
                path: "Cargo.lock".into(),
                lines: Some((900, 2)),
            },
        ],
        dirty: Some(3),
    }
}

fn project(folder: &str, source: Source) -> Project {
    Project {
        folder: folder.into(),
        source,
        branches: Ok(Vec::new()),
        pulls: None,
    }
}

/// A pane that holds made-up work and asked nothing for it: one project
/// with a branch and two pull requests, one outside the namespaces and
/// one with no remote.
pub fn pane() -> ReviewsPane {
    let demo = Repo {
        owner: "cteic".into(),
        name: "demo-api".into(),
    };
    let listing = Listing {
        pulls: pulls(),
        total: 2,
        viewer: "demo-owner".into(),
    };
    ReviewsPane {
        projects: vec![
            Project {
                branches: Ok(vec![branch()]),
                pulls: Some(Ok(listing)),
                ..project(FOLDER, Source::Read(demo))
            },
            project("/Users/demo/src/ledger-app", Source::Outside),
            project("/Users/demo/src/notes", Source::NoRemote),
        ],
        read: Some("09:00".into()),
        ..ReviewsPane::default()
    }
}

pub fn shows(pane: &ReviewsPane, words: &str) -> bool {
    simulator(pane.view(PANE, &AGENTS, style::Mode::Dark))
        .find(words)
        .is_ok()
}

/// Clicks the text that reads `words`, gives the pane every message the
/// click sent, and returns them.
pub fn click(pane: &mut ReviewsPane, words: &str) -> Vec<ReviewsMessage> {
    let mut ui = simulator(pane.view(PANE, &AGENTS, style::Mode::Dark));
    let clicked = ui.click(words);
    assert!(clicked.is_ok(), "nothing to click reads {words:?}");
    let sent: Vec<ReviewsMessage> = ui
        .into_messages()
        .filter_map(|message| match message {
            Message::Reviews(PANE, sent) => Some(sent),
            _ => None,
        })
        .collect();
    for message in &sent {
        let _ = pane.update(PANE, message.clone(), Vec::new());
    }
    sent
}

pub fn open_branch(pane: &mut ReviewsPane) -> Selected {
    let of = Selected::Branch(FOLDER.into(), "fix/date-range".into());
    pane.selected = Some(of.clone());
    let commit = |hash: &str, subject: &str| Commit {
        hash: hash.into(),
        author: "Demo Person".into(),
        email: "demo@example.com".into(),
        subject: subject.into(),
        body: String::new(),
    };
    let commits = vec![
        commit("bbb2222222", "Added notes."),
        commit("aaa1111111", "fix(import): keep blank dates"),
    ];
    let identity = ("Demo Person".to_string(), "demo@example.com".to_string());
    let detail = Detail {
        checks: checks::run(&branch().files, &commits, &identity),
        commits,
        stored: None,
    };
    let _ = pane.update(
        PANE,
        ReviewsMessage::Detail(of.clone(), Arc::new(Ok(detail))),
        Vec::new(),
    );
    of
}

fn findings() -> Vec<Finding> {
    vec![Finding {
        file: "src/import/rows.rs".into(),
        line: Some(88),
        severity: "major".into(),
        text: "A blank date still reaches the range check.".into(),
    }]
}

#[test]
fn local_work_comes_first_then_pull_requests_that_need_the_owner() {
    let pane = pane();
    for words in [
        "Local",
        "GitHub",
        "fix/date-range",
        "2 ahead",
        "1 behind",
        "2 files",
        "+1310 -32",
        "440 lines, over 400",
        "3 unsaved",
        "Read at 09:00",
        "Needs me 1",
        "Drafts 1",
        "All 2",
        "Keep rows with a blank date",
        "failed: lint, deploy preview",
        "1 CodeRabbit, 1 person",
        "2 open",
        "0 ready and waiting for a first review · 1 due a re-review",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    // A quiet draft needs nothing, and no details are open.
    assert!(!shows(&pane, "Count kept rows in the report"));
    assert!(!shows(&pane, "Failing checks"));
    assert_eq!(pane.status_note(), "1 need you");
}

#[test]
fn the_queue_goes_up_a_stack_and_says_how_much_is_read() {
    let mut pane = pane();
    let pull = |number| Selected::Pull("cteic/demo-api".into(), number);
    let read = |files: usize, viewed: usize, head: &str| crate::review::marks::Record {
        tally: crate::review::marks::Tally {
            files,
            viewed,
            ..Default::default()
        },
        head: head.into(),
        ..crate::review::marks::Record::new(Subject::Pull("cteic/demo-api".into(), 41))
    };
    assert!(shows(&pane, "Read fix/date-range, 3 left"));
    pane.projects[0].branches = Ok(Vec::new());
    assert!(shows(&pane, "Read #41, 2 left"));
    // A filter that hides a row does not take it out of the queue.
    assert_eq!(pane.unread(Some(&pull(41)), 1), Some(pull(42)));
    assert_eq!(pane.unread(Some(&pull(42)), -1), Some(pull(41)));
    assert_eq!(pane.unread(Some(&pull(42)), 1), None);
    for (record, words, next) in [
        (read(3, 2, "aaaa1111"), "2 of 3 files read", 41),
        (read(3, 3, "aaaa1111"), "all read", 42),
        (read(3, 3, "older"), "new commits since you read it", 41),
    ] {
        let marks = ReviewsMessage::Marks(Arc::new(vec![record]));
        let _ = pane.update(PANE, marks, Vec::new());
        assert!(shows(&pane, words), "nothing reads {words:?}");
        assert_eq!(pane.unread(None, 1), Some(pull(next)));
    }
    // A press opens the screen, and Escape comes back to the same row.
    click(&mut pane, "Read #41, 2 left");
    assert!(shows(&pane, "Reading the diff..."));
    let back = screen::ScreenMessage::Act(screen::Act::Back);
    let _ = pane.update(PANE, ReviewsMessage::Screen(1, back.clone()), Vec::new());
    assert!(pane.screen.is_none());
    assert_eq!(pane.selected, Some(pull(41)));
    // An answer for a screen that is gone does nothing.
    let _ = pane.update(PANE, ReviewsMessage::Screen(1, back), Vec::new());
}

#[test]
fn a_project_outside_the_namespaces_is_named_and_nothing_else_is_shown() {
    let pane = pane();
    assert!(shows(&pane, "ledger-app"));
    assert!(shows(&pane, "not shown: outside your two namespaces"));
    assert!(shows(&pane, "not shown: no origin remote"));
    // Neither is in the Local section: only its one project is.
    assert!(shows(&pane, "~/src/demo-api") || shows(&pane, FOLDER));
    assert_eq!(pane.projects[1].repo(), None);
}

#[test]
fn a_branch_with_an_open_pull_request_is_not_local_work() {
    let mut pane = pane();
    let mut opened = branch();
    opened.name = "feat/import-report".into();
    if let Ok(branches) = &mut pane.projects[0].branches {
        branches.push(opened);
    }
    assert!(shows(&pane, "fix/date-range"));
    assert!(!shows(&pane, "feat/import-report"));
    assert!(shows(
        &pane,
        "1 more branch has an open pull request and is listed below."
    ));
    // Until GitHub has answered, every branch is listed.
    pane.projects[0].pulls = None;
    assert!(shows(&pane, "feat/import-report"));
}

#[test]
fn each_filter_lists_what_it_names() {
    let mut pane = pane();
    let sent = click(&mut pane, "All 2");
    assert!(matches!(
        sent.as_slice(),
        [ReviewsMessage::Filter(Filter::All)]
    ));
    assert!(shows(&pane, "Count kept rows in the report"));
    let _ = click(&mut pane, "Drafts 1");
    assert!(!shows(&pane, "Keep rows with a blank date"));
    assert!(shows(&pane, "Count kept rows in the report"));
}

#[test]
fn an_open_pull_request_shows_what_to_fix_and_offers_only_safe_actions() {
    let mut pane = pane();
    let sent = click(&mut pane, "Keep rows with a blank date");
    assert!(
        matches!(sent.as_slice(), [ReviewsMessage::Select(Selected::Pull(slug, 41))] if slug == "cteic/demo-api")
    );
    for words in [
        "Stack, in landing order: #41, #42",
        "Failing checks",
        "•  lint",
        "Unresolved threads, by file",
        "•  line 88 · CodeRabbit: Potential issue | Major / A blank date still fails the range check.",
        "The newest commit is dated after the newest review, so a re-review is due.",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    let sent = click(&mut pane, "Copy branch name");
    assert!(
        matches!(sent.as_slice(), [ReviewsMessage::Copy(branch)] if branch == "fix/blank-dates")
    );
    let sent = click(&mut pane, "Open on GitHub");
    assert!(
        matches!(sent.as_slice(), [ReviewsMessage::Open(url)] if url.ends_with("/demo-api/pull/41"))
    );
    let sent = click(&mut pane, "Start with Codex");
    assert!(matches!(
        sent.as_slice(),
        [ReviewsMessage::Start(Agent::Codex)]
    ));
    for write in ["Mark ready", "Reply", "Resolve", "Merge", "Request review"] {
        assert!(!shows(&pane, write), "the pane offers {write}");
    }
    let _ = click(&mut pane, "#41");
    assert!(!shows(&pane, "Failing checks"));
}

#[test]
fn an_open_branch_shows_its_commits_its_files_and_each_check() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    for words in [
        "Commits, newest first",
        "fix(import): keep blank dates",
        "Before a pull request",
        "     440 changed lines, limit 400",
        "     bbb2222 Added notes.",
        "Changed files, against origin/trunk",
        "+410 -30",
        "Review locally",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    // No findings yet, so there is no chat to start on them.
    assert!(!shows(&pane, "Start with Codex"));
    let diff = "@@ -1 +1,2 @@\n fn rows() {}\n+fn blank() {}";
    pane.diff = Some(("Cargo.lock".into(), Some(Ok(diff.into()))));
    assert!(shows(&pane, "Hide diff") && shows(&pane, diff));
}

#[test]
fn the_first_review_in_a_project_says_what_is_sent_and_waits_for_a_yes() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    assert!(!shows(&pane, local_view::SENDS));
    let sent = click(&mut pane, "Review locally");
    assert!(matches!(sent.as_slice(), [ReviewsMessage::Review]));
    assert!(pane.reviewing.is_none() && pane.agreed.is_empty());
    assert!(shows(&pane, local_view::SENDS));
    let sent = click(&mut pane, "Send the diff and review");
    assert!(matches!(sent.as_slice(), [ReviewsMessage::ConfirmReview]));
    assert!(pane.reviewing.is_some());
    assert_eq!(pane.agreed, [FOLDER]);
    assert!(shows(
        &pane,
        "Reviewing. It usually takes 2 to 6 minutes and can take 15."
    ));
    let sent = click(&mut pane, "Stop");
    assert!(matches!(sent.as_slice(), [ReviewsMessage::Stop]));
    assert!(pane.reviewing.is_none());
    assert!(shows(
        &pane,
        "Stopped. CodeRabbit discards a review that is stopped."
    ));
    // Agreed once, the next click starts at once.
    let _ = click(&mut pane, "Review locally");
    assert!(pane.reviewing.is_some() && !shows(&pane, local_view::SENDS));
}

#[test]
fn findings_are_listed_by_file_marked_stale_when_the_branch_moves_and_start_a_chat() {
    let mut pane = pane();
    let of = open_branch(&mut pane);
    let reviewed =
        |head: &str| ReviewsMessage::Reviewed(of.clone(), head.into(), Arc::new(Ok(findings())));
    let _ = pane.update(PANE, reviewed("abc1234def"), Vec::new());
    assert!(shows(
        &pane,
        "•  line 88 · major: A blank date still reaches the range check."
    ));
    assert!(
        pane.stored()
            .is_some_and(|stored| stored.head == branch().head)
    );
    let sent = click(&mut pane, "Start with Claude Code");
    assert!(matches!(
        sent.as_slice(),
        [ReviewsMessage::Start(Agent::Claude)]
    ));
    // The same findings, run on an older commit.
    let _ = pane.update(PANE, reviewed("0001111222"), Vec::new());
    let stale = pane.stored().map(|stored| stored.head != branch().head);
    assert_eq!(stale, Some(true));
    let failed = ReviewsMessage::Reviewed(
        of,
        String::new(),
        Arc::new(Err("Review limit reached.".into())),
    );
    let _ = pane.update(PANE, failed, Vec::new());
    assert!(shows(&pane, "Review limit reached."));
}

#[test]
fn reviews_left_are_shown_as_read_and_a_failed_read_says_so() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    assert!(shows(&pane, "Reviews left: reading..."));
    pane.usage = Some((Ok("7 of 10 included reviews left".into()), "09:05".into()));
    assert!(shows(
        &pane,
        "7 of 10 included reviews left · read at 09:05"
    ));
    pane.usage = Some((Err("not signed in".into()), "09:06".into()));
    assert!(shows(&pane, "Reviews left: not read (not signed in)"));
}

#[test]
fn a_failed_read_of_github_says_so_under_its_project() {
    let mut pane = pane();
    pane.projects[0].pulls = Some(Err("gh did not answer in 30 seconds".into()));
    assert!(shows(
        &pane,
        "GitHub did not answer: gh did not answer in 30 seconds"
    ));
    let sent = click(&mut pane, "Refresh");
    assert!(matches!(sent.as_slice(), [ReviewsMessage::Refresh]));
    assert_eq!(pane.status_note(), "Loading");
}

#[test]
fn only_the_branch_on_show_is_sent_for_review() {
    let root = crate::review::local::tests::repository("sent");
    let tree = root.join("blank");
    let found = crate::review::local::branches(&tree).unwrap_or_default();
    let branch = found[0].clone();
    let fake = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-coderabbit");
    let Ok(runtime) = tokio::runtime::Runtime::new() else {
        panic!("no runtime");
    };
    let send = |branch: &Branch| {
        let sent = update::run(Some(fake.clone()), tree.clone(), branch.clone());
        runtime.block_on(sent)
    };
    assert_eq!(send(&branch).map(|found| found.len()), Ok(3));

    // A commit was made since the branch was read.
    let git = |arguments: &[&str]| crate::review::local::git(&tree, arguments);
    assert!(git(&["commit", "-q", "--allow-empty", "-m", "wip"]).is_ok());
    let refused = send(&branch).unwrap_err();
    assert!(refused.contains("fix/blank-dates has moved"), "{refused}");
    // Another branch is checked out there, and then none.
    assert!(git(&["switch", "-q", "-c", "feat/payroll"]).is_ok());
    let refused = send(&branch).unwrap_err();
    assert!(refused.contains("now has feat/payroll"), "{refused}");
    assert!(git(&["switch", "-q", "--detach"]).is_ok());
    assert!(send(&branch).unwrap_err().contains("now has no branch"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_next_review_opens_side_by_side_when_the_last_one_was() {
    let mut pane = pane();
    let row = open_branch(&mut pane);
    let _ = pane.update(PANE, ReviewsMessage::Read(row.clone()), Vec::new());
    let serial = pane.screen.as_ref().map(|screen| screen.serial);
    let serial = serial.unwrap_or_else(|| panic!("no screen opened"));
    let split = screen::ScreenMessage::Act(screen::Act::Split);
    let _ = pane.update(PANE, ReviewsMessage::Screen(serial, split), Vec::new());
    let _ = pane.update(PANE, ReviewsMessage::Read(row), Vec::new());
    let next = pane
        .screen
        .as_ref()
        .map(|screen| (screen.serial, screen.split));
    assert_eq!(next, Some((serial + 1, Some(true))));
}

/// A note posted on pull request `number`, as PR feedback keeps it.
fn posted(
    repo: &str,
    number: u32,
    line: u32,
    kind: crate::review::feedback::Kind,
) -> crate::review::feedback::Posted {
    use crate::review::feedback::{self, Category, Label, Outcome, Posted};
    let text = format!("Return before the range check on {line}.");
    Posted {
        id: feedback::id(
            repo,
            number,
            "src/import/rows.rs",
            line,
            &text,
            1_772_442_000,
        ),
        repo: repo.into(),
        number,
        title: format!("Pull request {number}"),
        url: format!("https://github.com/{repo}/pull/{number}"),
        review_url: String::new(),
        head: format!("{number:040}"),
        path: "src/import/rows.rs".into(),
        old: false,
        start: line,
        end: line,
        text,
        label: Label {
            kind,
            category: Some(Category::Bug),
            severity: None,
        },
        posted_at: 1_772_442_000,
        outcome: Outcome::default(),
        caught_by: Vec::new(),
        issue: None,
        issue_error: None,
    }
}

#[test]
fn the_feedback_tab_lists_posted_notes_filters_them_and_exports_them() {
    use super::feedback::FeedbackMessage as Said;
    use crate::review::feedback::{self, Kind, ON_GITHUB};
    let dir = std::env::temp_dir().join(format!("krang-pane-feedback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut caught = posted("cteic/demo-api", 41, 88, Kind::FollowUp);
    caught.caught_by = vec![ON_GITHUB.into()];
    caught.issue = Some("DEMO-20".into());
    let notes = [
        caught,
        posted("cteic/demo-api", 41, 140, Kind::FixNow),
        posted("pete-watters/tide-times", 99, 7, Kind::FixNow),
    ];
    assert!(feedback::add(&dir, &notes).is_ok());
    let mut pane = pane();
    pane.state = Some(dir.clone());
    let say = |pane: &mut ReviewsPane, said: Said| {
        let _ = pane.update(PANE, ReviewsMessage::Feedback(said), Vec::new());
    };
    let asking = "3 notes posted · Asking GitHub what became of them...";
    assert!(!shows(&pane, asking));
    say(&mut pane, Said::Show);
    assert!(shows(&pane, asking));
    assert!(shows(&pane, "Follow-up DEMO-20"));
    assert!(shows(&pane, "caught by CodeRabbit on GitHub"));
    assert!(shows(&pane, "AI missed it"));
    assert!(shows(&pane, "not read yet"));
    assert!(shows(&pane, "src/import/rows.rs, line 140"));
    say(&mut pane, Said::Kind(Some(Kind::FollowUp)));
    assert!(!shows(&pane, "src/import/rows.rs, line 140"));
    assert!(shows(&pane, "src/import/rows.rs, line 88"));
    say(&mut pane, Said::Kind(None));
    say(
        &mut pane,
        Said::Repo(Some("pete-watters/tide-times".into())),
    );
    assert!(!shows(&pane, "src/import/rows.rs, line 88"));
    assert!(shows(&pane, "Pull request 99"));
    // A queue filter goes back to the queue.
    let _ = pane.update(PANE, ReviewsMessage::Filter(Filter::All), Vec::new());
    assert!(!shows(&pane, asking));
    say(&mut pane, Said::Show);
    // The export goes to the folder typed, and makes it.
    let out = dir.join("export/feedback");
    say(&mut pane, Said::Folder(out.display().to_string()));
    say(&mut pane, Said::Export);
    let csv = std::fs::read_to_string(out.join("pr-feedback.csv")).unwrap_or_default();
    assert_eq!(csv.lines().count(), 4);
    assert!(out.join("pr-feedback.jsonl").is_file());
    let wrote = format!("Wrote 3 notes to {} as CSV and JSONL.", out.display());
    assert!(shows(&pane, &wrote));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_feedback_row_opens_its_review_at_the_line_or_else_github() {
    use super::feedback::FeedbackMessage as Said;
    use crate::review::feedback::{self, Kind};
    let dir = std::env::temp_dir().join(format!("krang-pane-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open = posted("cteic/demo-api", 41, 88, Kind::FixNow);
    let gone = posted("cteic/demo-api", 99, 3, Kind::FixNow);
    assert!(feedback::add(&dir, &[open.clone(), gone.clone()]).is_ok());
    let mut pane = pane();
    pane.state = Some(dir.clone());
    let _ = pane.update(PANE, ReviewsMessage::Feedback(Said::Show), Vec::new());
    let _ = pane.update(
        PANE,
        ReviewsMessage::Feedback(Said::Open(gone.id)),
        Vec::new(),
    );
    assert!(
        pane.screen.is_none(),
        "a pull request not in the queue opens on GitHub"
    );
    let _ = pane.update(
        PANE,
        ReviewsMessage::Feedback(Said::Open(open.id)),
        Vec::new(),
    );
    let place = pane
        .screen
        .as_ref()
        .map(|screen| (screen.record.file.clone(), screen.record.line));
    assert_eq!(place, Some((Some("src/import/rows.rs".into()), 88)));
    let _ = std::fs::remove_dir_all(dir);
}
