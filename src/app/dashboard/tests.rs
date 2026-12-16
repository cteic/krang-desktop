//! The dashboard laid out without a window, over made-up issues. No test
//! here may start the real `krang`.

use std::path::PathBuf;

use iced_test::Simulator;

use super::*;
use crate::app::sessions::tests::board;

const PANE: u64 = 7;
/// 2 March 2026 at 09:00 UTC.
const NOW: u64 = 1_772_442_000;

pub(super) const LISTING: &str = r#"[
  {"id":"DEMO-12","title":"Keep rows with a blank date","status":"todo","project":"demo-api",
   "priority":"high","sensitivity":"normal","approved":true,"updated_at":"2026-02-27T09:00:00.000Z"},
  {"id":"DEMO-9","title":"Stream the export","status":"in_progress","project":"demo-api",
   "priority":"medium","sensitivity":"normal","approved":true,"claimed_by":"codex"},
  {"id":"DEMO-7","title":"Document the import format","status":"in_review","project":"demo-api",
   "priority":"low","sensitivity":"normal","approved":true,"claimed_by":"claude-code"},
  {"id":"DEMO-14","title":"Reconcile the payroll export","status":"todo","project":"demo-api",
   "priority":"urgent","sensitivity":"sensitive","approved":true},
  {"id":"DEMO-16","title":"Try a column diff view","status":"backlog","project":"demo-api",
   "priority":"low","sensitivity":"normal","approved":false,"updated_at":"2025-11-20T09:00:00.000Z"},
  {"id":"TIDE-3","title":"Show the next low tide","status":"todo","project":"tide-times",
   "priority":"medium","sensitivity":"normal","approved":true}
]"#;

/// A pane that holds these issues and asked no tracker for them.
pub(super) fn pane_of(issues: Vec<Issue>, state_dir: Option<PathBuf>) -> DashboardPane {
    let mut pane = DashboardPane::empty(state_dir);
    (pane.now, pane.offset) = (NOW, 0);
    send(&mut pane, DashboardMessage::Issues(0, Arc::new(Ok(issues))));
    pane
}

fn pane() -> DashboardPane {
    pane_of(work::parse(LISTING).unwrap_or_default(), None)
}

pub(super) fn send(pane: &mut DashboardPane, message: DashboardMessage) {
    let _unrun = pane.update(PANE, message);
}

