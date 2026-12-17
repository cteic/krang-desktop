//! Search chats in the window: the panel, its answers and the chat it
//! opens. Each test has a state folder of its own. The search runs here
//! on the test's thread, and its answer is handed in as the window's
//! thread would hand it.

use std::path::PathBuf;

use iced_test::simulator;

use super::*;
use crate::app::chat::ChatPane;
use crate::app::palette::Command;
use crate::app::shortcuts::Action;
use crate::chat::event::AgentEvent;
use crate::chat::transcript::{Item, Transcript};
use crate::shell::history::{self, Saved};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-find-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Self(dir)
    }

    /// Keeps made-up chats, then opens the window on them.
    fn boot(&self, chats: &[Saved]) -> App {
        for saved in chats {
            assert!(matches!(history::save(&self.0, saved), Ok(Some(_))));
        }
        let (mut app, _unrun) = App::boot(super::super::Options {
            state_dir: Some(self.0.clone()),
            ..super::super::Options::default()
        });
        app.persist = false;
        app
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chat(id: &str, at: u64, turns: &[(&str, &str)]) -> Saved {
    let mut transcript = Transcript::default();
    for (said, reply) in turns {
        transcript.send(String::from(*said));
        transcript.apply(AgentEvent::Text(String::from(*reply)));
        transcript.exit(Some(0), "");
    }
    Saved {
        id: id.into(),
        created: at,
        updated: at,
        directory: Some(String::from("/tmp")),
        transcript,
        ..Saved::default()
    }
}

/// Two chats about a ledger, one of them with a long run before the match.
fn chats() -> Vec<Saved> {
    let filler: Vec<(&str, &str)> = vec![("Tell me about tides", "They are long."); 12];
    let mut long = filler.clone();
    long.push((
        "Why is the ledger import slow?",
        "The date column has no index.",
    ));
    long.extend(filler);
    vec![
        chat("c-1", 100, &long),
        chat("c-2", 200, &[("Draft a post", "The ledger post is done.")]),
    ]
}

fn type_in(app: &mut App, words: &str) {
    let _ = app.update(Message::Search(SearchMessage::Typed(String::from(words))));
}

/// Runs the search the panel asked for and hands its answer in.
fn answer(app: &mut App) {
    let Some((request, asked)) = app.search.as_ref().and_then(Search::pending) else {
        return;
    };
    let Some(dir) = app.state_dir.clone() else {
        return;
    };
    let found = scan::search(&dir, &request, &|| false, &mut |_| {});
    let _ = app.update(Message::Search(SearchMessage::Found(asked, found)));
}

fn shows(app: &App, words: &str) -> bool {
    simulator(app.view()).find(words).is_ok()
}

fn chat_pane(app: &App, id: u64) -> &ChatPane {
    match app.panes.get(&id).map(|pane| &pane.body) {
        Some(Body::Chat(chat)) => chat,
        _ => panic!("pane {id} is not a chat"),
    }
}

#[test]
fn the_key_the_rail_and_the_palette_open_the_panel() {
    let folder = Folder::new("ways-in");
    let mut app = folder.boot(&chats());
    assert!(shows(&app, "Search chats"), "the rail has no way in");
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    assert!(app.search.is_some());
    assert!(shows(
        &app,
        "Type words said in a chat. Quotes find a phrase."
    ));
    let _ = app.update(Message::Shortcut(Action::Escape));
    assert!(app.search.is_none());
    let _ = app.update(Message::PaletteRun(Some(Command::SearchChats)));
    assert!(app.search.is_some());
    // A window with no history has nothing to search, so no row offers it.
    let empty = Folder::new("ways-in-empty");
    assert!(!shows(&empty.boot(&[]), "Search chats"));
}

#[test]
fn results_come_best_then_newest_and_enter_opens_the_chat_at_the_match() {
    let folder = Folder::new("open-at");
    let mut app = folder.boot(&chats());
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "ledger IMPORT");
    answer(&mut app);
    let hits = app.search.as_ref().map(Search::hits).unwrap_or_default();
    assert_eq!(hits.len(), 1);
    let item = hits[0].item;
    for words in ["Tell me about tides", "Home · Claude Code", "1 chat."] {
        assert!(shows(&app, words), "the panel does not show {words:?}");
    }
    let marked = hits[0].line.clone().unwrap_or_default();
    assert_eq!(marked.marked(), ["ledger", "import"]);

    let tabs = app.tabs.len();
    let _ = app.update(Message::Search(SearchMessage::Open(None)));
    assert!(app.search.is_none());
    assert_eq!(app.tabs.len(), tabs + 1);
    let Some(id) = app.pane_holding("c-1") else {
        panic!("the chat did not open");
    };
    assert_eq!(app.focused_id(), Some(id));
    let pane = chat_pane(&app, id);
    let finding = pane.finding().unwrap_or_else(|| panic!("no find bar"));
    assert_eq!(finding.typed, "ledger IMPORT");
    assert_eq!(Some(finding.matches[finding.current].0), item);
    let Some(Item::User { text }) = item.and_then(|item| pane.transcript.items.get(item)) else {
        panic!("the match is not what was said");
    };
    assert_eq!(text, "Why is the ledger import slow?");
    assert!(shows(&app, "1 of 1"));

    // Open again from the panel: the chat is shown, not opened twice.
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "ledger");
    answer(&mut app);
    let order: Vec<&str> = app
        .search
        .as_ref()
        .map(Search::hits)
        .unwrap_or_default()
        .iter()
        .map(|hit| hit.entry.id.as_str())
        .collect();
    assert_eq!(order, ["c-2", "c-1"]);
    let _ = app.update(Message::Step(1));
    let _ = app.update(Message::Search(SearchMessage::Open(None)));
    assert_eq!(app.tabs.len(), tabs + 1);
    assert_eq!(app.focused_id(), Some(id));
    let finding = chat_pane(&app, id)
        .finding()
        .map(|finding| finding.typed.clone());
    assert_eq!(finding.as_deref(), Some("ledger"));
}

