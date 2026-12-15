//! What the window keeps of a chat: across a restart, in the history, and
//! when a pane or a tab goes. Each test has a state folder of its own.

use std::path::{Path, PathBuf};

use super::*;
use crate::chat::event::AgentEvent;
use crate::chat::transcript::Transcript;
use crate::chat::{Agent, Mode as ChatMode};

/// An empty state folder, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-keep-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn boot(&self) -> App {
        let (app, _unrun) = App::boot(Options {
            state_dir: Some(self.0.clone()),
            ..Options::default()
        });
        app
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a chat holds after one finished turn, or nothing.
fn said(text: &str) -> Transcript {
    let mut transcript = Transcript::default();
    if !text.is_empty() {
        transcript.send(String::from(text));
        transcript.apply(AgentEvent::Text(String::from("Done.")));
        transcript.exit(Some(0), "");
    }
    transcript
}

/// Opens a chat in a tab of its own and gives the pane's id.
fn open(app: &mut App, agent: Agent, text: &str, project: Option<&str>) -> u64 {
    let id = app.next_id;
    let (tab, _unrun) = app.build_tab(TabSpec {
        title: String::from("chat"),
        named: false,
        tree: Tree::Pane(PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent,
                directory: Some(String::from("/tmp")),
                mode: ChatMode::ReadOnly,
                trusted: false,
                transcript: said(text),
                model: None,
                local_only: Some(false),
            },
        }),
        focus: Some(0),
        maximized: false,
        project: project.map(String::from),
    });
    app.tabs.push(tab);
    id
}

fn chat(app: &mut App, id: u64) -> &mut ChatPane {
    match app.panes.get_mut(&id).map(|pane| &mut pane.body) {
        Some(Body::Chat(chat)) => chat,
        _ => panic!("pane {id} is not a chat"),
    }
}

/// The open chat in which `text` was said first.
fn find<'a>(app: &'a App, text: &str) -> &'a ChatPane {
    let found = app.panes.values().find_map(|pane| match &pane.body {
        Body::Chat(chat) if history::title_of(&chat.transcript, None) == text => Some(chat),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no chat says {text:?}"))
}

#[test]
fn a_chat_held_to_this_mac_is_still_held_after_a_restart() {
    let folder = Folder::new("held");
    let mut app = folder.boot();
    let id = open(&mut app, Agent::Local, "Reconcile the figures", None);
    chat(&mut app, id).keep_local();
    app.save();
    drop(app);

    let app = folder.boot();
    let held = find(&app, "Reconcile the figures");
    assert!(held.local_only);
    assert!(!held.available.iter().any(|agent| !agent.runs_locally()));
}

/// Takes the mark out of the saved workspace, as an older build left it.
fn forget_the_mark(dir: &Path) {
    fn strip(value: &mut serde_json::Value) {
        if let Some(fields) = value.as_object_mut() {
            fields.remove("local_only");
            fields.values_mut().for_each(strip);
        } else if let Some(items) = value.as_array_mut() {
            items.iter_mut().for_each(strip);
        }
    }
    let file = dir.join("workspace.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    strip(&mut saved);
    std::fs::write(&file, saved.to_string()).unwrap();
}

#[test]
fn a_workspace_an_older_build_saved_takes_the_mark_from_the_history() {
    let folder = Folder::new("older");
    let mut app = folder.boot();
    let held = open(&mut app, Agent::Local, "Reconcile the figures", None);
    chat(&mut app, held).keep_local();
    app.keep_chat(held);
    let free = open(&mut app, Agent::Claude, "Fix the importer", None);
    app.keep_chat(free);
    // Nothing in the history, and a title that names an issue.
    let unknown = open(&mut app, Agent::Local, "Sort the ledger", None);
    if let Some(pane) = app.panes.get_mut(&unknown) {
        pane.title = Some(String::from("ABC-12 · Local"));
    }
    let plain = open(&mut app, Agent::Local, "What is a monad", None);
    assert!(app.panes.contains_key(&plain));
    app.save();
    drop(app);
    forget_the_mark(&folder.0);

    let app = folder.boot();
    let marks = [
        "Reconcile the figures",
        "Fix the importer",
        "Sort the ledger",
        "What is a monad",
    ];
    let marks = marks.map(|text| find(&app, text).local_only);
    assert_eq!(marks, [true, false, true, false]);
}
