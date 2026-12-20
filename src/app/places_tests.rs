//! The top bar and the rail, through the app's own messages.

use std::path::PathBuf;

use super::rail::RailMessage;
use super::topbar::{BarMessage, Drawer};
use super::{Action, App, Message, Options, Pinned, ProjectMessage};
use crate::shell::prefs::{self, Paint, Prefs};

struct Bench {
    dir: PathBuf,
    app: App,
}

impl Bench {
    /// An app with two made-up projects open and its state in a folder of
    /// its own.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("krang-places-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for project in ["demo-api", "tide-times"] {
            std::fs::create_dir_all(dir.join(project)).unwrap();
        }
        let (app, _unrun) = App::boot(Options {
            layouts: Vec::new(),
            fresh: true,
            selftest: None,
            state_dir: Some(dir.join("state")),
        });
        let mut bench = Self { dir, app };
        bench.open("demo-api");
        bench.open("tide-times");
        bench
    }

    fn path(&self, project: &str) -> String {
        let path = std::fs::canonicalize(self.dir.join(project)).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn send(&mut self, message: Message) {
        let _unrun = self.app.update(message);
    }

    fn open(&mut self, project: &str) {
        let path = self.path(project);
        self.send(Message::Project(ProjectMessage::Open(path)));
    }

    fn place(&self) -> Option<String> {
        let place = self.app.place()?;
        Some(place.rsplit('/').next().unwrap_or(place).to_string())
    }

    fn kept(&self) -> Prefs {
        Prefs::load(&self.dir.join("state"))
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_place_shows_the_tab_it_last_had_open() {
    let mut bench = Bench::new("last");
    bench.open("demo-api");
    bench.send(Message::Shortcut(Action::NewChat));
    let second = bench.app.active;
    assert_eq!(bench.place().as_deref(), Some("demo-api"));
    bench.send(Message::Bar(BarMessage::Home));
    assert_eq!(bench.place(), None);
    bench.open("demo-api");
    assert_eq!(bench.app.active, second);
    // The keys go by the order of the bar: Home, then the projects.
    bench.send(Message::Shortcut(Action::GoToTab(0)));
    assert_eq!(bench.place(), None);
    bench.send(Message::Shortcut(Action::GoToTab(1)));
    assert!(bench.place().is_some());
}

#[test]
fn a_new_chat_at_home_has_no_project() {
    let mut bench = Bench::new("home");
    bench.send(Message::Bar(BarMessage::Home));
    bench.send(Message::Shortcut(Action::NewChat));
    assert_eq!(bench.place(), None);
}

#[test]
fn a_project_with_several_tabs_closes_on_the_second_press() {
    // The line that asks for a second press goes away on a timer.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _inside = runtime.enter();
    let mut bench = Bench::new("close");
    bench.open("demo-api");
    bench.send(Message::Shortcut(Action::NewChat));
    let path = bench.path("demo-api");
    let press = || Message::Bar(BarMessage::Close(path.clone()));
    bench.send(press());
    assert_eq!(bench.place().as_deref(), Some("demo-api"));
    bench.send(press());
    assert_eq!(bench.place(), None);
    assert!(!bench.app.projects_shown().contains(&path));
    // The other project and its tab are as they were.
    assert_eq!(bench.app.projects_shown(), [bench.path("tide-times")]);
    // One with a single tab needs one press.
    let other = bench.path("tide-times");
    bench.send(Message::Bar(BarMessage::Close(other)));
    assert!(bench.app.projects_shown().is_empty());
}

#[test]
fn closing_the_last_tab_of_a_project_goes_home() {
    let mut bench = Bench::new("tab");
    bench.open("demo-api");
    let index = bench.app.active;
    bench.send(Message::CloseTab(index));
    assert_eq!(bench.place(), None);
}

#[test]
fn the_rail_is_sized_by_its_edge_and_the_width_is_kept() {
    let mut bench = Bench::new("rail");
    let rail = Message::Rail;
    bench.send(rail(RailMessage::Grab));
    // The pointer is counted from the window's edge, past the strip.
    bench.send(rail(RailMessage::To(324.0 + crate::style::measure::STRIP)));
    assert_eq!(bench.kept().rail, prefs::RAIL);
    bench.send(rail(RailMessage::Drop));
    assert_eq!(bench.kept().rail, 320.0);
    bench.send(rail(RailMessage::Grab));
    bench.send(rail(RailMessage::To(20.0)));
    bench.send(rail(RailMessage::Drop));
    assert_eq!(bench.kept().rail, prefs::RAIL_LEAST);
    bench.send(rail(RailMessage::Reset));
    assert_eq!(bench.kept().rail, prefs::RAIL);
}

#[test]
fn a_panel_opens_and_shuts_and_a_theme_is_kept() {
    use super::settings::SettingsMessage;
    let mut bench = Bench::new("panel");
    bench.send(Message::Shortcut(Action::Settings));
    assert_eq!(bench.app.bar.drawer, Some(Drawer::Settings));
    bench.send(Message::Settings(SettingsMessage::Scale(1.25)));
    assert_eq!(bench.kept().scale, 1.25);
    bench.send(Message::Bar(BarMessage::Toggle(Drawer::Usage)));
    assert_eq!(bench.app.bar.drawer, Some(Drawer::Usage));
    bench.send(Message::Bar(BarMessage::Toggle(Drawer::Usage)));
    assert_eq!(bench.app.bar.drawer, None);
    // The colours are shared by every test here, so only the file is asked.
    let state = bench.dir.join("state");
    prefs::change(&state, |prefs| prefs.paint = Paint::Clay).unwrap();
    bench.send(Message::Pinned(Pinned::Usage));
    bench.send(Message::Settings(SettingsMessage::Scale(1.0)));
    assert_eq!(bench.kept().paint, Paint::Clay);
}

#[test]
fn a_react_native_project_offers_its_preview_and_opens_it_once() {
    let mut bench = Bench::new("native");
    assert!(!bench.app.is_native());
    let package = r#"{"dependencies":{"react-native":"0.80.0"}}"#;
    std::fs::write(bench.dir.join("demo-api/package.json"), package).unwrap();
    bench.open("demo-api");
    assert!(bench.app.is_native());
    let panes = bench.app.panes.len();
    bench.send(Message::ShowPreview);
    assert_eq!(bench.app.panes.len(), panes + 1);
    let tab = bench.app.active;
    bench.send(Message::Shortcut(Action::NewChat));
    bench.send(Message::ShowPreview);
    assert_eq!(bench.app.active, tab);
    // Home and the other project do not offer it.
    bench.open("tide-times");
    assert!(!bench.app.is_native());
    bench.send(Message::Bar(BarMessage::Home));
    assert!(!bench.app.is_native());
}

#[test]
fn preview_on_both_opens_one_pane_for_each_platform_or_says_which_is_missing() {
    use super::Body;
    use crate::preview::{Platform, tools::Tools};
    let mut bench = Bench::new("both");
    let package = r#"{"dependencies":{"react-native":"0.80.0"}}"#;
    std::fs::write(bench.dir.join("demo-api/package.json"), package).unwrap();
    bench.open("demo-api");
    let platforms = |app: &App| {
        let mut found: Vec<Option<Platform>> = app
            .panes
            .values()
            .filter_map(|pane| match &pane.body {
                Body::Preview(preview) => Some(preview.platform),
                _ => None,
            })
            .collect();
        found.sort_by_key(|platform| platform.map(Platform::word));
        found
    };
    let tools = |xcrun: bool, adb: bool| Tools {
        xcrun: xcrun.then(|| PathBuf::from("/demo/xcrun")),
        developer: None,
        adb: adb.then(|| PathBuf::from("/demo/adb")),
        emulator: None,
    };
    bench.send(Message::PreviewBothFound(tools(true, true)));
    assert_eq!(
        platforms(&bench.app),
        [Some(Platform::Android), Some(Platform::Ios)]
    );
    assert!(bench.app.notice.is_none());
    // A saved layout keeps each pane to its platform.
    let words: Vec<Option<String>> = bench
        .app
        .panes
        .keys()
        .filter_map(|id| match bench.app.pane_spec(*id)?.kind {
            crate::shell::layout::PaneKind::Preview { platform, .. } => Some(platform),
            _ => None,
        })
        .collect();
    assert!(words.contains(&Some(String::from("android"))), "{words:?}");
    assert!(words.contains(&Some(String::from("ios"))), "{words:?}");

    // The notice's timer needs a runtime.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let mut bench = Bench::new("one");
    bench.send(Message::PreviewBothFound(tools(true, false)));
    assert_eq!(platforms(&bench.app), [Some(Platform::Ios)]);
    let (_, said) = bench.app.notice.clone().unwrap();
    assert!(said.starts_with("Android is left out"), "{said}");
}

/// Whether the top bar, or the rail, shows these words.
fn bar_shows(app: &App, words: &str) -> bool {
    iced_test::simulator(app.top_bar()).find(words).is_ok()
}

fn rail_shows(app: &App, words: &str) -> bool {
    iced_test::simulator(app.rail()).find(words).is_ok()
}

impl Bench {
    /// Names the tab on show, so a test can look for it.
    fn name_tab(&mut self, name: &str) {
        let tab = self.app.tab_mut();
        (tab.title, tab.named) = (name.to_string(), true);
    }

    /// Presses these words in the whole window.
    fn press(&mut self, words: &str) {
        let mut ui = iced_test::simulator(self.app.view());
        assert!(
            ui.click(words).is_ok(),
            "the window does not show {words:?}"
        );
        for message in ui.into_messages().collect::<Vec<Message>>() {
            self.send(message);
        }
    }

    /// Two named tabs in demo-api, one in tide-times and one at Home, in a
    /// wide window.
    fn with_tabs(name: &str) -> Self {
        let mut bench = Self::new(name);
        bench.app.width = 1280.0;
        bench.open("demo-api");
        bench.name_tab("Blank dates");
        bench.send(Message::Shortcut(Action::NewChat));
        bench.name_tab("Export pages");
        bench.open("tide-times");
        bench.name_tab("Tide curve");
        bench.send(Message::Bar(BarMessage::Home));
        bench.send(Message::Shortcut(Action::NewChat));
        bench.name_tab("Weekend plan");
        bench
    }
}

#[test]
fn the_top_bar_names_the_place_and_lists_only_its_tabs() {
    let mut bench = Bench::with_tabs("bar");
    assert!(bar_shows(&bench.app, "Home") && bar_shows(&bench.app, "Weekend plan"));
    for words in ["Blank dates", "Export pages", "Tide curve"] {
        assert!(!bar_shows(&bench.app, words), "Home's bar lists {words:?}");
    }
    // A page is in the strip, not among the tabs.
    bench.send(Message::Pinned(Pinned::Dashboard));
    assert!(bar_shows(&bench.app, "Weekend plan"));
    assert!(!bar_shows(&bench.app, "Dashboard"));

    bench.open("demo-api");
    for words in ["demo-api", "Blank dates", "Export pages"] {
        assert!(bar_shows(&bench.app, words), "the bar has no {words:?}");
    }
    for words in ["Home", "tide-times", "Tide curve", "Weekend plan"] {
        assert!(!bar_shows(&bench.app, words), "the bar lists {words:?}");
    }
    // The tabs are no longer rows of the rail.
    assert!(!rail_shows(&bench.app, "Blank dates"));
}

#[test]
fn a_press_on_a_tab_in_the_bar_shows_it() {
    let mut bench = Bench::with_tabs("tab-press");
    bench.open("demo-api");
    let second = bench.app.active;
    bench.press("Blank dates");
    assert_ne!(bench.app.active, second);
    assert_eq!(bench.app.tab().title, "Blank dates");
    assert_eq!(bench.place().as_deref(), Some("demo-api"));
}

#[test]
fn the_rail_is_where_another_place_is_chosen() {
    let mut bench = Bench::with_tabs("rail-places");
    bench.open("demo-api");
    // Both projects are rows of the rail, in a project as at Home.
    assert!(rail_shows(&bench.app, "demo-api") && rail_shows(&bench.app, "tide-times"));
    // The open one has its documents under it.
    assert!(rail_shows(&bench.app, "Documents"));
    bench.press("tide-times");
    assert_eq!(bench.place().as_deref(), Some("tide-times"));
    assert!(bar_shows(&bench.app, "Tide curve") && !bar_shows(&bench.app, "Blank dates"));
    // Home has no project open, so no documents row. Its Code side lists
    // the same projects.
    bench.send(Message::Bar(BarMessage::Home));
    bench.send(Message::Side(super::side::Side::Code));
    assert!(rail_shows(&bench.app, "demo-api") && !rail_shows(&bench.app, "Documents"));
}

#[test]
fn the_rail_lists_the_panes_of_a_tab_that_has_several() {
    let mut bench = Bench::with_tabs("panes");
    bench.open("demo-api");
    assert!(!rail_shows(&bench.app, "This tab"));
    bench.send(Message::Shortcut(Action::SplitRight));
    assert!(rail_shows(&bench.app, "This tab"));
    assert!(rail_shows(&bench.app, "Terminal"));
}

#[test]
fn the_keys_and_a_narrow_window_are_as_they_were() {
    let mut bench = Bench::with_tabs("keys");
    // Cmd+1 is Home and Cmd+2 the first project, as before.
    bench.send(Message::Shortcut(Action::GoToTab(1)));
    let first = bench.app.projects_shown()[0].clone();
    assert_eq!(bench.app.place(), Some(first.as_str()));
    bench.send(Message::Shortcut(Action::GoToTab(0)));
    assert_eq!(bench.place(), None);
    // Cmd+Shift+] steps through the tabs of the place.
    bench.open("demo-api");
    let from = bench.app.active;
    bench.send(Message::Shortcut(Action::NextTab));
    assert_ne!(bench.app.active, from);
    assert_eq!(bench.place().as_deref(), Some("demo-api"));
    // A narrow window has no rail, so its top bar still lists the places.
    bench.app.width = 820.0;
    for words in ["Home", "demo-api", "tide-times"] {
        assert!(
            bar_shows(&bench.app, words),
            "a narrow bar has no {words:?}"
        );
    }
}
