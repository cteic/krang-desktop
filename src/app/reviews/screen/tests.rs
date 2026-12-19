//! The review screen on a made-up diff, laid out without a window. No
//! `gh` runs, and nothing is posted.

use iced::advanced::renderer::Headless;
use iced::mouse::{Cursor, Event::CursorMoved};
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::user_interface::{Cache, UserInterface};
use iced_test::simulator;

use super::*;
use crate::chat::Agent;
use crate::review::diff::{parse, tests::TWO_HUNKS};
use crate::review::tests::pulls;
use crate::style::{self, Mode};

pub const PANE: u64 = 9;

pub fn bounds(width: f32) -> Rectangle {
    Rectangle::new(iced::Point::ORIGIN, iced::Size::new(width, 600.0))
}

/// A second file and a lock file after the first.
pub fn diff() -> String {
    let second = "diff --git a/tests/rows.rs b/tests/rows.rs\n--- a/tests/rows.rs\n+++ \
                  b/tests/rows.rs\n@@ -1 +1,2 @@\n #[test]\n+#[ignore]\n";
    let lock = "diff --git a/Cargo.lock b/Cargo.lock\n--- a/Cargo.lock\n+++ b/Cargo.lock\n@@ -1 +1 @@\n-a\n+b\n";
    format!("{lock}{TWO_HUNKS}{second}")
}

pub fn reading(printed: &str, head: &str) -> ScreenMessage {
    ScreenMessage::Read(Arc::new(Ok(Reading {
        files: parse(printed),
        head: head.into(),
        remote: false,
    })))
}

pub fn target() -> Target {
    let pull = pulls().remove(0);
    Target {
        subject: Subject::Pull("cteic/demo-api".into(), pull.number),
        folder: "/Users/demo/src/demo-api".into(),
        repo: Some(Repo {
            owner: "cteic".into(),
            name: "demo-api".into(),
        }),
        change: Work::Pull(Box::new(pull)),
        viewer: "demo-owner".into(),
        place: Some((1, 2)),
        read: Some("09:00".into()),
        worktree: None,
    }
}

pub fn screen(state: Option<PathBuf>, printed: &str) -> Screen {
    let mut screen = Screen::new(1, target(), state);
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(900.0)));
    let _ = screen.update(PANE, reading(printed, "aaaa"));
    screen
}

fn press(screen: &mut Screen, act: Act) -> Then {
    screen.update(PANE, ScreenMessage::Act(act)).1
}

pub fn shows(screen: &Screen, words: &str) -> bool {
    let view = screen.view(PANE, &[Agent::Claude], Mode::Dark);
    simulator(view).find(words).is_ok()
}

fn on_show(screen: &Screen) -> Option<&str> {
    screen.entry().map(|entry| entry.file.path.as_str())
}

#[test]
fn it_says_what_is_left_and_folds_what_nobody_wrote() {
    let mut screen = screen(None, &diff());
    assert_eq!(
        screen.progress(),
        "0 of 2 files viewed, 0 of 6 lines · 1 folded, not counted"
    );
    assert!(shows(&screen, "1 of 2 in its stack"));
    assert!(shows(&screen, "Worth a second look"));
    press(&mut screen, Act::File(1));
    assert_eq!(on_show(&screen), Some("src/rows.rs"));
    // The keys start on the first change.
    assert!(screen.changes(screen.page.cursor));
    press(&mut screen, Act::File(1));
    press(&mut screen, Act::File(1));
    assert_eq!(on_show(&screen), Some("Cargo.lock"));
    assert!(shows(&screen, "Lock file"));
    press(&mut screen, Act::Open);
    assert!(!shows(&screen, "Show it"));
}

#[test]
fn viewed_goes_on_to_the_next_file_and_ends_where_the_next_step_is() {
    let mut screen = screen(None, &diff());
    press(&mut screen, Act::File(1));
    press(&mut screen, Act::Viewed);
    assert_eq!(on_show(&screen), Some("tests/rows.rs"));
    assert_eq!((screen.tally().viewed, screen.tally().read), (1, 5));
    press(&mut screen, Act::Viewed);
    assert_eq!(on_show(&screen), None);
    assert!(screen.tally().done());
    assert!(shows(&screen, "You have viewed every file."));
    assert_eq!(press(&mut screen, Act::Pull(1)), Then::Move(1));
    assert_eq!(press(&mut screen, Act::Back), Then::Leave);
}

