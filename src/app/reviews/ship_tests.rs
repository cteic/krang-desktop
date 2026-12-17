//! The pages that commit, push and open a pull request, laid out without a
//! window. Only the last test writes, in a made-up repository of its own.

use std::sync::Arc;

use iced::widget::text_editor::{Action, Edit};

use super::tests::{FOLDER, PANE, branch, click, open_branch, pane, shows};
use super::*;
use crate::review::commit::{Change, Kind, Made};
use crate::review::{commit, propose, push};
use ship::{Done, Shown, Stage, Stopped, barred};

fn send(pane: &mut ReviewsPane, message: ShipMessage) -> Task<Message> {
    let serial = pane.ship.as_ref().map_or(0, |ship| ship.serial);
    pane.update(PANE, ReviewsMessage::Ship(serial, message), Vec::new())
}

fn typed(words: &str) -> ShipMessage {
    let paste = Edit::Paste(Arc::new(words.to_string()));
    ShipMessage::Typed(Action::Edit(paste))
}

fn stage(pane: &ReviewsPane) -> Option<&Stage> {
    pane.ship.as_ref().map(|ship| &ship.stage)
}

fn looked(pane: &mut ReviewsPane, shown: Shown) {
    let _ = send(pane, ShipMessage::Look);
    assert!(matches!(stage(pane), Some(Stage::Looking)));
    let _ = send(pane, ShipMessage::Looked(Arc::new(Ok(shown))));
}

fn change(path: &str, kind: Kind, staged: bool, untracked: bool) -> Change {
    Change {
        path: path.into(),
        kind,
        staged,
        unstaged: !staged,
        untracked,
        barred: None,
    }
}

fn files() -> Vec<Change> {
    let nested = Change {
        barred: Some("a repository of its own"),
        ..change("vendor/kit", Kind::New, false, true)
    };
    vec![
        change("docs/import.md", Kind::Changed, true, false),
        change("scratch.txt", Kind::New, false, true),
        change("src/import/rows.rs", Kind::Changed, false, false),
        nested,
    ]
}

/// The commit page of the open branch, with its files read.
fn committing() -> ReviewsPane {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    let sent = click(&mut pane, "Choose files to commit");
    assert!(matches!(
        sent.as_slice(),
        [ReviewsMessage::Begin(Step::Commit)]
    ));
    let _ = send(&mut pane, ShipMessage::Files(Arc::new(Ok(files()))));
    pane
}

fn ticked(pane: &ReviewsPane) -> Vec<String> {
    let ship = pane.ship.as_ref();
    ship.map_or_else(Vec::new, |ship| ship.ticked.iter().cloned().collect())
}

#[test]
fn a_step_is_offered_only_where_it_may_run_and_says_why_not() {
    let demo = pane().projects[0].repo().cloned();
    let outside = Repo {
        owner: "acme-labs".into(),
        name: "ledger-app".into(),
    };
    let why = |step, branch: &Branch, repo: Option<&Repo>| barred(step, branch, repo);
    let open = branch();
    for step in [Step::Commit, Step::Push, Step::Open] {
        assert_eq!(why(step, &open, demo.as_ref()), None);
    }
    // A local commit is fine anywhere. Nothing leaves for another owner.
    for repo in [Some(&outside), None] {
        assert_eq!(why(Step::Commit, &open, repo), None);
        for step in [Step::Push, Step::Open] {
            assert!(why(step, &open, repo).is_some_and(|why| why.contains("outside")));
        }
    }
    let clean = Branch {
        dirty: Some(0),
        ahead: 0,
        ..branch()
    };
    assert!(why(Step::Commit, &clean, demo.as_ref()).is_some());
    assert!(why(Step::Open, &clean, demo.as_ref()).is_some());
    let away = Branch {
        worktree: None,
        ..branch()
    };
    assert!(why(Step::Commit, &away, demo.as_ref()).is_some());
    let master = Branch {
        name: "master".into(),
        ..branch()
    };
    assert!(why(Step::Push, &master, demo.as_ref()).is_some());
    // The row says so, and its button does nothing.
    let mut pane = pane();
    pane.projects[0].branches = Ok(vec![Branch {
        dirty: Some(0),
        ..branch()
    }]);
    let _ = open_branch(&mut pane);
    assert!(shows(&pane, "To commit: nothing here is unsaved."));
    assert!(click(&mut pane, "Choose files to commit").is_empty());
    let _ = pane.update(PANE, ReviewsMessage::Begin(Step::Commit), Vec::new());
    assert!(pane.ship.is_none());
}

