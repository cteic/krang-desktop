//! The strip of icons at the far left, through the app's own messages.
//! Each test has a state folder of its own.

use std::path::PathBuf;

use iced_test::selector::id;
use iced_test::simulator;

use super::side::Side;
use super::strip::{PAGES, Page, SETTINGS_ID, id_of};
use super::topbar::Drawer;
use super::{App, Body, Message, Options, Pinned, sessions};
use crate::style::Step;

struct Bench {
    dir: PathBuf,
    app: App,
}

impl Bench {
    fn new(name: &str) -> Self {
        let name = format!("krang-strip-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let (mut app, _unrun) = App::boot(Options {
            layouts: Vec::new(),
            fresh: true,
            selftest: None,
            state_dir: Some(dir.join("state")),
        });
        app.persist = false;
        app.width = 1280.0;
        Self { dir, app }
    }

    /// Presses an icon of the strip, and gives the app what that sent.
    fn press(&mut self, icon: &'static str) {
        let mut ui = simulator(self.app.view());
        assert!(ui.click(id(icon)).is_ok(), "the strip has no {icon}");
        for message in ui.into_messages().collect::<Vec<Message>>() {
            let _unrun = self.app.update(message);
        }
    }

    fn page(&self, pinned: Pinned) -> Page {
        let pages = self.app.strip_pages();
        let found = pages.into_iter().find(|page| page.pinned == pinned);
        found.unwrap()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn every_page_has_an_icon_on_both_sides_of_the_switch() {
    let mut bench = Bench::new("both");
    for side in [Side::Chat, Side::Code] {
        let _unrun = bench.app.update(Message::Side(side));
        let mut ui = simulator(bench.app.strip());
        for pinned in PAGES {
            assert!(ui.find(id(id_of(pinned))).is_ok(), "{pinned:?} on {side:?}");
        }
        assert!(ui.find(id(SETTINGS_ID)).is_ok());
    }
    // The rail no longer lists the pages by name.
    let mut rail = simulator(bench.app.rail());
    for words in ["Dashboard", "App", "Reviews", "Plugins"] {
        assert!(rail.find(words).is_err(), "the rail lists {words:?}");
    }
}

#[test]
fn a_press_goes_to_the_page_marks_it_and_takes_the_switch_with_it() {
    let mut bench = Bench::new("press");
    assert_eq!(bench.app.side(), Side::Chat);
    bench.press(id_of(Pinned::Reviews));
    assert_eq!(bench.app.pinned_of(bench.app.tab()), Some(Pinned::Reviews));
    assert_eq!(bench.app.side(), Side::Code, "Reviews is a Code page");
    assert!(bench.page(Pinned::Reviews).shown);
    assert!(!bench.page(Pinned::Dashboard).shown);
    // Usage is on both sides, and leaves the switch where it is.
    bench.press(id_of(Pinned::Usage));
    assert_eq!(bench.app.side(), Side::Code);
    assert!(bench.page(Pinned::Usage).shown && !bench.page(Pinned::Reviews).shown);
    bench.press(id_of(Pinned::Dashboard));
    assert_eq!(bench.app.side(), Side::Chat);
    // Exactly one icon is marked.
    let marked = bench.app.strip_pages();
    assert_eq!(marked.iter().filter(|page| page.shown).count(), 1);
}

#[test]
fn settings_is_at_the_foot_and_opens_the_panel() {
    let mut bench = Bench::new("settings");
    bench.press(SETTINGS_ID);
    assert_eq!(bench.app.bar.drawer, Some(Drawer::Settings));
    bench.press(SETTINGS_ID);
    assert_eq!(bench.app.bar.drawer, None);
    // A narrow window has no strip, so its top bar keeps the cog.
    bench.app.width = 820.0;
    assert!(simulator(bench.app.view()).find(id(SETTINGS_ID)).is_err());
}

#[test]
fn the_dashboard_icon_says_when_a_chat_wants_something() {
    let mut bench = Bench::new("dot");
    assert_eq!(bench.page(Pinned::Dashboard).marker, None);
    bench.app.live = sessions::tests::board();
    assert_eq!(bench.page(Pinned::Dashboard).marker, Some(Step::Waiting));
    assert_eq!(bench.page(Pinned::Calendar).marker, None);
}

#[test]
fn reviews_keeps_its_count_once_a_reviews_page_has_read_the_pull_requests() {
    let mut bench = Bench::new("count");
    // Nothing is open to count from, so no number is shown.
    assert_eq!(bench.page(Pinned::Reviews).count, None);
    let _unrun = bench.app.update(Message::Pinned(Pinned::Reviews));
    let id = bench.app.focused_id().unwrap();
    let made_up = super::reviews::tests::pane();
    bench.app.panes.get_mut(&id).unwrap().body = Body::Reviews(Box::new(made_up));
    assert_eq!(bench.page(Pinned::Reviews).count, Some(1));
    assert!(simulator(bench.app.strip()).find("1").is_ok());
    // It stays while another page is on show.
    let _unrun = bench.app.update(Message::Pinned(Pinned::Usage));
    assert_eq!(bench.page(Pinned::Reviews).count, Some(1));
}