#[test]
fn the_place_is_kept_and_a_file_that_changed_says_so() {
    let dir = std::env::temp_dir().join(format!("krang-screen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut first = screen(Some(dir.clone()), &diff());
    press(&mut first, Act::File(1));
    press(&mut first, Act::Viewed);
    drop(first);
    // One more line came into the file that was viewed.
    let later = diff().replace("@@ -10,4 +10,5 @@", "@@ -10,4 +10,6 @@");
    let later = later.replace("+let c = 3;\n", "+let c = 3;\n+let new = 4;\n");
    let mut again = screen(Some(dir.clone()), &later);
    assert_eq!(on_show(&again), Some("tests/rows.rs"));
    assert_eq!(again.entries[0].mark, Mark::Changed);
    press(&mut again, Act::File(-1));
    assert!(shows(&again, "changed since you viewed it: 1 new"));
    press(&mut again, Act::Since);
    assert!(shows(&again, "1 part you have read is hidden"));
    assert_eq!(
        again.fresh(),
        Some(&[false, false, false, true, false, false][..])
    );
    // The keys stop only at what is new.
    assert_eq!(again.number(again.page.cursor), Some((false, 13)));
    again.page.cursor = 0;
    press(&mut again, Act::Change(1));
    assert_eq!(again.number(again.page.cursor), Some((false, 13)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_diff_opens_side_by_side_where_there_is_room() {
    let mut screen = screen(None, &diff());
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(1400.0)));
    assert!(screen.splits(), "a wide pane has room for both");
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(1000.0)));
    assert!(
        !screen.splits(),
        "with the files beside it, too few characters fit"
    );
    press(&mut screen, Act::Files);
    assert!(screen.splits(), "with the files hidden, both sides fit");
    press(&mut screen, Act::Files);
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(500.0)));
    assert!(!screen.splits(), "a narrow pane opens as one column");
    // The person's choice then holds at any width.
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(1400.0)));
    press(&mut screen, Act::Split);
    assert!(!screen.splits());
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(500.0)));
    press(&mut screen, Act::Split);
    assert!(screen.splits());
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(1400.0)));
    assert!(screen.splits());
}

#[test]
fn two_versions_show_side_by_side_at_any_width() {
    let mut screen = screen(None, &diff());
    press(&mut screen, Act::File(1));
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(500.0)));
    assert!(
        shows(&screen, "Side by side"),
        "offered in a narrow pane too"
    );
    let one = screen.columns();
    press(&mut screen, Act::Split);
    assert!(screen.splits());
    assert!(screen.columns() < one, "each side wraps sooner");
    let _ = screen.update(PANE, ScreenMessage::Bounds(bounds(1400.0)));
    assert!(screen.splits());
    // A narrow pane shows the list or the diff, never both.
    assert!(shows(&screen, "What it is about"));
    press(&mut screen, Act::Files);
    assert!(!shows(&screen, "What it is about"));
    assert!(shows(&screen, "Mark viewed"));
}

#[test]
fn a_note_is_kept_on_its_line_and_a_question_is_typed_with_its_hunk() {
    let mut screen = screen(None, &diff());
    press(&mut screen, Act::File(1));
    press(&mut screen, Act::Change(1));
    press(&mut screen, Act::Note);
    let Dock::Note(note, content, None) = &mut screen.dock else {
        panic!("no note is open");
    };
    assert_eq!((note.line, note.on.as_str()), (40, "old end"));
    *content = iced::widget::text_editor::Content::with_text("Why?");
    // Escape does not throw words away.
    press(&mut screen, Act::Back);
    assert!(matches!(screen.dock, Dock::Note(..)));
    let _ = screen.update(PANE, ScreenMessage::Talk(TalkMessage::Keep));
    assert_eq!(screen.record.notes.len(), 1);
    assert!(shows(&screen, "Your note"));
    let question = screen.question().unwrap_or_default();
    assert!(question.contains("File: src/rows.rs, near line 40"));
    assert!(question.contains("-old end\n+new end\n"), "{question}");
    assert!(!question.contains("let b"));
}

#[test]
fn a_review_takes_a_look_before_it_can_be_posted() {
    let mut screen = screen(None, &diff());
    let author = |screen: &mut Screen, name: &str| {
        if let Work::Pull(pull) = &mut screen.target.change {
            pull.author = name.into();
        }
    };
    author(&mut screen, "demo-helper");
    press(&mut screen, Act::Review);
    assert!(shows(&screen, "Approve"));
    assert!(shows(&screen, "Show what will be posted"));
    // Nothing to say, so GitHub is not even asked.
    let _ = screen.update(PANE, ScreenMessage::Post(PostMessage::Look));
    assert!(shows(&screen, "Show what will be posted"));
    // The press that posts does nothing before the page that shows it.
    let _ = screen.update(PANE, ScreenMessage::Post(PostMessage::Send));
    let posting = screen.posting.as_ref().map(|posting| &posting.stage);
    assert!(matches!(posting, Some(posting::Stage::Writing)));
    // Letters do not act on the diff below.
    press(&mut screen, Act::File(1));
    assert_eq!(on_show(&screen), None);
    assert!(screen.posting.is_some());
    press(&mut screen, Act::Back);
    assert!(screen.posting.is_none());
    author(&mut screen, "Demo-Owner");
    press(&mut screen, Act::Review);
    assert!(!shows(&screen, "Approve"));
    assert!(shows(&screen, "Comment"));
}