/// The pane as it is drawn in this width.
pub(super) fn with_ui<T>(
    pane: &DashboardPane,
    width: f32,
    live: &Board,
    look: impl FnOnce(Simulator<'_, Message>) -> T,
) -> T {
    let projects = Projects::default();
    let view = pane.view(PANE, style::Mode::Dark, true, &projects, live);
    let settings = iced_test::core::Settings::default();
    look(Simulator::with_size(settings, (width, 760.0), view))
}

pub(super) fn shows(pane: &DashboardPane, words: &str) -> bool {
    with_ui(pane, 1200.0, &Board::default(), |mut ui| {
        ui.find(words).is_ok()
    })
}

/// Clicks the text that reads `words` and gives the pane what it sent.
pub(super) fn click(pane: &mut DashboardPane, width: f32, words: &str) {
    let sent: Vec<Message> = with_ui(pane, width, &Board::default(), |mut ui| {
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        ui.into_messages().collect()
    });
    assert!(!sent.is_empty(), "{words:?} sends nothing");
    for message in sent {
        match message {
            Message::Dashboard(PANE, message) => send(pane, message),
            other => panic!("{words:?} sent {other:?}"),
        }
    }
}

#[test]
fn what_needs_the_owner_is_shown_first_and_a_filter_shows_the_rest() {
    let mut pane = pane();
    assert!(shows(&pane, "Document the import format"));
    assert!(shows(&pane, "Try a column diff view"));
    assert!(!shows(&pane, "Stream the export"));
    assert_eq!(pane.status_note(), "2 need you");
    click(&mut pane, 1200.0, "In progress");
    assert!(shows(&pane, "Stream the export"));
    assert!(!shows(&pane, "Document the import format"));
    click(&mut pane, 1200.0, "Ready");
    assert!(shows(&pane, "Show the next low tide"));
    send(
        &mut pane,
        DashboardMessage::Scope(Scope::Project("demo-api".into())),
    );
    assert!(!shows(&pane, "Show the next low tide"));
    click(&mut pane, 1200.0, "Stale");
    assert!(shows(&pane, "Try a column diff view"));
    assert!(shows(
        &pane,
        "demo-api · low · to approve · no change for 3 months"
    ));
    assert!(!shows(&pane, "Keep rows with a blank date"));
}

#[test]
fn there_is_no_stale_filter_when_the_tracker_dates_nothing() {
    let bare = LISTING.replace("updated_at", "other");
    let pane = pane_of(work::parse(&bare).unwrap_or_default(), None);
    assert!(shows(&pane, "Ready"));
    assert!(!shows(&pane, "Stale"));
}

#[test]
fn a_long_group_says_how_many_more_it_has() {
    let idea = |n: usize| format!(r#"{{"id":"DEMO-{n}","title":"Idea {n}","status":"backlog"}}"#);
    let listing: Vec<String> = (10..30).map(idea).collect();
    let issues = work::parse(&format!("[{}]", listing.join(","))).unwrap_or_default();
    let mut pane = pane_of(issues, None);
    send(&mut pane, DashboardMessage::Sensitive(true));
    assert!(shows(&pane, "Idea 17") && !shows(&pane, "Idea 18"));
    click(&mut pane, 1200.0, "Show 12 more");
    assert!(shows(&pane, "Idea 18"));
}

#[test]
fn a_narrow_pane_shows_the_issues_or_what_is_beside_them() {
    let mut pane = pane();
    let live = board();
    let look = |pane: &DashboardPane, words: &str| {
        with_ui(pane, 500.0, &live, |mut ui| ui.find(words).is_ok())
    };
    assert!(look(&pane, "Document the import format"));
    assert!(!look(&pane, "Pick a date format"));
    assert!(look(&pane, "Chats and briefing · 1 needs you"));
    send(&mut pane, DashboardMessage::Aside(true));
    assert!(look(&pane, "Pick a date format") && look(&pane, "Briefing"));
    assert!(!look(&pane, "Document the import format"));
    // A wide pane shows both, whatever the narrow one was set to.
    let both = with_ui(&pane, 1200.0, &live, |mut ui| {
        ui.find("Pick a date format").is_ok() && ui.find("Document the import format").is_ok()
    });
    assert!(both);
}

#[test]
fn a_hidden_title_is_on_no_filter_and_in_no_briefing() {
    let mut pane = pane();
    let said = String::from("Finish it today.\n\nReconcile the payroll export first.\n");
    send(&mut pane, DashboardMessage::Briefing(Arc::new(Ok(said))));
    send(&mut pane, DashboardMessage::Filter(Filter::All));
    let title = "Reconcile the payroll export";
    assert!(shows(&pane, briefing::HIDDEN) && !shows(&pane, title));
    let said = |pane: &DashboardPane| format!("{:?}", pane.rendered);
    assert!(said(&pane).contains("title hidden") && !said(&pane).contains("payroll"));
    click(&mut pane, 1200.0, "Show sensitive titles");
    assert!(shows(&pane, title) && said(&pane).contains(title));
}

#[test]
fn a_tracker_that_fails_says_so_and_the_last_list_stays() {
    let mut pane = pane();
    let failed = DashboardMessage::Issues(0, Arc::new(Err(String::from("no such command"))));
    send(&mut pane, failed);
    assert!(shows(
        &pane,
        "Krang Work did not answer: no such command. The list is from the last time it did."
    ));
    assert!(shows(&pane, "Document the import format"));
    assert_eq!(pane.status_note(), "Failed");
}

#[test]
fn the_choice_to_show_sensitive_titles_is_remembered_and_starts_off() {
    let dir = std::env::temp_dir().join(format!("krang-sensitive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open = || pane_of(work::parse(LISTING).unwrap_or_default(), Some(dir.clone()));
    let title = "Reconcile the payroll export";
    let mut first = open();
    send(&mut first, DashboardMessage::Filter(Filter::All));
    assert!(!shows(&first, title));
    let mut other = open();
    click(&mut first, 1200.0, "Show sensitive titles");
    assert!(shows(&first, title) && open().reveal);
    // A dashboard that was open all along follows when it reads again.
    send(&mut other, DashboardMessage::Refresh);
    assert!(other.reveal);
    click(&mut first, 1200.0, "Show sensitive titles");
    assert!(!shows(&first, title) && !open().reveal);
    // A folder that cannot be written to: the choice holds, and it says so.
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "a file").unwrap();
    click(&mut first, 1200.0, "Show sensitive titles");
    send(&mut first, DashboardMessage::Refresh);
    assert!(first.reveal && first.unkept.is_some());
    let _ = std::fs::remove_file(&dir);
}
