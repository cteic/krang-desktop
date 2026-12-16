use iced::widget::text_editor::{Action, Edit};
use iced_test::simulator;

use super::*;
use crate::shell::layout::EditorMode;
use crate::style::Mode;

const PANE: u64 = 7;

/// An editor on `plan.md` in a throwaway folder.
fn editing(name: &str, text: &str) -> EditorPane {
    let root = std::env::temp_dir().join(format!("krang-disk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("plan.md"), text).unwrap();
    std::fs::write(root.join("other.md"), "other\n").unwrap();
    let mut pane = EditorPane::new(std::fs::canonicalize(root).unwrap(), EditorMode::Edit);
    let _ = pane.open("plan.md");
    pane
}

fn put(pane: &EditorPane, text: &str) {
    std::fs::write(pane.absolute("plan.md"), text).unwrap();
}

fn on_disk(pane: &EditorPane) -> String {
    std::fs::read_to_string(pane.absolute("plan.md")).unwrap()
}

fn type_in(pane: &mut EditorPane, c: char) {
    let _ = pane.update(
        PANE,
        EditorMessage::Action(Action::Edit(Edit::Insert(c))),
        None,
    );
}

fn shows(pane: &EditorPane, words: &str) -> bool {
    simulator(pane.view(PANE, None, Mode::Dark, true))
        .find(words)
        .is_ok()
}

fn click(pane: &mut EditorPane, words: &str) {
    let mut ui = simulator(pane.view(PANE, None, Mode::Dark, true));
    assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
    for message in ui.into_messages().collect::<Vec<_>>() {
        if let Message::Editor(PANE, message) = message {
            let _ = pane.update(PANE, message, None);
        }
    }
}

const CHANGED: &str = "This file changed on disk while you were editing. Your edits are not saved.";

#[test]
fn a_save_changes_nothing_but_the_edit() {
    for text in ["one\ntwo\n", "one\ntwo", "one\r\ntwo\r\n", "one\n\n\n", ""] {
        let mut pane = editing("round", text);
        type_in(&mut pane, 'x');
        assert!(pane.save_now().is_some());
        assert_eq!(on_disk(&pane), format!("x{text}"));
        assert!(!pane.dirty);
    }
}

#[test]
fn a_change_on_disk_stops_the_save_and_the_edits_can_be_kept() {
    let mut pane = editing("keep", "one\n");
    type_in(&mut pane, 'x');
    put(&pane, "theirs\n");
    assert_eq!(pane.save_now(), None);
    assert_eq!(on_disk(&pane), "theirs\n");
    assert!(pane.dirty && shows(&pane, CHANGED));

    // The pause after typing asks again and writes nothing either.
    type_in(&mut pane, 'y');
    let generation = pane.generation;
    let (_, saved) = pane.update(PANE, EditorMessage::Autosave(generation), None);
    assert_eq!((saved, on_disk(&pane).as_str()), (None, "theirs\n"));

    // No other file opens over the edits.
    let _ = pane.open("other.md");
    assert_eq!(pane.path.as_deref(), Some("plan.md"));

    click(&mut pane, "Keep my edits");
    assert_eq!(on_disk(&pane), "xyone\n");
    assert!(!pane.dirty && !shows(&pane, CHANGED));
    let _ = pane.open("other.md");
    assert_eq!(pane.path.as_deref(), Some("other.md"));
}

#[test]
fn the_file_on_disk_can_be_taken_and_undo_brings_the_edits_back() {
    let mut pane = editing("take", "one\ntwo\n");
    type_in(&mut pane, 'x');
    put(&pane, "one\ntheirs\n");
    assert_eq!(pane.save_now(), None);
    click(&mut pane, "Use the file on disk");
    assert_eq!(note_text(&pane.content), "one\ntheirs\n");
    assert!(!pane.dirty && !shows(&pane, CHANGED));

    let _ = pane.undo(PANE, false);
    assert_eq!(note_text(&pane.content), "xone\ntwo\n");
    assert!(pane.save_now().is_some());
    assert_eq!(on_disk(&pane), "xone\ntwo\n");
}

#[test]
fn a_file_with_no_edits_follows_the_disk() {
    let mut pane = editing("follow", "one\n");
    pane.set_mode(EditorMode::Preview);
    assert_eq!(pane.catch_up(), None);
    put(&pane, "theirs\n");
    let taken = Some(("plan.md".to_string(), "theirs\n".to_string()));
    assert_eq!(pane.catch_up(), taken);
    assert_eq!(pane.rendered(), "theirs");
    // Cmd+S with nothing to save does not put the old text back.
    put(&pane, "later\n");
    assert!(pane.save_now().is_some());
    assert_eq!(on_disk(&pane), "later\n");
}

#[test]
fn a_deleted_file_is_written_again_only_when_asked() {
    let mut pane = editing("gone", "one\n");
    type_in(&mut pane, 'x');
    std::fs::remove_file(pane.absolute("plan.md")).unwrap();
    assert_eq!(pane.save_now(), None);
    assert!(!pane.absolute("plan.md").exists());
    let kept = pane.unsaved().map(|(path, text)| (path.to_string(), text));
    assert_eq!(kept, Some(("plan.md".into(), "xone\n".into())));
    click(&mut pane, "Write it again");
    assert_eq!(on_disk(&pane), "xone\n");
    assert_eq!(pane.unsaved(), None);
}