#[test]
fn an_answer_to_an_older_query_is_dropped() {
    let folder = Folder::new("older");
    let mut app = folder.boot(&chats());
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "post");
    let old = app
        .search
        .as_ref()
        .map(|search| search.latest.load(Ordering::Relaxed));
    let request = app.search.as_ref().and_then(|search| search.request().ok());
    type_in(&mut app, "tides");
    // The answer for "post" arrives after "tides" was typed.
    let found = scan::search(
        &folder.0,
        &request.unwrap_or_default(),
        &|| false,
        &mut |_| {},
    );
    assert_eq!(found.hits.len(), 1);
    let _ = app.update(Message::Search(SearchMessage::Found(
        old.unwrap_or_default(),
        found,
    )));
    assert!(
        app.search
            .as_ref()
            .is_some_and(|search| search.hits().is_empty())
    );
    assert!(shows(&app, "Searching."));
    answer(&mut app);
    let ids: Vec<String> = app
        .search
        .as_ref()
        .map(Search::hits)
        .unwrap_or_default()
        .iter()
        .map(|hit| hit.entry.id.clone())
        .collect();
    assert_eq!(ids, ["c-1"]);
}

#[test]
fn short_queries_no_results_and_damaged_files_each_say_so() {
    let folder = Folder::new("says");
    let mut app = folder.boot(&chats());
    let chats_dir = history::chats_dir(&folder.0);
    let _ = std::fs::write(chats_dir.join("c-bad.json"), "{\"id\":\"c-bad\",\"tra");
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "l");
    assert!(shows(&app, "Type 2 letters or more."));
    type_in(&mut app, "\"ledger tides\"");
    answer(&mut app);
    assert!(shows(
        &app,
        "No chat has all of these words. Try fewer words. 1 chat file could not be read, so it was not searched."
    ));
    let _ = app.update(Message::Search(SearchMessage::Speaker(Speaker::Me)));
    answer(&mut app);
    assert!(shows(
        &app,
        "No chat has all of these words. Try fewer words, or Anyone. 1 chat file could not be read, so it was not searched."
    ));
}

#[test]
fn a_held_chat_is_title_hidden_with_no_text_until_shown() {
    let folder = Folder::new("held");
    let mut held = chat(
        "c-held",
        300,
        &[("Payroll ledger for March", "Private sums.")],
    );
    held.local_only = true;
    held.agent = crate::chat::Agent::Local;
    let mut app = folder.boot(&[held]);
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "ledger");
    answer(&mut app);
    // The panel alone, so the rail's own rows do not count.
    let panel = |app: &App, words: &str| {
        let search = app.search.as_ref().unwrap_or_else(|| panic!("no panel"));
        simulator(app.search_view(search)).find(words).is_ok()
    };
    assert!(panel(&app, "Title hidden"));
    assert!(panel(
        &app,
        "Held to this Mac. Show held chats to read what matched."
    ));
    assert!(!panel(&app, "Payroll ledger for March"));
    let _ = app.update(Message::Search(SearchMessage::Reveal(true)));
    answer(&mut app);
    assert!(panel(&app, "Payroll ledger for March"));
    assert!(!panel(&app, "Title hidden"));
    // The choice is not kept: the next panel starts hidden.
    let _ = app.update(Message::Shortcut(Action::Escape));
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    assert!(
        app.search
            .as_ref()
            .is_some_and(|search| !search.reveal_held)
    );
}

#[test]
fn the_rail_lists_an_earlier_held_chat_without_its_title() {
    let folder = Folder::new("rail-held");
    let mut held = chat(
        "c-held",
        300,
        &[("Payroll ledger for March", "Private sums.")],
    );
    held.local_only = true;
    held.agent = crate::chat::Agent::Local;
    let mut app = folder.boot(&[held, chat("c-open", 200, &[("Tide tables", "Here.")])]);
    // Both chats have a folder, so the rail lists them on Code.
    let _ = app.update(Message::Side(crate::app::side::Side::Code));
    assert!(shows(&app, "Tide tables"));
    assert!(shows(&app, "Title hidden"));
    assert!(!shows(&app, "Payroll ledger for March"));
}

#[test]
fn search_results_are_never_given_to_agents_through_kd() {
    use crate::kd::protocol::Command as Kd;
    for asked in [
        r#"{"cmd":"search","query":"ledger"}"#,
        r#"{"cmd":"history"}"#,
        r#"{"cmd":"chats"}"#,
    ] {
        assert!(
            serde_json::from_str::<Kd>(asked).is_err(),
            "kd answers {asked}"
        );
    }
}

/// The opened chat is scrolled to the match: the operation finds the
/// message inside the transcript and leaves room above it.
#[test]
fn opening_at_a_match_scrolls_the_transcript_to_it() {
    let folder = Folder::new("scroll");
    let mut app = folder.boot(&chats());
    let _ = app.update(Message::Shortcut(Action::SearchChats));
    type_in(&mut app, "ledger import");
    answer(&mut app);
    let _ = app.update(Message::Search(SearchMessage::Open(None)));
    let Some(id) = app.pane_holding("c-1") else {
        panic!("the chat did not open");
    };
    let item = chat_pane(&app, id)
        .finding()
        .map(|f| f.matches[f.current].0);
    let mut ui = simulator(app.view());
    // The marked message is drawn inside the transcript with an id of its
    // own, which the scroll looks for.
    assert!(
        ui.find(ChatPane::item_id(id, item.unwrap_or_default()))
            .is_ok()
    );
}
