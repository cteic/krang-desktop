//! Made-up chats for the pictures of Search chats: the panel with its
//! results, the panel with none, and a chat opened at its match. See
//! `KRANG_SELFTEST_SHOW` in `selftest.rs` and `scripts/visual-check.sh`.

use iced::Task;

use crate::chat::Agent;
use crate::chat::event::AgentEvent;
use crate::chat::transcript::Transcript;
use crate::shell::chat_search::scan;
use crate::shell::history::{self, Saved};
use crate::shell::ledger;

use super::search::SearchMessage;
use super::{App, Message};

const DAY: u64 = 86_400;

/// One made-up chat: its title, project, agent, age in days and turns.
type Cast = (
    &'static str,
    &'static str,
    Agent,
    u64,
    &'static [(&'static str, &'static str)],
);

const LONG: &[(&str, &str)] = &[
    (
        "Read the March timesheets into the report",
        "Done: 212 rows read, 9 skipped.",
    ),
    (
        "Which nine were skipped?",
        "Rows 14, 40 and 77 have three columns. The other six have a blank date.",
    ),
    (
        "Show me row 14",
        "`Ada,2026-03-02,7.5`: the end date is missing, so the row has three columns.",
    ),
    (
        "Leave those three for now",
        "They stay skipped. The report says how many at its foot.",
    ),
    (
        "Why are rows with a blank date dropped?",
        "`in_range` treats a blank date as out of order, so the row is skipped before the report sees it. The fix is to let a date be absent, and to check the order only when both are there.",
    ),
    (
        "Make that change",
        "Done. Six rows come back, and the totals rise by 41.5 hours.",
    ),
    (
        "Run the tests",
        "All 18 pass, with a new one for a row with no end date.",
    ),
    (
        "Write the commit message",
        "Keep rows with a blank date in the March import.",
    ),
];

const CAST: &[Cast] = &[
    ("Blank dates on import", "demo-api", Agent::Claude, 2, LONG),
    (
        "Draw the tide curve",
        "tide-times",
        Agent::Codex,
        5,
        &[(
            "The tide table has a blank date on the 31st",
            "The source skips the 31st in short months. The curve joins the 30th to the 1st, so no date is drawn blank.",
        )],
    ),
    (
        "Round the hours",
        "demo-api",
        Agent::Claude,
        1,
        &[(
            "Where are the hours rounded?",
            "Only where they are printed, to one decimal place.",
        )],
    ),
    (
        "Parse dates in the ledger",
        "ledger-app",
        Agent::Gemini,
        24,
        &[(
            "Accept 2/3/26 as a date",
            "It reads as the 2nd of March. A blank date is kept as none, never as today.",
        )],
    ),
    (
        "Payroll for March",
        "ledger-app",
        Agent::Local,
        3,
        &[(
            "Check the payroll rows with a blank date",
            "Four rows. Their totals are not shown here.",
        )],
    ),
];

fn made_up(now: u64) -> Vec<Saved> {
    let home = dirs::home_dir().unwrap_or_default();
    CAST.iter()
        .enumerate()
        .map(|(index, (title, project, agent, days, turns))| {
            let mut transcript = Transcript::default();
            for (said, reply) in *turns {
                transcript.send(String::from(*said));
                transcript.apply(AgentEvent::Text(String::from(*reply)));
                transcript.exit(Some(0), "");
            }
            let folder = home.join("src").join(project);
            let at = now - days * DAY;
            Saved {
                id: format!("demo-search-{index}"),
                title: String::from(*title),
                named: true,
                agent: *agent,
                directory: Some(folder.to_string_lossy().into_owned()),
                project: Some(String::from(*project)),
                local_only: *agent == Agent::Local,
                created: at,
                updated: at,
                transcript,
                ..Saved::default()
            }
        })
        .collect()
}