#[test]
fn notes_are_kept_until_they_are_posted_for_certain() {
    let mut screen = screen(None, &diff());
    let note = |line, on: &str| crate::review::marks::Note {
        path: "src/rows.rs".into(),
        old: false,
        line,
        on: on.into(),
        text: "Why?".into(),
        label: Default::default(),
    };
    let notes = vec![note(11, "let b = 2;"), note(90, "a line that is gone")];
    screen.record.notes = notes;
    let sent = |screen: &mut Screen, sent| {
        screen.posting = Some(Posting {
            stage: posting::Stage::Posting,
            ..Posting::default()
        });
        // Escape does not walk away from what is on its way to GitHub.
        press(screen, Act::Back);
        assert!(screen.posting.is_some());
        let sent = PostMessage::Sent(Arc::new(sent));
        let _ = screen.update(PANE, ScreenMessage::Post(sent));
    };
    let lost = crate::review::post::Failed::Unknown("no answer".into());
    sent(&mut screen, Err(lost));
    assert_eq!(screen.record.notes.len(), 2);
    assert!(shows(
        &screen,
        "It may have been posted: no answer. Look at the pull request on GitHub before you press again."
    ));
    sent(
        &mut screen,
        Ok("https://github.com/cteic/demo-api/pull/41#r1".into()),
    );
    assert!(shows(&screen, "Posted"));
    let left: Vec<u32> = screen.record.notes.iter().map(|note| note.line).collect();
    assert_eq!(left, [90]);
}

#[test]
fn loading_and_failing_say_so() {
    let mut screen = Screen::new(1, target(), None);
    assert!(shows(&screen, "Reading the diff..."));
    let failed = ScreenMessage::Read(Arc::new(Err(String::from("no network"))));
    let _ = screen.update(PANE, failed);
    assert!(shows(&screen, "The diff could not be read."));
    assert!(shows(&screen, "no network"));
}

/// A diff longer than the pane, scrolled a few rows at a time in one
/// window, as a wheel does.
#[test]
fn scrolling_a_long_diff_draws_only_what_is_in_view() {
    let mut printed = String::from("diff --git a/a.rs b/a.rs\n@@ -1,2500 +1,2500 @@\n");
    for at in 0..2500 {
        printed.push_str(&format!("-let a = {at};\n+let b = {at};\n"));
    }
    let mut screen = screen(None, &printed);
    press(&mut screen, Act::File(1));
    let size = iced::Size::new(900.0, 600.0);
    let renderer = <iced::Renderer as Headless>::new(style::ui(), iced::Pixels(13.0), None);
    let mut renderer = block_on(renderer).unwrap_or_else(|| panic!("no renderer"));
    let mut cache = Cache::default();
    let moved = iced::Point::new(500.0, 300.0);
    for step in 0..40 {
        screen.offset = step as f32 * 130.0;
        let view = screen.view(PANE, &[], Mode::Dark);
        let mut drawn = UserInterface::build(view, size, cache, &mut renderer);
        let _ = drawn.update(
            &[iced::Event::Mouse(CursorMoved { position: moved })],
            Cursor::Available(moved),
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut Vec::new(),
        );
        cache = drawn.into_cache();
    }
    let shown = sheet::window(&screen.page.rows, 130.0, 30.0).len();
    assert!(shown < 60, "{shown} rows are built");
}

