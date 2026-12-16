//! Ticking issues off, through the dashboard's own buttons, against
//! `scripts/fake-krang` over a copy of its made-up issues.

use super::desk::Verdict;
use super::tests::{pane_of, send, shows, with_ui};
use super::*;
use crate::work::write::tests::Tracker;

/// The sensitive issue of the made-up tracker.
const SECRET: &str = "Reconcile the March payroll export";

fn pane(tracker: &Tracker) -> DashboardPane {
    let mut pane = pane_of(tracker.open(), None);
    send(&mut pane, DashboardMessage::Filter(Filter::All));
    pane
}

/// Gives the pane what a press sent. What it wants written is written here
/// and not handed back yet, so a test can look at the pane in between.
fn take(pane: &mut DashboardPane, tracker: &Tracker, sent: Vec<Message>) -> Option<DeskMessage> {
    let mut answer = None;
    for message in sent {
        match message {
            Message::Dashboard(_, DashboardMessage::Desk(message)) => {
                let job = pane.take(message)?;
                let written = job.run(&Ok(tracker.program.clone()));
                answer = Some(DeskMessage::Written(Arc::new(written)));
            }
            Message::Dashboard(_, message) => send(pane, message),
            other => panic!("the dashboard sent {other:?}"),
        }
    }
    answer
}

/// Presses the box in front of the issue with this title.
fn tick(pane: &mut DashboardPane, tracker: &Tracker, title: &str) -> Option<DeskMessage> {
    let sent = with_ui(pane, 1200.0, &Board::default(), |mut ui| {
        let found = ui.find(title).expect("the issue's title");
        let at = found.visible_bounds().expect("the title is on screen");
        ui.point_at((
            at.x - space::M - space::XS - measure::TICK / 2.0,
            at.y + at.height,
        ));
        let _ = ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect()
    });
    take(pane, tracker, sent)
}

fn press(pane: &mut DashboardPane, tracker: &Tracker, words: &str) -> Option<DeskMessage> {
    let sent = with_ui(pane, 1200.0, &Board::default(), |mut ui| {
        assert!(ui.click(words).is_ok(), "nothing to press reads {words:?}");
        ui.into_messages().collect()
    });
    take(pane, tracker, sent)
}

fn answer(pane: &mut DashboardPane, answer: Option<DeskMessage>) {
    let answer = answer.expect("something was written");
    assert!(pane.take(answer).is_none());
}

fn status(tracker: &Tracker, id: &str) -> Option<String> {
    let found = tracker.open().into_iter().find(|issue| issue.id == id);
    found.map(|issue| issue.status)
}

#[test]
fn a_tick_marks_an_issue_done_and_undo_brings_it_back() {
    let tracker = Tracker::new("tick", "");
    let mut pane = pane(&tracker);
    let title = "Try a column-level diff view";
    let said = tick(&mut pane, &tracker, title);
    // Until the tracker answers, the row stays and says what happens.
    assert!(shows(&pane, title) && shows(&pane, "Marking done..."));
    assert!(tick(&mut pane, &tracker, title).is_none());
    answer(&mut pane, said);
    assert!(!shows(&pane, title));
    assert!(shows(&pane, &format!("DEMO-16 {title}: marked done.")));
    assert_eq!(status(&tracker, "DEMO-16"), None);
    let said = press(&mut pane, &tracker, "Undo");
    answer(&mut pane, said);
    assert!(shows(&pane, title) && !shows(&pane, "Undo"));
    assert_eq!(status(&tracker, "DEMO-16").as_deref(), Some("backlog"));
}

#[test]
fn a_failure_leaves_the_row_and_shows_what_the_tracker_said() {
    let tracker = Tracker::new("fail", "FAKE_KRANG_SET=fail");
    let mut pane = pane(&tracker);
    let title = "Try a column-level diff view";
    let said = tick(&mut pane, &tracker, title);
    answer(&mut pane, said);
    assert!(shows(&pane, title) && !shows(&pane, "Undo"));
    let words = "DEMO-16 was not changed: conflict: DEMO-16 Try a column-level diff view was \
                 changed elsewhere.";
    assert!(shows(&pane, words));
    // The row can be ticked again, and the line can be put away.
    assert!(tick(&mut pane, &tracker, title).is_some());
    let _ = pane.take(DeskMessage::Dismiss);
    assert!(!shows(&pane, words));
}

#[test]
fn claimed_work_asks_for_a_second_press_and_undo_says_the_claim_is_gone() {
    let tracker = Tracker::new("claimed", "");
    let mut pane = pane(&tracker);
    let title = "Move the export to a streaming writer";
    let why = "codex has claimed this. Undo will not bring the claim back.";
    assert!(tick(&mut pane, &tracker, title).is_none());
    assert!(shows(&pane, why));
    assert_eq!(status(&tracker, "DEMO-9").as_deref(), Some("in_progress"));
    // The box itself is not the second press, so a double click is one.
    assert!(tick(&mut pane, &tracker, title).is_none());
    assert!(press(&mut pane, &tracker, "Keep").is_none());
    assert!(!shows(&pane, why));
    assert!(tick(&mut pane, &tracker, title).is_none());
    let said = press(&mut pane, &tracker, "Mark done");
    answer(&mut pane, said);
    assert_eq!(status(&tracker, "DEMO-9"), None);
    assert!(shows(
        &pane,
        &format!("DEMO-9 {title}: marked done. Undo does not bring back the claim of codex.")
    ));
    let said = press(&mut pane, &tracker, "Undo");
    answer(&mut pane, said);
    let back = tracker
        .open()
        .into_iter()
        .find(|issue| issue.id == "DEMO-9");
    assert_eq!(back.map(|issue| issue.claimed_by), Some(None));
}

