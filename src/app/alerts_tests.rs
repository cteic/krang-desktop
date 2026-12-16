//! A terminal that asks for the person, as the window sees it: marked,
//! listed, reached by Cmd+J, and cleared only by an answer.

use std::path::PathBuf;

use alacritty_terminal::event::Event;

use super::*;
use crate::chat::state::State;
use crate::term::alert::Call;
use crate::term::view::Input;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-alerts-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A window with two terminal tabs. Gives the two panes' ids; the second
/// tab is on show and its terminal has the keyboard.
fn two_terminals(folder: &Folder) -> (App, u64, u64) {
    let (mut app, _unrun) = App::boot(Options {
        state_dir: Some(folder.0.clone()),
        ..Options::default()
    });
    let mut ids = Vec::new();
    for _ in 0..2 {
        ids.push(app.next_id);
        let (tab, _unrun) = app.build_tab(TabSpec {
            title: String::from("shell"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Terminal {
                    directory: None,
                    commands: Vec::new(),
                },
            }),
            focus: Some(0),
            maximized: false,
            project: Some(String::from("/Users/demo/src/demo-api")),
        });
        app.tabs.push(tab);
        app.active = app.tabs.len() - 1;
    }
    app.window_focused = true;
    (app, ids[0], ids[1])
}

fn calls(app: &mut App, id: u64, call: Call) {
    let _ = app.update(Message::Term(TermEvent {
        id,
        event: Event::Bell,
        call: Some(call),
    }));
}

#[test]
fn a_terminal_that_asks_is_marked_listed_and_reached_by_the_jump() {
    let folder = Folder::new("marked");
    let (mut app, behind, here) = two_terminals(&folder);
    calls(&mut app, behind, Call::Message(String::from("Build done")));
    assert_eq!(app.pane_state(behind), Some(State::NeedsInput));
    assert_eq!(app.pane_state(here), Some(State::Idle));
    assert!(app.terminal_waits(behind));
    let listed: Vec<_> = app.live.calls.iter().map(|call| call.pane).collect();
    assert_eq!(listed, [behind]);
    assert_eq!(app.live.calls[0].said.as_deref(), Some("Build done"));
    assert_eq!(app.live.headline(), Some((State::NeedsInput, 1)));
    // The tab it is in carries the waiting marker.
    let index = app.tab_of(behind).unwrap();
    assert_eq!(
        app.tab_activity(&app.tabs[index]),
        Some(crate::style::Step::Waiting)
    );
    // Cmd+J goes there.
    let _ = app.update(Message::Shortcut(Action::UrgentChat));
    assert_eq!(app.active, index);
    assert_eq!(app.focused_id(), Some(behind));
}

#[test]
fn showing_the_terminal_does_not_clear_it_and_typing_or_a_click_does() {
    let folder = Folder::new("cleared");
    let (mut app, behind, _here) = two_terminals(&folder);
    calls(&mut app, behind, Call::Bell);
    let _ = app.jump_to(behind);
    let _ = app.update(Message::Terminal(behind, Input::Scroll(3)));
    assert!(app.terminal_waits(behind), "a look is not an answer");
    let _ = app.update(Message::Terminal(behind, Input::Bytes(b"y".to_vec())));
    assert!(!app.terminal_waits(behind));
    assert!(app.live.calls.is_empty());

    // A later call while the person is elsewhere, then a click answers it.
    let _ = app.update(Message::WindowFocus(false));
    calls(&mut app, behind, Call::Message(String::from("again")));
    assert!(app.terminal_waits(behind));
    let _ = app.update(Message::Terminal(behind, Input::Focus));
    assert!(!app.terminal_waits(behind));
}

#[test]
fn the_terminal_the_person_types_in_is_never_marked() {
    let folder = Folder::new("looking");
    let (mut app, _behind, here) = two_terminals(&folder);
    assert!(app.looking_at(here));
    calls(&mut app, here, Call::Bell);
    calls(
        &mut app,
        here,
        Call::Message(String::from("Tab completion")),
    );
    assert!(!app.terminal_waits(here));
    // The same terminal with the window behind another app is marked.
    let _ = app.update(Message::WindowFocus(false));
    calls(&mut app, here, Call::Bell);
    assert!(app.terminal_waits(here));
}

#[test]
fn a_later_bell_keeps_the_line_a_terminal_sent() {
    let folder = Folder::new("kept");
    let (mut app, behind, _here) = two_terminals(&folder);
    calls(
        &mut app,
        behind,
        Call::Message(String::from("Approve the patch")),
    );
    for _ in 0..50 {
        calls(&mut app, behind, Call::Bell);
    }
    assert_eq!(app.live.calls.len(), 1);
    assert_eq!(app.live.calls[0].said.as_deref(), Some("Approve the patch"));
    // The gate was spent by the first two calls: the rest only marked.
    let Some(Body::Terminal(terminal)) = app.panes.get_mut(&behind).map(|pane| &mut pane.body)
    else {
        panic!("no terminal");
    };
    assert!(!terminal.gate.allow(std::time::Instant::now()));
}
