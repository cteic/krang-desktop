//! What the page says is known before a merge. No `git` and no `gh` runs.

use super::facts::{Fact, Local, Source, State};
use super::tests::{PANE, bounds, diff, reading, screen, shows, target};
use super::*;
use crate::app::{Message, ReviewsMessage};
use crate::review::checks::Outcome;
use crate::review::local::Branch;
use crate::review::{Check, CheckState};
use crate::style::Mode;

fn of<'a>(facts: &'a [Fact], name: &str) -> Vec<(State, &'a str)> {
    let named = facts.iter().filter(|fact| fact.name == name);
    named.map(|fact| (fact.state, fact.said.as_str())).collect()
}

fn pull(screen: &mut Screen) -> &mut crate::review::Pull {
    match &mut screen.target.change {
        Work::Pull(pull) => pull,
        Work::Branch(_) => panic!("not a pull request"),
    }
}

fn answered(behind: Result<u32, String>, conflicts: Result<Vec<String>, String>) -> ScreenMessage {
    ScreenMessage::Local(Arc::new(Local {
        base: "origin/trunk".into(),
        behind,
        conflicts,
        checks: None,
    }))
}

/// A local branch on the same diff.
fn branch() -> Screen {
    let branch = Branch {
        dirty: Some(2),
        ..crate::app::reviews::tests::branch()
    };
    let mut target = target();
    target.subject = Subject::Branch(target.folder.clone(), branch.name.clone());
    target.change = Work::Branch(Box::new(branch));
    let mut screen = Screen::new(1, target, None);
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(900.0)));
    let _ = screen.update(PANE, reading(&diff(), "aaaa"));
    screen
}

#[test]
fn a_check_that_gave_no_verdict_is_never_passed() {
    let mut screen = screen(None, &diff());
    let facts = screen.facts();
    assert_eq!(
        of(&facts, "Checks"),
        [
            (State::Bad, "Failed: lint, deploy preview"),
            (State::Unknown, "not finished: unit tests"),
            (State::Unknown, "skipped or ended with no verdict: docs"),
            (State::Known, "Passed: build, CodeRabbit"),
        ]
    );
    // More than were read, and then none at all.
    pull(&mut screen).check_count = 60;
    let facts = screen.facts();
    assert!(of(&facts, "Checks").contains(&(State::Unknown, "54 more checks were not read")));
    pull(&mut screen).checks.clear();
    pull(&mut screen).check_count = 0;
    let facts = screen.facts();
    let none = (State::Unknown, "no check has reported on this commit");
    assert_eq!(of(&facts, "Checks"), [none]);
    assert!(shows(
        &screen,
        "Unknown: no check has reported on this commit"
    ));
    // One that was only skipped has not passed either.
    pull(&mut screen).checks = vec![Check {
        name: "docs".into(),
        state: CheckState::Unknown,
    }];
    let facts = screen.facts();
    assert!(of(&facts, "Checks").iter().all(|it| it.0 == State::Unknown));
}

#[test]
fn it_counts_what_is_unread_and_names_what_it_did_not_look_at() {
    let mut screen = screen(None, &diff());
    let facts = screen.facts();
    assert_eq!(of(&facts, "Changed")[0].1, "3 files, +5 -3");
    let left = (State::Look, "2 of 2 files not marked viewed");
    assert_eq!(of(&facts, "Not read"), [left]);
    let folded = of(&facts, "Folded");
    assert_eq!(folded[0].0, State::Unknown);
    assert!(
        folded[0].1.ends_with("silenced checks: Cargo.lock"),
        "{folded:?}"
    );
    assert_eq!(of(&facts, "Silenced")[0].0, State::Look);
    // GitHub counts more files than the diff has.
    pull(&mut screen).files = 9;
    assert_eq!(of(&screen.facts(), "Not here")[0].0, State::Unknown);
    for _ in 0..2 {
        let at = screen.unread();
        let _ = screen.update(PANE, ScreenMessage::Show(at));
        let _ = screen.update(PANE, ScreenMessage::Act(Act::Viewed));
    }
    let none = (State::Known, "None: you marked every file viewed.");
    assert_eq!(of(&screen.facts(), "Not read"), [none]);
}

#[test]
fn open_threads_are_listed_and_the_ones_not_read_are_counted() {
    let mut screen = screen(None, &diff());
    pull(&mut screen).threads[0].path = "src/rows.rs".into();
    pull(&mut screen).threads[0].line = Some(12);
    pull(&mut screen).thread_count = 70;
    let facts = screen.facts();
    let threads: Vec<&Fact> = facts.iter().filter(|it| it.name == "Threads").collect();
    let Some(Source::Line(at, line)) = threads[0].source else {
        panic!("the thread does not open its line: {:?}", threads[0]);
    };
    let file = &screen.entries[at].file;
    assert_eq!(file.path, "src/rows.rs");
    assert_eq!(file.lines().nth(line).and_then(|it| it.new), Some(12));
    let last = threads[threads.len() - 1];
    assert_eq!(last.state, State::Unknown);
    assert_eq!(last.said, "67 more threads were not read");
    // With none read and none there, it is known that none is open.
    pull(&mut screen).threads.clear();
    pull(&mut screen).thread_count = 0;
    let none = (State::Known, "None is open.");
    assert_eq!(of(&screen.facts(), "Threads"), [none]);
}