#[test]
fn a_hidden_title_is_in_no_notice_no_error_and_no_briefing() {
    let brief = |pane: &mut DashboardPane| {
        let said = format!("Today.\n\n{SECRET} first.\n");
        send(pane, DashboardMessage::Briefing(Arc::new(Ok(said))));
    };
    let close = |verdict| DeskMessage::Close(vec![String::from("DEMO-14")], verdict);
    let run = |pane: &mut DashboardPane, tracker: &Tracker| {
        let job = pane.take(close(Verdict::NotDoing)).expect("a job");
        let written = job.run(&Ok(tracker.program.clone()));
        let _ = pane.take(DeskMessage::Written(Arc::new(written)));
    };
    let refuses = Tracker::new("hidden-fail", "FAKE_KRANG_SET=fail");
    let mut held = pane(&refuses);
    run(&mut held, &refuses);
    assert!(shows(
        &held,
        "DEMO-14 was not changed: what krang said holds a hidden title, so it is not shown."
    ));
    let tracker = Tracker::new("hidden", "");
    let mut pane = pane(&tracker);
    brief(&mut pane);
    run(&mut pane, &tracker);
    assert!(shows(&pane, "DEMO-14: marked not doing."));
    // The issue left the list, and the briefing still does not name it.
    assert!(!format!("{:?}", pane.rendered).contains("payroll"));
    send(&mut pane, DashboardMessage::Sensitive(true));
    let named = format!("DEMO-14 {SECRET}: marked not doing.");
    assert!(shows(&pane, &named));
}

#[test]
fn a_list_read_before_a_write_does_not_bring_the_issue_back() {
    let tracker = Tracker::new("late", "");
    let mut pane = pane(&tracker);
    let title = "Try a column-level diff view";
    let before = tracker.open();
    let said = tick(&mut pane, &tracker, title);
    answer(&mut pane, said);
    let late = DashboardMessage::Issues(0, Arc::new(Ok(before.clone())));
    send(&mut pane, late);
    assert!(!shows(&pane, title) && shows(&pane, "Undo"));
    // Open again in a newer list: someone else changed it, so no undo.
    let newer = DashboardMessage::Issues(pane.desk.version, Arc::new(Ok(before)));
    send(&mut pane, newer);
    assert!(shows(&pane, title) && !shows(&pane, "Undo"));
}

#[test]
fn several_issues_are_finished_and_undone_together() {
    let tracker = Tracker::new("bulk", "");
    let mut pane = pane(&tracker);
    for title in [
        "Try a column-level diff view",
        "Show the next low tide on the home screen",
    ] {
        assert!(press(&mut pane, &tracker, title).is_none());
    }
    assert!(shows(&pane, "2 selected"));
    let said = press(&mut pane, &tracker, "Mark done");
    answer(&mut pane, said);
    assert!(shows(&pane, "2 issues: marked done."));
    assert!(!shows(&pane, "2 selected"));
    assert_eq!(tracker.open().len(), 5);
    let said = press(&mut pane, &tracker, "Undo");
    answer(&mut pane, said);
    assert_eq!(tracker.open().len(), 7);
    assert_eq!(status(&tracker, "TIDE-3").as_deref(), Some("todo"));
}

#[test]
fn a_selection_with_claimed_work_asks_once_for_all_of_it() {
    let tracker = Tracker::new("bulk-claimed", "");
    let mut pane = pane(&tracker);
    assert!(press(&mut pane, &tracker, "Select all").is_none());
    assert!(shows(&pane, "7 selected"));
    assert!(press(&mut pane, &tracker, "Mark done").is_none());
    let why = "2 of these 7 are with an agent or in review. Undo will not bring a claim back.";
    assert!(shows(&pane, why));
    assert_eq!(tracker.open().len(), 7);
    let said = press(&mut pane, &tracker, "Mark 7 done");
    answer(&mut pane, said);
    assert_eq!(tracker.open().len(), 0);
    assert!(shows(&pane, "No open issues."));
}

#[test]
fn a_new_filter_drops_the_selection_so_no_row_out_of_sight_is_finished() {
    let tracker = Tracker::new("bulk-filter", "");
    let mut pane = pane(&tracker);
    assert!(press(&mut pane, &tracker, "Select all").is_none());
    assert!(press(&mut pane, &tracker, "Stale").is_none());
    assert!(!shows(&pane, "7 selected") && !shows(&pane, "Clear"));
    // Only the rows on show are selected.
    assert!(press(&mut pane, &tracker, "Select all").is_none());
    let chosen: Vec<&String> = pane.desk.selected().iter().collect();
    assert_eq!(chosen, ["DEMO-16"]);
}