#[test]
fn a_note_takes_a_kind_and_a_label_in_two_presses_or_none() {
    let mut screen = screen(None, &diff());
    press(&mut screen, Act::File(1));
    press(&mut screen, Act::Change(1));
    press(&mut screen, Act::Note);
    assert!(shows(&screen, "Fix now") && shows(&screen, "Test gap"));
    assert!(shows(&screen, "Posted as a comment."));
    let talk = |screen: &mut Screen, message| {
        let _ = screen.update(PANE, ScreenMessage::Talk(message));
    };
    use crate::review::feedback::{Category, Kind, Label, Severity};
    talk(&mut screen, TalkMessage::Kind(Kind::FollowUp));
    assert!(shows(
        &screen,
        "Posted as a comment. Once it is posted, an issue is made in Krang Work."
    ));
    talk(&mut screen, TalkMessage::Category(Category::Style));
    // A press on the one that is set takes it off, and another replaces it.
    talk(&mut screen, TalkMessage::Category(Category::Style));
    talk(&mut screen, TalkMessage::Category(Category::Bug));
    talk(&mut screen, TalkMessage::Severity(Severity::High));
    if let Dock::Note(_, content, _) = &mut screen.dock {
        *content = iced::widget::text_editor::Content::with_text("Why?");
    }
    talk(&mut screen, TalkMessage::Keep);
    let kept = screen.record.notes.first().map(|note| note.label);
    let wanted = Label {
        kind: Kind::FollowUp,
        category: Some(Category::Bug),
        severity: Some(Severity::High),
    };
    assert_eq!(kept, Some(wanted));
    assert!(shows(&screen, "Your note · Follow-up · Bug, high"));
}

#[test]
fn only_a_posted_note_is_kept_as_feedback_and_a_failed_issue_keeps_the_post() {
    use crate::review::feedback::{self, Category, Kind, Label};
    let dir = std::env::temp_dir().join(format!("krang-screen-feedback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut screen = screen(Some(dir.clone()), &diff());
    let note = |line, on: &str, kind| crate::review::marks::Note {
        path: "src/rows.rs".into(),
        old: false,
        line,
        on: on.into(),
        text: format!("Note on {line}"),
        label: Label {
            kind,
            category: Some(Category::Bug),
            severity: None,
        },
    };
    screen.record.notes = vec![
        note(11, "let b = 2;", Kind::FollowUp),
        note(12, "let c = 3;", Kind::FixNow),
        note(90, "a line that is gone", Kind::FollowUp),
    ];
    // A note that is only kept here is a draft.
    screen.save();
    assert_eq!(feedback::load(&dir), []);
    let sent = |screen: &mut Screen, sent| {
        screen.posting = Some(Posting {
            stage: posting::Stage::Posting,
            ..Posting::default()
        });
        let sent = PostMessage::Sent(Arc::new(sent));
        let _ = screen.update(PANE, ScreenMessage::Post(sent));
    };
    let refused = crate::review::post::Failed::Not("Unprocessable Entity".into());
    sent(&mut screen, Err(refused));
    assert_eq!(feedback::load(&dir), []);
    sent(
        &mut screen,
        Ok("https://github.com/cteic/demo-api/pull/41#pullrequestreview-1".into()),
    );
    let kept = feedback::load(&dir);
    let lines: Vec<(u32, Kind)> = kept.iter().map(|it| (it.start, it.label.kind)).collect();
    assert_eq!(lines, [(11, Kind::FollowUp), (12, Kind::FixNow)]);
    assert_eq!(kept[0].repo, "cteic/demo-api");
    assert_eq!(kept[0].head, "aaaa");
    assert_eq!(
        kept[0].review_url,
        "https://github.com/cteic/demo-api/pull/41#pullrequestreview-1"
    );
    assert!(shows(&screen, "The 2 notes were added to PR feedback."));
    // Only the follow-up asks for an issue.
    let filings = screen.posting.as_ref().map_or(0, |it| it.filings.len());
    assert_eq!(filings, 1);
    assert!(shows(
        &screen,
        "Making an issue in Krang Work for src/rows.rs, line 11..."
    ));
    let busy = Err(String::from("conflict: the work store is busy"));
    let filed = PostMessage::Filed(kept[0].id.clone(), Arc::new(busy));
    let _ = screen.update(PANE, ScreenMessage::Post(filed));
    assert!(shows(
        &screen,
        "No issue was made for src/rows.rs, line 11: conflict: the work store is busy. The note is posted all the same."
    ));
    let after = feedback::load(&dir);
    assert_eq!(after.len(), 2, "the post stands");
    assert_eq!(after[0].issue, None);
    assert_eq!(
        after[0].issue_error.as_deref(),
        Some("conflict: the work store is busy")
    );
    // An issue made after the page closed is kept with its note.
    let _ = screen.update(PANE, ScreenMessage::Post(PostMessage::Close));
    let made = PostMessage::Filed(kept[0].id.clone(), Arc::new(Ok("DEMO-20".into())));
    let _ = screen.update(PANE, ScreenMessage::Post(made));
    let after = feedback::load(&dir);
    assert_eq!(
        (after[0].issue.as_deref(), after[0].issue_error.as_deref()),
        (Some("DEMO-20"), None)
    );
    let _ = std::fs::remove_dir_all(dir);
}
