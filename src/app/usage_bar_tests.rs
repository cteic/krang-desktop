//! The bar along the bottom of the window, as a person reads it. Every
//! figure is made up, and each test has a state folder of its own.

use std::path::PathBuf;

use iced_test::simulator;

use super::topbar::{Drawer, Glance, Line};
use super::usage_bar::{count_words, figures, time_words};
use super::{App, Message, Options, sessions};
use crate::chat::Agent;
use crate::chat::state::State;
use crate::shell::spend::standing::{Level, Share};

struct Bench {
    dir: PathBuf,
    app: App,
}

impl Bench {
    fn new(name: &str) -> Self {
        let name = format!("krang-usage-bar-{name}-{}", std::process::id());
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

    fn shows(&self, words: &str) -> bool {
        simulator(self.app.usage_bar()).find(words).is_ok()
    }

    /// Presses the words in the bar, and gives the app what that sent.
    fn press(&mut self, words: &str) {
        let mut ui = simulator(self.app.usage_bar());
        assert!(ui.click(words).is_ok(), "the bar does not show {words:?}");
        for message in ui.into_messages().collect::<Vec<Message>>() {
            let _unrun = self.app.update(message);
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn share(used: f64, level: Level, window: &str, resets_in: u64, age: u64) -> Share {
    Share {
        used,
        level,
        window: window.into(),
        resets_in: Some(resets_in),
        age,
    }
}

fn line(agent: Agent, shares: Vec<Share>) -> Line {
    let tightest = shares
        .iter()
        .max_by(|a, b| a.used.total_cmp(&b.used))
        .cloned();
    Line {
        agent,
        tokens: 0,
        elsewhere: 0,
        level: tightest
            .as_ref()
            .map_or(Level::Unknown, |share| share.level),
        share: tightest,
        shares,
        back_in: None,
        local: false,
        says: String::new(),
    }
}

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

/// Claude Code with two limits, Codex with one read two hours ago, and a
/// model on this Mac.
fn glance() -> Glance {
    let mut local = line(Agent::Qwen, Vec::new());
    (local.local, local.level) = (true, Level::Clear);
    Glance {
        today: 12_640,
        elsewhere: 0,
        seconds: Some(3 * HOUR + 12 * 60),
        lines: vec![
            line(
                Agent::Codex,
                vec![share(0.84, Level::Near, "weekly", 3 * DAY, 2 * HOUR)],
            ),
            line(
                Agent::Claude,
                vec![
                    share(0.42, Level::Clear, "five hour", 2 * HOUR + 48 * 60, 60),
                    share(0.59, Level::Clear, "seven day", 4 * DAY, 60),
                ],
            ),
            local,
            line(Agent::Gemini, Vec::new()),
        ],
    }
}

#[test]
fn each_agent_with_an_allowance_shows_its_share_and_the_time_left() {
    let mut bench = Bench::new("shares");
    bench.app.bar.glance = glance();
    for words in ["C", "42%", "2 h 48 min", "59%", "4 d"] {
        assert!(bench.shows(words), "Claude Code does not show {words:?}");
    }
    // One limit says what the time is, and an old reading says how old.
    for words in ["X", "84%", "resets in 3 d, read 2 h ago"] {
        assert!(bench.shows(words), "Codex does not show {words:?}");
    }
    assert!(bench.shows("Q") && bench.shows("On this Mac"));
    // Gemini printed nothing, so the bar has no mark and no figure for it.
    assert!(!bench.shows("G"));
    assert!(!bench.shows("tokens today, no allowance read yet"));
}

#[test]
fn an_agent_that_is_out_says_so_and_when_it_is_back() {
    let mut out = line(Agent::Claude, Vec::new());
    (out.level, out.back_in) = (Level::Out, Some(40 * 60));
    assert_eq!(figures(&out).len(), 1);
    let mut bench = Bench::new("out");
    bench.app.bar.glance.lines = vec![out.clone()];
    assert!(bench.shows("Used up") && bench.shows("back in 40 min"));
    // A refusal that came with no reset time has no time made up for it.
    out.back_in = None;
    bench.app.bar.glance.lines = vec![out];
    assert!(bench.shows("Used up") && !bench.shows("back in 40 min"));
}

#[test]
fn with_no_allowance_read_the_bar_says_so_beside_the_tokens_of_today() {
    let mut bench = Bench::new("none");
    bench.app.bar.glance = Glance {
        today: 12_640,
        elsewhere: 0,
        seconds: None,
        lines: vec![line(Agent::Codex, Vec::new())],
    };
    assert!(bench.shows("12.6k"));
    assert!(bench.shows("tokens today, no allowance read yet"));
    assert!(!bench.shows("X"), "an agent with no figure has no mark");
    assert!(bench.shows("No agent time today"));
}

#[test]
fn the_right_end_counts_the_chats_and_the_time_agents_ran() {
    let mut bench = Bench::new("chats");
    bench.app.bar.glance = glance();
    bench.app.live = sessions::tests::board();
    for words in [
        "1 needs you",
        "1 blocked",
        "2 ready",
        "2 working",
        "3 h 12 min today",
    ] {
        assert!(bench.shows(words), "the bar does not show {words:?}");
    }
    assert_eq!(
        count_words(State::NeedsInput, 3),
        Some(String::from("3 need you"))
    );
    assert_eq!(count_words(State::Idle, 4), None);
    assert_eq!(time_words(Some(95)), "1 min today");
}

#[test]
fn a_narrow_window_keeps_the_marks_and_the_figures() {
    let mut bench = Bench::new("narrow");
    bench.app.bar.glance = glance();
    bench.app.live = sessions::tests::board();
    bench.app.width = 820.0;
    for words in ["C", "42%", "59%", "X", "84%"] {
        assert!(bench.shows(words), "a narrow bar does not show {words:?}");
    }
    for words in [
        "2 h 48 min",
        "On this Mac",
        "1 needs you",
        "3 h 12 min today",
    ] {
        assert!(!bench.shows(words), "a narrow bar shows {words:?}");
    }
}

#[test]
fn a_press_on_an_agent_opens_the_usage_panel() {
    let mut bench = Bench::new("press");
    bench.app.bar.glance = glance();
    assert_eq!(bench.app.bar.drawer, None);
    bench.press("42%");
    assert_eq!(bench.app.bar.drawer, Some(Drawer::Usage));
}
