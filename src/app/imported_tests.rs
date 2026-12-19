//! Imported chats in the window: read-only, and carried on in a new chat
//! that keeps a held chat on this Mac. Each test imports the made-up
//! archive into a state folder of its own.

use std::path::{Path, PathBuf};

use super::*;
use crate::chat::harness::runs_on_this_machine;
use crate::shell::import;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("krang-imported-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rules = import::place::Rules {
            projects: [(
                String::from("tide-times"),
                String::from("/made-up/src/tide-times"),
            )]
            .into(),
            sources: PathBuf::from("/made-up/sources"),
            ..Default::default()
        };
        let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive");
        import::run::import(&dir, &archive, &rules).unwrap();
        Self(dir)
    }

    /// The window, and the runtime its notices' timers need.
    fn boot(&self) -> (App, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let app = {
            let _inside = runtime.enter();
            self.boot_app()
        };
        (app, runtime)
    }

    fn boot_app(&self) -> App {
        let (app, _unrun) = App::boot(Options {
            state_dir: Some(self.0.clone()),
            ..Options::default()
        });
        app
    }

    /// The history's id of the chat with this title.
    fn id(&self, title: &str) -> String {
        history::list(&self.0)
            .into_iter()
            .find(|entry| entry.title == title)
            .unwrap()
            .id
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chat(app: &App, pane: u64) -> &ChatPane {
    match app.panes.get(&pane).map(|pane| &pane.body) {
        Some(Body::Chat(chat)) => chat,
        _ => panic!("pane {pane} is not a chat"),
    }
}

/// Opens an imported chat and gives its pane's id.
fn open(app: &mut App, chat: &str) -> u64 {
    let _ = app.reopen(chat);
    app.pane_holding(chat).unwrap()
}

#[test]
fn a_held_imported_chat_carries_on_only_on_this_mac() {
    let folder = Folder::new("held");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    let draught = folder.id("Draught in the back bedroom");
    let pane = open(&mut app, &draught);
    assert!(chat(&app, pane).local_only);
    let before = app.panes.len();
    let next = app.next_id;
    let _ = app.continue_imported(pane);
    assert_eq!(app.panes.len(), before + 1);
    let new = chat(&app, next);
    assert!(new.local_only, "the new chat must stay on this Mac");
    assert!(new.transcript.items.is_empty(), "nothing is sent yet");
    assert!(new.transcript.origin.is_none());
    assert!(
        new.available
            .iter()
            .all(|agent| runs_on_this_machine(*agent)),
        "a hosted agent is offered: {:?}",
        new.available
    );
    assert!(runs_on_this_machine(new.agent), "{:?} is hosted", new.agent);
    let draft = new.draft.text();
    assert!(draft.starts_with(
        "Carrying on from an earlier chat: [Draught in the back bedroom](krang-chat:"
    ));
    assert!(draft.contains("Imported from ChatGPT, Mar 2026"));
}

#[test]
fn a_chat_that_is_not_held_may_carry_on_with_any_agent() {
    let folder = Folder::new("hosted");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    let client = folder.id("Report layout for a customer");
    let pane = open(&mut app, &client);
    assert!(!chat(&app, pane).local_only);
    let next = app.next_id;
    let _ = app.continue_imported(pane);
    assert!(!chat(&app, next).local_only);
}

#[test]
fn an_imported_chat_sends_nothing_and_its_file_stays_as_imported() {
    let folder = Folder::new("read-only");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    let id = folder.id("Add the harbour list");
    let kept = history::load(&folder.0, &id).unwrap();
    let pane = open(&mut app, &id);
    let items = chat(&app, pane).transcript.items.clone();
    if let Some(Pane {
        body: Body::Chat(chat),
        ..
    }) = app.panes.get_mut(&pane)
    {
        chat.draft = iced::widget::text_editor::Content::with_text("one more thing");
    }
    let _ = app.chat(pane, ChatMessage::Send);
    assert_eq!(chat(&app, pane).transcript.items, items);
    let _ = app.close_pane(pane);
    assert_eq!(history::load(&folder.0, &id).unwrap(), kept);
}

#[test]
fn the_link_in_the_draft_opens_the_original() {
    let folder = Folder::new("link");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    let id = folder.id("Add the harbour list");
    let pane = open(&mut app, &id);
    let next = app.next_id;
    let _ = app.continue_imported(pane);
    let _ = app.close_pane(pane);
    assert!(app.pane_holding(&id).is_none());
    let link = format!("{}{id}", import::carry::LINK_SCHEME);
    let _ = app.chat(next, ChatMessage::Link(link));
    assert!(app.pane_holding(&id).is_some());
}
