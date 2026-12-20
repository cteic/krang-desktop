//! The projects in Home's rail through the app's own messages, and the
//! chats in a held folder. Every folder is made up for the test.

use std::path::{Path, PathBuf};

use iced_test::simulator;

use super::groups::GroupMessage;
use super::side::Side;
use super::*;
use crate::chat::Agent;
use crate::chat::harness::runs_on_this_machine;
use crate::shell::prefs::Prefs;

struct Folder(PathBuf);

impl Folder {
    /// A state folder with the made-up archive imported, two code projects,
    /// a plan and a household folder, and the settings that group them.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("krang-groups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for made in [
            "state",
            "src/tide-times/.git",
            "src/ledger-app/.git",
            "sources/household",
            "plan-spring",
        ] {
            std::fs::create_dir_all(dir.join(made)).unwrap();
        }
        let folder = Self(std::fs::canonicalize(dir).unwrap());
        folder.settings(&format!(
            "[rail]\npinned = [{:?}]\n\
             [[rail.groups]]\nname = \"Products\"\nprojects = [{:?}]\n\
             [[rail.groups]]\nname = \"Quiet\"\nprojects = [{:?}]\nlocal_only = true\n",
            folder.path("plan-spring"),
            folder.path("src/tide-times"),
            folder.path("sources/household"),
        ));
        let mut known = Projects::default();
        known.open(&folder.path("src/tide-times"));
        known.open(&folder.path("src/ledger-app"));
        known.save(&folder.state()).unwrap();
        let rules = import::place::Rules {
            projects: ["tide-times", "ledger-app"]
                .map(|name| (name.to_string(), folder.path(&format!("src/{name}"))))
                .into(),
            sources: folder.0.join("sources"),
            ..Default::default()
        };
        let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive");
        import::run::import(&folder.state(), &archive, &rules).unwrap();
        folder
    }

    fn state(&self) -> PathBuf {
        self.0.join("state")
    }

    fn path(&self, of: &str) -> String {
        self.0.join(of).to_string_lossy().into_owned()
    }

    fn settings(&self, rail: &str) {
        let text = format!("[import]\nsources = {:?}\n{rail}", self.path("sources"));
        std::fs::write(self.state().join("settings.toml"), text).unwrap();
    }

    /// The window, and the runtime its notices' timers need.
    fn boot(&self) -> (App, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let app = {
            let _inside = runtime.enter();
            let (app, _unrun) = App::boot(Options {
                state_dir: Some(self.state()),
                ..Options::default()
            });
            app
        };
        (app, runtime)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shows(app: &App, words: &str) -> bool {
    simulator(app.rail()).find(words).is_ok()
}

fn toggle(app: &mut App, key: &str) {
    let _ = app.update(Message::Group(GroupMessage::Toggle(key.to_string())));
}

fn open(app: &mut App, path: String) {
    let _ = app.update(Message::Project(ProjectMessage::Open(path)));
}

fn chats(app: &App) -> Vec<&ChatPane> {
    let panes = app.tab().grid.iter();
    panes
        .filter_map(|(_, id)| match &app.panes.get(id)?.body {
            Body::Chat(chat) => Some(chat),
            _ => None,
        })
        .collect()
}

#[test]
fn each_side_lists_its_own_groups() {
    let folder = Folder::new("sides");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    let chat = ["plan-spring", "Quiet", "household", "Archive"];
    let code = ["Products", "tide-times", "Other", "ledger-app"];
    for words in chat {
        assert!(shows(&app, words), "Chat does not list {words}");
    }
    for words in code {
        assert!(!shows(&app, words), "Chat lists {words}");
    }
    let _ = app.update(Message::Side(Side::Code));
    for words in code {
        assert!(shows(&app, words), "Code does not list {words}");
    }
    for words in chat {
        assert!(!shows(&app, words), "Code lists {words}");
    }
}

#[test]
fn a_heading_closes_and_is_still_closed_after_a_restart() {
    let folder = Folder::new("closed");
    {
        let (mut app, runtime) = folder.boot();
        let _inside = runtime.enter();
        assert!(!shows(&app, "Calendar"), "App starts closed");
        toggle(&mut app, "app");
        toggle(&mut app, "group:Quiet");
        assert!(shows(&app, "Calendar"));
        assert!(shows(&app, "Quiet") && !shows(&app, "household"));
        assert!(shows(&app, "1 project"));
    }
    let kept = Prefs::load(&folder.state()).headings;
    assert_eq!(kept.get("group:Quiet"), Some(&false));
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    assert!(shows(&app, "Calendar") && !shows(&app, "household"));
    toggle(&mut app, "group:Quiet");
    assert!(shows(&app, "household"));
}

#[test]
fn the_archive_opens_to_its_chats_and_hides_noise_and_held_titles() {
    let folder = Folder::new("archive");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    // One of them is held, as a personal chat that maps to nothing is.
    let mut kept = app.recent.iter_mut();
    let one = kept.find(|entry| entry.title == "A script to rename photos");
    one.unwrap().local_only = true;
    let archived: Vec<_> = app
        .recent
        .iter()
        .filter(|entry| entry.project.as_deref() == Some(import::ARCHIVE))
        .cloned()
        .collect();
    let (noise, listed): (Vec<_>, Vec<_>) = archived.into_iter().partition(|e| e.noise());
    assert_eq!((noise.len(), listed.len()), (1, 6));
    assert!(shows(&app, "6 chats"));
    toggle(&mut app, "archive");
    for entry in &listed {
        assert_eq!(
            shows(&app, &entry.title),
            !entry.local_only,
            "{}",
            entry.title
        );
    }
    assert!(!shows(&app, &noise[0].title));
    let _ = app.update(Message::Group(GroupMessage::SearchArchive));
    let search = app.search.as_ref().unwrap();
    assert_eq!(search.here.as_deref(), Some("Archive"));
    assert!(search.only_here);
}

#[test]
fn a_held_folder_opens_its_own_layout_with_a_chat_that_stays_here() {
    let folder = Folder::new("layout");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    open(&mut app, folder.path("sources/household"));
    assert_eq!(app.side(), Side::Chat);
    let held = chats(&app);
    assert_eq!((app.tab().grid.len(), held.len()), (3, 1));
    assert!(held[0].local_only);
    let here = |agent: &crate::chat::Agent| runs_on_this_machine(*agent);
    assert!(held[0].available.iter().all(here));
    assert!(here(&held[0].agent), "{:?}", held[0].agent);

    // A new chat there works in that folder, and is held too.
    let _ = app.update(Message::Shortcut(shortcuts::Action::NewChat));
    let new = chats(&app);
    assert_eq!(new[0].directory, Some(folder.path("sources/household")));
    assert!(new[0].local_only && here(&new[0].agent));

    // A repository opens on one chat that is not held, and the pinned
    // plan has the layout and is not held either.
    open(&mut app, folder.path("src/tide-times"));
    assert_eq!((app.tab().grid.len(), app.side()), (1, Side::Code));
    assert!(!chats(&app)[0].local_only);
    open(&mut app, folder.path("plan-spring"));
    assert_eq!((app.tab().grid.len(), app.side()), (3, Side::Chat));
    assert!(!chats(&app)[0].local_only);
}

#[test]
fn a_layout_changed_by_hand_is_there_after_a_restart() {
    let folder = Folder::new("kept");
    let household = folder.path("sources/household");
    let saved = {
        let (mut app, runtime) = folder.boot();
        let _inside = runtime.enter();
        open(&mut app, household.clone());
        let calendar = app.tab().grid.iter().map(|(_, id)| *id).find(|id| {
            matches!(
                app.panes.get(id).map(|pane| &pane.body),
                Some(Body::Calendar(_))
            )
        });
        let _ = app.close_pane(calendar.unwrap());
        app.workspace()
    };
    store::save(&folder.state(), &saved).unwrap();
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    open(&mut app, household);
    assert_eq!(app.tab().grid.len(), 2);
    assert!(chats(&app)[0].local_only);
}

#[test]
fn a_chat_already_open_is_held_once_the_file_says_so() {
    let folder = Folder::new("later");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    open(&mut app, folder.path("src/ledger-app"));
    assert!(!chats(&app)[0].local_only);
    folder.settings(&format!(
        "[[rail.groups]]\nname = \"Books\"\nprojects = [{:?}, \"foo\"]\nlocal_only = true\nside = \"code\"\n",
        folder.path("src/ledger-app"),
    ));
    let _ = app.update(Message::Bar(topbar::BarMessage::Toggle(
        topbar::Drawer::Settings,
    )));
    assert!(chats(&app)[0].local_only);
    assert!(runs_on_this_machine(chats(&app)[0].agent));

    // A slip in the file does not let the folder go.
    folder.settings("[rail]\ngruops = []\n");
    app.read_rail();
    assert!(app.listed.said().is_some());
    assert!(app.listed.holds(&folder.path("src/ledger-app")));
}

/// Whether the top bar has a tab with this name.
fn barred(app: &App, words: &str) -> bool {
    simulator(app.top_bar()).find(words).is_ok()
}

#[test]
fn each_side_has_its_own_tabs_and_goes_back_to_where_it_was_left() {
    let folder = Folder::new("tabs");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    open(&mut app, folder.path("sources/household"));
    open(&mut app, folder.path("src/tide-times"));
    // Opening a code project took the switch to Code, and its bar is Code's.
    assert_eq!(app.side(), Side::Code);
    assert!(barred(&app, "tide-times") && !barred(&app, "household"));
    open(&mut app, folder.path("src/ledger-app"));
    // A narrow window has no switch, so its bar has both sides.
    let width = std::mem::replace(&mut app.width, 600.0);
    assert!(barred(&app, "household") && barred(&app, "ledger-app"));
    app.width = width;

    let _ = app.update(Message::Side(Side::Chat));
    assert_eq!(app.place(), Some(folder.path("sources/household").as_str()));
    assert!(barred(&app, "household"));
    assert!(!barred(&app, "tide-times") && !barred(&app, "ledger-app"));
    let tabs = app.tabs.len();
    let _ = app.update(Message::Side(Side::Code));
    assert_eq!(app.place(), Some(folder.path("src/ledger-app").as_str()));
    assert_eq!(app.tabs.len(), tabs, "a switch opens and closes nothing");

    // Home from a project is the Home of its side, and is gone back to.
    let _ = app.update(Message::Bar(topbar::BarMessage::Home));
    assert_eq!((app.place(), app.side()), (None, Side::Code));
    let _ = app.update(Message::Side(Side::Chat));
    assert!(app.place().is_some());
    let _ = app.update(Message::Side(Side::Code));
    assert_eq!((app.place(), app.side()), (None, Side::Code));
    // The keys count the tabs that are shown.
    let _ = app.update(Message::Shortcut(shortcuts::Action::GoToTab(1)));
    assert_eq!(app.side(), Side::Code);
    assert!(app.place().is_some());
}

#[test]
fn one_press_shows_the_titles_of_held_chats_and_it_is_kept() {
    let folder = Folder::new("titles");
    let (mut app, runtime) = folder.boot();
    let _inside = runtime.enter();
    open(&mut app, folder.path("sources/household"));
    assert!(shows(&app, sessions::HIDDEN_TITLE));
    assert!(!shows(&app, "Draught in the back bedroom"));
    let sent: Vec<Message> = {
        let mut ui = simulator(app.rail());
        assert!(ui.click("Show titles").is_ok());
        ui.into_messages().collect()
    };
    for message in sent {
        let _ = app.update(message);
    }
    assert!(shows(&app, "Draught in the back bedroom"));
    assert!(!shows(&app, sessions::HIDDEN_TITLE) && !shows(&app, "Show titles"));
    assert!(Prefs::load(&folder.state()).show_held);
    let _ = app.open_search();
    assert!(app.search.as_ref().unwrap().reveal_held);
}

/// The wall a new chat in `folder` would start behind, as the window sends.
fn wall_of(
    app: &App,
    agent: Agent,
    mode: crate::chat::Mode,
    folder: &str,
) -> Result<Option<crate::chat::wall::Wall>, String> {
    let mut chat = ChatPane::new(
        agent,
        Some(folder.to_string()),
        mode,
        false,
        Default::default(),
    );
    chat.private = app.listed.private(app.state_dir.as_deref());
    let endpoints = crate::chat::harness::Endpoints::default();
    chat.wall(None, Some(Path::new(folder)), &endpoints)
}

#[test]
fn an_agent_that_can_edit_is_kept_out_unless_it_runs_on_this_mac() {
    use crate::chat::Mode;
    let folder = Folder::new("wall");
    let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive");
    let rail = format!(
        "[[rail.groups]]\nname = \"Quiet\"\nprojects = [{:?}]\nlocal_only = true\n",
        folder.path("plan-spring"),
    );
    let text = format!("archive = {archive:?}\n{rail}");
    folder.settings(&text);
    let (mut app, _runtime) = folder.boot();
    let code = folder.path("src/tide-times");
    let private = [
        archive.clone(),
        folder.0.join("plan-spring"),
        folder.0.join("sources/household"),
        folder.state().join("chats"),
        folder.state().join("workspace.json"),
    ];
    for agent in [Agent::Claude, Agent::Codex, Agent::Antigravity] {
        let wall = wall_of(&app, agent, Mode::Edit, &code).unwrap().unwrap();
        for path in &private {
            assert!(wall.covers(path), "{agent:?} {}", path.display());
        }
        assert!(!wall.covers(Path::new(&code)));
        // Nor can it be started in one.
        let held = folder.path("sources/household");
        let told = wall_of(&app, agent, Mode::Edit, &held).unwrap_err();
        assert!(told.contains("Nothing was sent"), "{told}");
    }
    // A model on this Mac reads the held folder its chat works in.
    let held = folder.path("sources/household");
    assert_eq!(wall_of(&app, Agent::Local, Mode::Edit, &held), Ok(None));
    // A slip in the file does not take the archive's wall down.
    folder.settings(&format!("archve = \"x\"\n{rail}"));
    app.read_rail();
    let wall = wall_of(&app, Agent::Claude, Mode::Edit, &code);
    assert!(wall.unwrap().unwrap().covers(&archive));
}
