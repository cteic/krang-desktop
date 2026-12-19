//! The Chat and Code switch at the top of the rail, through the app's own
//! messages. Each test has a state folder of its own, with made-up chats.

use std::path::PathBuf;

use iced_test::simulator;

use super::*;
use crate::app::palette::Command;
use crate::app::shortcuts::Action;
use crate::app::side::Side;
use crate::chat::event::AgentEvent;
use crate::chat::transcript::Transcript;
use crate::shell::history::{self, Saved};
use crate::shell::prefs::Prefs;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-side-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("state"));
        let _ = std::fs::create_dir_all(dir.join("tide-times"));
        Self(dir)
    }

    fn state(&self) -> PathBuf {
        self.0.join("state")
    }

    fn code(&self) -> String {
        self.0.join("tide-times").to_string_lossy().into_owned()
    }

    /// Keeps a chat with no folder, one in the folder for loose chats and
    /// one in a folder, then opens the window on them. Its choices are
    /// kept in the state folder.
    fn boot(&self) -> App {
        let loose = crate::chat::guard::loose_path(&self.state());
        let chats = [
            chat("c-plan", "Plan a weekend by the sea", None),
            chat(
                "c-loose",
                "Compare three kettles",
                Some(loose.join("x").to_string_lossy().into_owned()),
            ),
            chat("c-code", "Draw the tide curve", Some(self.code())),
        ];
        for saved in &chats {
            assert!(matches!(history::save(&self.state(), saved), Ok(Some(_))));
        }
        // The pages are under the App heading, which starts closed.
        crate::shell::prefs::change(&self.state(), |prefs| {
            prefs.headings.insert(String::from("app"), true);
        })
        .unwrap();
        let (app, _unrun) = App::boot(crate::app::Options {
            state_dir: Some(self.state()),
            ..crate::app::Options::default()
        });
        app
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chat(id: &str, title: &str, directory: Option<String>) -> Saved {
    let mut transcript = Transcript::default();
    transcript.send(String::from("Hello"));
    transcript.apply(AgentEvent::Text(String::from("Hello.")));
    transcript.exit(Some(0), "");
    Saved {
        id: id.into(),
        title: title.into(),
        named: true,
        created: 100,
        updated: 100,
        directory,
        transcript,
        ..Saved::default()
    }
}

/// Whether the rail alone shows these words.
fn rail_shows(app: &App, words: &str) -> bool {
    simulator(app.rail()).find(words).is_ok()
}

const CHAT_ROWS: [&str; 3] = ["Dashboard", "Calendar", "Worklog"];
const CODE_ROWS: [&str; 3] = ["Reviews", "Compare", "Plugins"];
const CHAT_CHATS: [&str; 2] = ["Plan a weekend by the sea", "Compare three kettles"];

#[test]
fn the_switch_lists_one_side_of_the_work_at_a_time() {
    let folder = Folder::new("lists");
    let mut app = folder.boot();
    app.persist = false;
    assert_eq!(app.side(), Side::Chat, "a new window starts on Chat");
    let both = ["Usage", "Chat", "Code", "Search chats", "New chat"];
    for words in CHAT_ROWS.iter().chain(&CHAT_CHATS).chain(&both) {
        assert!(rail_shows(&app, words), "Chat does not list {words:?}");
    }
    for words in CODE_ROWS.iter().chain(&["Draw the tide curve"]) {
        assert!(!rail_shows(&app, words), "Chat lists {words:?}");
    }

    let tabs = app.tabs.len();
    let _ = app.update(Message::Side(Side::Code));
    assert_eq!(app.side(), Side::Code);
    for words in CODE_ROWS
        .iter()
        .chain(&["Draw the tide curve"])
        .chain(&both)
    {
        assert!(rail_shows(&app, words), "Code does not list {words:?}");
    }
    for words in CHAT_ROWS.iter().chain(&CHAT_CHATS) {
        assert!(!rail_shows(&app, words), "Code lists {words:?}");
    }
    // Nothing was closed or opened: the switch only filters.
    assert_eq!(app.tabs.len(), tabs);

    // The key and the palette go to the other side.
    let _ = app.update(Message::Shortcut(Action::SwitchSide));
    assert_eq!(app.side(), Side::Chat);
    let _ = app.update(Message::PaletteRun(Some(Command::Side(Side::Code))));
    assert_eq!(app.side(), Side::Code);
}

#[test]
fn the_switch_is_kept_and_read_back() {
    let folder = Folder::new("kept");
    let mut app = folder.boot();
    let _ = app.update(Message::Side(Side::Code));
    assert_eq!(Prefs::load(&folder.state()).side, Side::Code);
    drop(app);
    let again = folder.boot();
    assert_eq!(again.side(), Side::Code);
    assert!(rail_shows(&again, "Reviews"));
    assert!(!rail_shows(&again, "Dashboard"));
}

#[test]
fn the_tab_on_show_is_listed_whatever_the_switch_says() {
    let folder = Folder::new("shown");
    let mut app = folder.boot();
    app.persist = false;
    // Reviews is on the Code side, and going to it takes the switch there.
    let _ = app.update(Message::Pinned(Pinned::Reviews));
    assert_eq!(app.side(), Side::Code);
    assert!(rail_shows(&app, "Reviews"));
    assert!(rail_shows(&app, "Compare"));
    // The dashboard is on Chat, and takes it back.
    let _ = app.update(Message::Pinned(Pinned::Dashboard));
    assert_eq!(app.side(), Side::Chat);
    assert!(!rail_shows(&app, "Reviews"));
    // Usage is on both, and leaves the switch alone.
    let _ = app.update(Message::Pinned(Pinned::Usage));
    assert_eq!(app.side(), Side::Chat);
    let _ = app.update(Message::Pinned(Pinned::Dashboard));

    // A chat in a folder, opened on Chat, is listed while it is shown.
    let _ = app.update(Message::Reopen(String::from("c-code")));
    let shown = app.active;
    assert_eq!(app.tab_side(&app.tabs[shown]), Some(Side::Code));
    assert!(rail_shows(&app, "Draw the tide curve"));
    let _ = app.update(Message::Pinned(Pinned::Dashboard));
    assert!(!rail_shows(&app, "Draw the tide curve"));
    // It is still open, and the other side lists it.
    assert!(app.pane_holding("c-code").is_some());
    let _ = app.update(Message::Side(Side::Code));
    assert!(rail_shows(&app, "Draw the tide curve"));
}

#[test]
fn a_new_chat_starts_with_no_folder_on_chat_and_where_the_work_is_on_code() {
    let folder = Folder::new("new");
    let mut app = folder.boot();
    app.persist = false;
    let _ = app.update(Message::Shortcut(Action::NewChat));
    assert_eq!(app.tab_side(app.tab()), Some(Side::Chat));
    let read_only = app
        .focused_id()
        .and_then(|id| match &app.panes.get(&id)?.body {
            Body::Chat(chat) => Some(chat.mode == crate::chat::Mode::ReadOnly),
            _ => None,
        });
    assert_eq!(read_only, Some(true));

    // On Code, a new chat works where the focused pane does.
    let _ = app.update(Message::Side(Side::Code));
    let _ = app.update(Message::Reopen(String::from("c-code")));
    let _ = app.update(Message::Shortcut(Action::NewChat));
    let directory = app
        .focused_id()
        .and_then(|id| match &app.panes.get(&id)?.body {
            Body::Chat(chat) => chat.directory.clone(),
            _ => None,
        });
    assert_eq!(directory, Some(folder.code()));
    assert_eq!(app.tab_side(app.tab()), Some(Side::Code));
}

#[test]
fn chat_from_a_project_goes_home() {
    let folder = Folder::new("project");
    let mut app = folder.boot();
    app.persist = false;
    let _ = app.update(Message::Project(ProjectMessage::Open(folder.code())));
    assert!(app.place().is_some());
    // A project is all folder work: its rail is Code.
    assert_eq!(app.side(), Side::Code);
    let _ = app.update(Message::Side(Side::Chat));
    assert_eq!(app.place(), None);
    assert_eq!(app.side(), Side::Chat);
    assert!(rail_shows(&app, "Plan a weekend by the sea"));
}