/// Keeps the made-up chats, opens the panel and searches. `search-none`
/// looks for words no chat has, beside a file that cannot be read.
/// `search-open` opens the best result at its match.
pub(super) fn scene(app: &mut App, show: &str) -> Task<Message> {
    let Some(dir) = app.state_dir.clone() else {
        return Task::none();
    };
    for saved in made_up(ledger::now_seconds()) {
        let _ = history::save(&dir, &saved);
    }
    if show == "search-none" {
        let broken = history::chats_dir(&dir).join("demo-search-broken.json");
        let _ = std::fs::write(broken, "{\"id\":\"demo-search-broken\",\"transcr");
    }
    app.recent = history::list(&dir);
    let opened = app.open_search();
    let typed = match show {
        "search-none" => "\"tide table\" invoice",
        _ => "blank date",
    };
    let _ = app.search_update(SearchMessage::Typed(String::from(typed)));
    // Searched here and handed in, so the picture never waits on a thread.
    let Some((request, asked)) = app.search.as_ref().and_then(|search| search.pending()) else {
        return opened;
    };
    let found = scan::search(&dir, &request, &|| false, &mut |_| {});
    let _ = app.search_update(SearchMessage::Found(asked, found));
    match show {
        "search-open" => opened.chain(app.search_update(SearchMessage::Open(Some(0)))),
        _ => opened,
    }
}

/// Imports the made-up archive into the scene's state folder. The
/// personal domain folders are in `~/made-up-sources`, which
/// `scripts/made-up-data.sh` makes in its made-up home, so no picture
/// reads the real ones.
fn import_fixture(app: &mut App) -> Option<std::path::PathBuf> {
    let dir = app.state_dir.clone()?;
    let home = dirs::home_dir().unwrap_or_default();
    let tide = home
        .join("src")
        .join("tide-times")
        .to_string_lossy()
        .into_owned();
    let rules = crate::shell::import::place::Rules {
        projects: [(String::from("tide-times"), tide)].into(),
        aliases: [(String::from("Tide Times"), String::from("tide-times"))].into(),
        sources: home.join("made-up-sources"),
        held: Default::default(),
        subjects: Vec::new(),
    };
    let archive =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive");
    if let Err(why) = crate::shell::import::run::import(&dir, &archive, &rules) {
        eprintln!("krang-desktop: the made-up archive was not imported: {why}");
    }
    app.recent = history::list(&dir);
    Some(dir)
}

/// `search-source`: imported chats found and narrowed to one app.
/// `imported-chat`: a held imported chat, open. `imported-continue`: the
/// new chat that carries it on, with its draft. `rail-groups`: the rail
/// with the imported chats counted. `rail-personal`: a personal folder.
pub(super) fn imported(app: &mut App, show: &str) -> Task<Message> {
    let Some(dir) = import_fixture(app) else {
        return Task::none();
    };
    if show == "rail-groups" {
        return Task::none();
    }
    if show.starts_with("rail-personal") {
        let household = dirs::home_dir().unwrap_or_default();
        let household = household.join("made-up-sources/household");
        let opened = app.open_project(&household.to_string_lossy());
        // `rail-personal-settings`: with the panel open, so each pane is
        // at its narrowest.
        if show == "rail-personal-settings" {
            app.bar.settings = super::settings::Page::Chats;
            app.bar.drawer = Some(super::topbar::Drawer::Settings);
        }
        return opened;
    }
    if show == "search-source" {
        let opened = app.open_search();
        let _ = app.search_update(SearchMessage::Typed(String::from("tide app")));
        let claude = scan::SourceFilter::Imported(crate::shell::import::Source::Claude);
        let _ = app.search_update(SearchMessage::From(claude));
        let Some((request, asked)) = app.search.as_ref().and_then(|search| search.pending()) else {
            return opened;
        };
        let found = scan::search(&dir, &request, &|| false, &mut |_| {});
        let _ = app.search_update(SearchMessage::Found(asked, found));
        return opened;
    }
    let draught = app
        .recent
        .iter()
        .find(|entry| entry.title == "Draught in the back bedroom")
        .map(|entry| entry.id.clone());
    let Some(draught) = draught else {
        return Task::none();
    };
    let shown = app.reopen(&draught);
    match (show, app.pane_holding(&draught)) {
        ("imported-continue", Some(pane)) => shown.chain(app.continue_imported(pane)),
        _ => shown,
    }
}