#[test]
fn a_conflict_nobody_worked_out_is_unknown_and_never_none() {
    let mut screen = screen(None, &diff());
    pull(&mut screen).mergeable = None;
    pull(&mut screen).behind = false;
    let state = |screen: &Screen, name: &str| of(&screen.facts(), name)[0].0;
    // Git has not answered, and then it could not.
    assert_eq!(state(&screen, "Conflicts"), State::Unknown);
    assert_eq!(state(&screen, "Behind"), State::Unknown);
    let gone = || String::from("bad revision");
    let _ = screen.update(PANE, answered(Err(gone()), Err(gone())));
    assert_eq!(state(&screen, "Conflicts"), State::Unknown);
    assert_eq!(state(&screen, "Behind"), State::Unknown);
    assert!(shows(
        &screen,
        "Not all is known: see Folded, Checks, Conflicts, Behind. Whether to merge is for you to say."
    ));
    // Then it did, and each file that conflicts opens.
    let _ = screen.update(PANE, answered(Ok(3), Ok(vec!["tests/rows.rs".into()])));
    let facts = screen.facts();
    let conflict = facts.iter().find(|it| it.name == "Conflicts").cloned();
    let conflict = conflict.unwrap_or_else(|| panic!("no fact"));
    assert_eq!(conflict.state, State::Bad);
    let at = screen
        .entries
        .iter()
        .position(|it| it.file.path == "tests/rows.rs");
    assert_eq!(conflict.source, at.map(Source::File));
    assert_eq!(
        of(&facts, "Behind"),
        [(
            State::Look,
            "3 commits behind origin/trunk as this Mac last fetched it"
        )]
    );
    let _ = screen.update(PANE, answered(Ok(0), Ok(Vec::new())));
    assert_eq!(state(&screen, "Conflicts"), State::Known);
    assert_eq!(state(&screen, "Behind"), State::Known);
    // What GitHub says wins.
    pull(&mut screen).mergeable = Some(false);
    assert_eq!(state(&screen, "Conflicts"), State::Bad);
}

#[test]
fn a_branch_says_that_nothing_ran_on_github() {
    let mut screen = branch();
    let checks = |screen: &Screen| -> Vec<State> {
        of(&screen.facts(), "Checks")
            .iter()
            .map(|it| it.0)
            .collect()
    };
    assert_eq!(checks(&screen), [State::Unknown, State::Unknown]);
    let outcome = |name, passed| Outcome {
        name,
        passed,
        notes: vec!["8278e78 Added notes.".into()],
    };
    let ran = |checks| {
        ScreenMessage::Local(Arc::new(Local {
            base: "origin/trunk".into(),
            behind: Ok(0),
            conflicts: Ok(Vec::new()),
            checks: Some(checks),
        }))
    };
    let _ = screen.update(PANE, ran(Err("git failed".into())));
    assert_eq!(checks(&screen), [State::Unknown, State::Unknown]);
    let both = vec![outcome("Size", true), outcome("Commit subjects", false)];
    let _ = screen.update(PANE, ran(Ok(both)));
    assert_eq!(checks(&screen), [State::Bad, State::Known, State::Unknown]);
    assert!(shows(
        &screen,
        "Commit subjects failed: 8278e78 Added notes."
    ));
    assert!(shows(&screen, "Passed on this Mac: Size"));
    assert_eq!(of(&screen.facts(), "Unsaved")[0].0, State::Look);
}

#[test]
fn a_press_opens_the_source_and_nothing_offers_a_merge() {
    let mut screen = screen(None, &diff());
    pull(&mut screen).mergeable = Some(true);
    let sent = |screen: &Screen, words: &str| {
        let view = screen.view(PANE, &[], Mode::Dark);
        let mut page = iced_test::simulator(view);
        page.click(words)
            .unwrap_or_else(|_| panic!("no line says {words}"));
        page.into_messages().collect::<Vec<_>>()
    };
    let opens = |messages: &[Message], end: &str| {
        messages.iter().any(|message| {
            matches!(message, Message::Reviews(PANE, ReviewsMessage::Open(url)) if url.ends_with(end))
        })
    };
    assert!(opens(
        &sent(&screen, "Failed: lint, deploy preview"),
        "/checks"
    ));
    assert!(opens(&sent(&screen, "None, GitHub says."), "/41"));
    let unread = sent(&screen, "2 of 2 files not marked viewed");
    assert!(matches!(
        unread.as_slice(),
        [Message::Reviews(
            PANE,
            ReviewsMessage::Screen(1, ScreenMessage::Show(Some(_)))
        )]
    ));
    for words in ["Merge", "Merge it", "Safe to merge", "Ready to merge"] {
        assert!(!shows(&screen, words), "{words}");
    }
    assert!(screen.facts().iter().all(|fact| fact.source.is_some()));
}