#[test]
fn files_are_chosen_one_by_one_and_staged_ones_are_never_swept_in() {
    let mut pane = committing();
    assert_eq!(ticked(&pane), ["docs/import.md", "src/import/rows.rs"]);
    for words in [
        "Commit to fix/date-range",
        "2 of 4 unsaved files ticked",
        "new, not tracked by git yet",
        "changed, staged",
        "new, not tracked by git yet, not offered: a repository of its own",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    let left = "1 file is staged and not ticked. What was staged before stays staged and is not committed now.";
    assert!(!shows(&pane, left));
    let _ = send(&mut pane, ShipMessage::Tick("docs/import.md".into(), false));
    let _ = send(&mut pane, ShipMessage::Tick("scratch.txt".into(), true));
    assert!(shows(&pane, left));
    assert_eq!(ticked(&pane), ["scratch.txt", "src/import/rows.rs"]);
    // Read again, a file keeps its tick and a new one gets none.
    let mut more = files();
    more.push(change("src/later.rs", Kind::Changed, false, false));
    let _ = send(&mut pane, ShipMessage::Files(Arc::new(Ok(more))));
    assert_eq!(ticked(&pane), ["scratch.txt", "src/import/rows.rs"]);
    // What is past the end of the list is not seen, so it is not ticked.
    let many = (0..ship::MAX_FILES + 5)
        .map(|at| change(&format!("a{at:04}"), Kind::Changed, false, false));
    let _ = click(&mut pane, "Cancel");
    assert!(pane.ship.is_none());
    let _ = pane.update(PANE, ReviewsMessage::Begin(Step::Commit), Vec::new());
    let _ = send(&mut pane, ShipMessage::Files(Arc::new(Ok(many.collect()))));
    assert_eq!(ticked(&pane).len(), ship::MAX_FILES);
    let hidden = "5 more are not listed and not committed: the list stops at 300.";
    assert!(shows(&pane, hidden));
}

#[test]
fn a_commit_is_shown_whole_before_the_button_that_makes_it() {
    let mut pane = committing();
    let _ = send(&mut pane, typed("Added rows."));
    // The press that commits does nothing before the page that shows it.
    let _ = send(&mut pane, ShipMessage::Send);
    assert!(matches!(stage(&pane), Some(Stage::Writing)));
    looked(&mut pane, Shown::Commit(commit::tests::shown()));
    for words in [
        "This is what will be committed",
        "Demo Person <demo@example.com>",
        "fix/date-range",
        "abc1234",
        "pre-commit runs, and may say no",
        "Added rows.\n\nWhy it matters.\n",
        "The first line is not \"type(scope): words\" with no full stop.",
        "src/import/rows.rs",
        "+7 -2",
        "Staged before, and not in this commit",
        "docs/import.md",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    let _ = click(&mut pane, "Back to editing");
    assert!(shows(&pane, "Show what will be committed"));
    looked(&mut pane, Shown::Commit(commit::tests::shown()));
    let _ = click(&mut pane, "Commit this file");
    assert!(matches!(stage(&pane), Some(Stage::Sending)));
    // One press does it once, and it is waited for.
    assert!(!shows(&pane, "Commit this file"));
    let _ = send(&mut pane, ShipMessage::Close);
    assert!(pane.ship.is_some());
    let made = Made {
        hash: "fff9999000".into(),
        subject: "Added rows.".into(),
        files: 1,
        altered: Some("A hook changed the message."),
    };
    let _ = send(
        &mut pane,
        ShipMessage::Sent(Arc::new(Ok(Done::Commit(made)))),
    );
    for words in [
        "fff9999 Added rows.",
        "1 file. It is on this Mac only: nothing was pushed.",
        "A hook changed the message.",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    // The queue is read again, and no other step starts.
    assert!(pane.loading);
    assert!(matches!(stage(&pane), Some(Stage::Done(_))));
    let _ = click(&mut pane, "Back to the queue");
    assert!(pane.ship.is_none());
}

#[test]
fn a_failed_hook_shows_its_words_and_keeps_the_message() {
    let mut pane = committing();
    let _ = send(&mut pane, typed("fix: keep the message"));
    looked(&mut pane, Shown::Commit(commit::tests::shown()));
    let _ = click(&mut pane, "Commit this file");
    let stopped = Stopped {
        why: "Not committed.".into(),
        printed: Some("lint: rows.rs is wrong".into()),
    };
    let _ = send(&mut pane, ShipMessage::Sent(Arc::new(Err(stopped))));
    assert!(shows(&pane, "Not committed.") && shows(&pane, "lint: rows.rs is wrong"));
    let kept = pane.ship.as_ref().map(|ship| ship.words.text());
    assert_eq!(
        kept.as_deref().map(str::trim),
        Some("fix: keep the message")
    );
    assert_eq!(ticked(&pane), ["docs/import.md", "src/import/rows.rs"]);
}

#[test]
fn a_push_shows_the_remote_the_branch_and_the_commits_that_go() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    let sent = click(&mut pane, "Show what a push would send");
    assert!(matches!(
        sent.as_slice(),
        [ReviewsMessage::Begin(Step::Push)]
    ));
    assert!(shows(&pane, "Asking origin what it has..."));
    let failed = ShipMessage::Looked(Arc::new(Err("origin did not answer: no route".into())));
    let _ = send(&mut pane, failed);
    assert!(shows(&pane, "origin did not answer: no route"));
    assert!(shows(&pane, "Ask origin again"));
    looked(&mut pane, Shown::Push(push::tests::shown()));
    for words in [
        "This is what will be pushed",
        "fix/date-range at abc1234",
        "origin, cteic/demo-api on GitHub",
        "git@github.com:cteic/demo-api.git",
        "fix/date-range, a new branch there",
        "1 commit, newest first",
        "fix: keep blank dates",
        "The folder had 3 unsaved files when the queue was read. What is not committed does not go.",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    let _ = click(&mut pane, "Push 1 commit to origin");
    let done = Done::Push("fix/date-range".into(), "cteic/demo-api".into(), 1);
    let _ = send(&mut pane, ShipMessage::Sent(Arc::new(Ok(done))));
    assert!(shows(
        &pane,
        "1 commit of fix/date-range went to cteic/demo-api."
    ));
    assert!(shows(&pane, "No pull request was opened."));
}

#[test]
fn a_pull_request_starts_as_a_draft_with_the_checks_beside_it() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    let _ = click(&mut pane, "Write a pull request");
    let Some(ship) = &pane.ship else {
        panic!("no page opened");
    };
    assert!(ship.draft);
    assert_eq!(
        (ship.title.as_str(), ship.base.as_str()),
        ("fix(import): keep blank dates", "trunk")
    );
    let list = "- fix(import): keep blank dates\n- Added notes.";
    assert_eq!(ship.words.text().trim(), list);
    // A failed check is in sight and stops nothing.
    assert!(shows(&pane, "Before a pull request"));
    assert!(shows(&pane, "     bbb2222 Added notes."));
    looked(&mut pane, Shown::Open(propose::tests::shown()));
    for words in [
        "This is what will be opened",
        "demo-owner",
        "cteic/demo-api on GitHub",
        "fix/date-range into trunk",
        "Draft: nobody is asked to review it yet",
        "Check the date range",
        "Why it matters.",
        // What could not be checked is not said to have passed.
        "The checks did not run: this Mac does not have origin's trunk. Fetch it in a terminal to run them.",
    ] {
        assert!(shows(&pane, words), "nothing reads {words:?}");
    }
    assert!(!shows(&pane, "passed"));
    let _ = click(&mut pane, "Open this draft pull request on GitHub");
    let url = "https://github.com/cteic/demo-api/pull/47";
    let _ = send(
        &mut pane,
        ShipMessage::Sent(Arc::new(Ok(Done::Open(url.into())))),
    );
    let sent = click(&mut pane, "Open on GitHub");
    assert!(matches!(sent.as_slice(), [ReviewsMessage::Open(open)] if open == url));
    assert!(!shows(&pane, "Merge"));
}

#[test]
fn work_that_must_stay_on_this_mac_is_committed_and_not_pushed() {
    let mut pane = pane();
    let _ = open_branch(&mut pane);
    pane.kept_here = Some("Not sent: kept to local models.".into());
    for step in [Step::Push, Step::Open] {
        let _ = pane.update(PANE, ReviewsMessage::Begin(step), Vec::new());
        let _ = send(&mut pane, ShipMessage::Look);
        assert!(shows(&pane, "Not sent: kept to local models."));
        assert!(matches!(stage(&pane), Some(Stage::Writing)));
    }
    // A chat that began after the page was shown counts too.
    pane.kept_here = None;
    looked(&mut pane, Shown::Open(propose::tests::shown()));
    pane.kept_here = Some("Not sent: kept to local models.".into());
    let _ = send(&mut pane, ShipMessage::Send);
    assert!(matches!(stage(&pane), Some(Stage::Writing)));
    let _ = pane.update(PANE, ReviewsMessage::Begin(Step::Commit), Vec::new());
    looked(&mut pane, Shown::Commit(commit::tests::shown()));
    let _ = send(&mut pane, ShipMessage::Send);
    assert!(matches!(stage(&pane), Some(Stage::Sending)));
}

#[test]
fn an_answer_for_a_page_that_was_closed_is_dropped() {
    let mut pane = committing();
    let serial = pane.ship.as_ref().map_or(0, |ship| ship.serial);
    let _ = click(&mut pane, "Cancel");
    let _ = pane.update(PANE, ReviewsMessage::Begin(Step::Push), Vec::new());
    let looked = ShipMessage::Looked(Arc::new(Ok(Shown::Commit(commit::tests::shown()))));
    let _ = pane.update(PANE, ReviewsMessage::Ship(serial, looked), Vec::new());
    assert!(matches!(stage(&pane), Some(Stage::Looking)));
}

#[test]
fn a_step_that_ends_after_its_pane_was_closed_still_says_so() {
    let sent = |sent| ship::late(&ShipMessage::Sent(Arc::new(sent)));
    let pushed = Done::Push("fix/date-range".into(), "cteic/demo-api".into(), 1);
    assert_eq!(
        sent(Ok(pushed)).as_deref(),
        Some("Pushed fix/date-range to cteic/demo-api")
    );
    let stopped = Stopped::from(String::from("Not pushed. origin has moved."));
    assert_eq!(
        sent(Err(stopped)).as_deref(),
        Some("Not pushed. origin has moved.")
    );
    assert_eq!(ship::late(&ShipMessage::Edit), None);
}

/// The messages a task sends, one after another.
fn run(runtime: &tokio::runtime::Runtime, task: Task<Message>) -> Vec<ReviewsMessage> {
    use iced_test::futures::futures::StreamExt;
    use iced_test::runtime::{Action, task::into_stream};
    let Some(stream) = into_stream(task) else {
        return Vec::new();
    };
    let sent = runtime.block_on(stream.collect::<Vec<_>>()).into_iter();
    sent.filter_map(|action| match action {
        Action::Output(Message::Reviews(PANE, message)) => Some(message),
        _ => None,
    })
    .collect()
}

#[test]
fn from_the_row_to_a_commit_in_a_real_repository() {
    let root = crate::review::local::tests::repository("ship");
    let tree = root.join("blank");
    let Ok(runtime) = tokio::runtime::Runtime::new() else {
        panic!("no runtime");
    };
    let mut pane = pane();
    let found = crate::review::local::branches(&tree).unwrap_or_default();
    let name = found[0].name.clone();
    pane.projects[0].branches = Ok(found);
    pane.selected = Some(Selected::Branch(FOLDER.into(), name));
    // Each press is made only when the one before has been answered.
    let mut task = pane.update(PANE, ReviewsMessage::Begin(Step::Commit), Vec::new());
    for press in [ShipMessage::Look, ShipMessage::Send] {
        for message in run(&runtime, task) {
            let _ = pane.update(PANE, message, Vec::new());
        }
        if matches!(press, ShipMessage::Look) {
            assert!(ticked(&pane).is_empty(), "a new file was ticked");
            let _ = send(&mut pane, ShipMessage::Tick("scratch.txt".into(), true));
            let _ = send(&mut pane, typed("docs: keep the scratch"));
        }
        task = send(&mut pane, press);
    }
    for message in run(&runtime, task) {
        let _ = pane.update(PANE, message, Vec::new());
    }
    assert!(matches!(stage(&pane), Some(Stage::Done(Done::Commit(_)))));
    let last = crate::review::local::git(&tree, &["log", "-1", "--format=%s", "--name-only"]);
    let last = last.unwrap_or_default();
    assert_eq!(last, "docs: keep the scratch\n\nscratch.txt\n");
    let _ = std::fs::remove_dir_all(root);
}
