//! These tests lay the pane out without a window, with iced's own test
//! simulator, and write to a folder of their own.

use std::sync::Mutex;

use iced_test::Simulator;
use iced_test::selector::Candidate;

use super::*;
use crate::app::worklog::calendars;
use crate::shell::worklog::feeds::Secret;
use crate::shell::worklog::zone::tests::dublin_in_spring;

const PANE: u64 = 4;
const WIDE: f32 = 1200.0;
const NARROW: f32 = 500.0;
/// 09:00 UTC on Monday 2 March 2026.
const MONDAY: u64 = 1_772_442_000;

const FEED: &str = "BEGIN:VCALENDAR\n\
BEGIN:VEVENT\nSUMMARY:Stand-up\nDTSTART:20260302T093000Z\nDTEND:20260302T103000Z\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Review\nDTSTART:20260303T100000Z\nDTEND:20260303T110000Z\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Bank holiday\nDTSTART;VALUE=DATE:20260305\nEND:VEVENT\n\
END:VCALENDAR\n";

/// A pane on a new folder with two made-up projects.
fn pane(name: &str, zone: Zone, now: u64) -> CalendarPane {
    let dir = std::env::temp_dir().join(format!("krang-calendar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let projects = r#"{"list":[{"path":"/Users/demo/src/tide-times","opened":5},
        {"path":"/Users/demo/src/demo-api","favourite":true,"opened":1}]}"#;
    std::fs::write(dir.join("projects.json"), projects).unwrap();
    std::fs::write(dir.join("secret-abc123.ics"), FEED).unwrap();
    let mut pane = CalendarPane::open(Some(dir), zone, Some(now));
    settle(&mut pane, Ask::Read);
    pane
}

fn monday(name: &str) -> CalendarPane {
    pane(name, Zone::fixed("UTC", 0), MONDAY)
}

/// Does what the window does off its thread.
fn settle(pane: &mut CalendarPane, ask: Ask) {
    let dir = pane.dir.clone().unwrap();
    let read = calendars::fetched(&dir, &pane.zone, pane.now, ask);
    let _ = pane.update(PANE, CalendarMessage::Fetched(Arc::new(read)));
}

fn laid_out(pane: &CalendarPane, width: f32) -> Simulator<'_, Message> {
    Simulator::with_size(iced::Settings::default(), (width, 1400.0), pane.view(PANE))
}

/// Every text the pane draws, with what its fields hold.
fn words(pane: &CalendarPane, width: f32) -> Vec<String> {
    let found: Arc<Mutex<Vec<String>>> = Arc::default();
    let all = Arc::clone(&found);
    let _ = laid_out(pane, width).find(move |candidate: Candidate<'_>| -> Option<()> {
        let words = match candidate {
            Candidate::Text { content, .. } => content.to_string(),
            Candidate::TextInput { state, .. } => state.text().to_string(),
            _ => return None,
        };
        all.lock().unwrap().push(words);
        None
    });
    let found = found.lock().unwrap().clone();
    assert!(found.len() > 5, "the pane was laid out");
    found
}

fn count(pane: &CalendarPane, width: f32, word: &str) -> usize {
    let all = words(pane, width);
    all.iter().filter(|found| found.as_str() == word).count()
}

fn click(pane: &mut CalendarPane, width: f32, at: impl Into<String>) {
    let at: String = at.into();
    let mut ui = laid_out(pane, width);
    assert!(
        ui.click(at.as_str()).is_ok(),
        "nothing to click reads {at:?}"
    );
    send(pane, ui.into_messages().collect());
}

fn click_slot(pane: &mut CalendarPane, width: f32, day: i64, minutes: i64) {
    let mut ui = laid_out(pane, width);
    let slot = timeline::slot_id(PANE, day, minutes);
    assert!(ui.click(slot).is_ok(), "no slot at {minutes} minutes");
    send(pane, ui.into_messages().collect());
}

fn send(pane: &mut CalendarPane, sent: Vec<Message>) {
    assert!(!sent.is_empty(), "the click sent nothing");
    for message in sent {
        if let Message::Calendar(PANE, message) = message {
            let _ = pane.update(PANE, message);
        }
    }
}

fn gone(pane: &CalendarPane) {
    let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
}

#[test]
fn a_free_time_of_any_day_plans_a_block_beside_what_overlaps_it() {
    let mut pane = monday("plan");
    let tuesday = pane.day + 1;
    click(&mut pane, WIDE, "Week");
    click(&mut pane, WIDE, "Plan on: demo-api");
    click(&mut pane, WIDE, "tide-times");
    click_slot(&mut pane, WIDE, tuesday, 9 * 60 + 45);
    assert_eq!(count(&pane, WIDE, "Plan 09:45 to 10:45"), 1);
    let plan = pane.log.plans().next().cloned().unwrap();
    assert_eq!(plan.project, "/Users/demo/src/tide-times");
    assert_eq!(plan.start, MONDAY + 86_400 + 2700);
    // The stand-up, the plan and the review touch: one group, in lanes.
    let dir = pane.dir.clone().unwrap();
    let link = Secret::new(format!("{}/secret-abc123.ics", dir.display()));
    crate::shell::worklog::links::add(&dir, "Work", &link).unwrap();
    settle(&mut pane, Ask::All);
    let (places, groups) = timeline::place(&pane.days[1].items, timeline::MORNING);
    assert_eq!((places.len(), groups.len(), groups[0].lanes), (3, 1, 3));
    // A click on a block opens its day, where there is room for buttons.
    assert_eq!(count(&pane, WIDE, "Done"), 0);
    click(&mut pane, WIDE, "Plan 09:45 to 10:45");
    assert_eq!(count(&pane, WIDE, "Tue 3 Mar 2026"), 1);
    click(&mut pane, WIDE, "Done");
    assert_eq!(count(&pane, WIDE, "09:45 to 10:45 · worked 1 h"), 1);
    click(&mut pane, WIDE, "Today");
    assert_eq!(count(&pane, WIDE, "Mon 2 Mar 2026"), 1);
    gone(&pane);
}

#[test]
fn a_narrow_pane_shows_the_day_and_moves_a_day_at_a_time() {
    let mut pane = monday("narrow");
    click(&mut pane, WIDE, "Week");
    assert_eq!(count(&pane, NARROW, "2 to 8 Mar 2026"), 0);
    assert_eq!(count(&pane, NARROW, "Mon 2 Mar 2026"), 1);
    click(&mut pane, NARROW, "Earlier");
    assert_eq!(count(&pane, NARROW, "Sun 1 Mar 2026"), 1);
    assert_eq!(count(&pane, WIDE, "23 Feb to 1 Mar 2026"), 1);
    click(&mut pane, WIDE, "Later");
    assert_eq!(count(&pane, WIDE, "2 to 8 Mar 2026"), 1);
    gone(&pane);
}

#[test]
fn a_week_with_a_clock_change_keeps_every_time_on_its_hour() {
    // 10:00 in Dublin on Sunday 29 March 2026, nine hours after the
    // clocks went on.
    let sunday = MONDAY + 27 * 86_400;
    let mut pane = pane("clocks", dublin_in_spring(), sunday);
    let dir = pane.dir.clone().unwrap();
    let feed = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Stand-up\n\
DTSTART;TZID=Europe/Dublin:20260323T093000\nDURATION:PT15M\nRRULE:FREQ=DAILY\nEND:VEVENT\nEND:VCALENDAR\n";
    std::fs::write(dir.join("secret-abc123.ics"), feed).unwrap();
    let link = Secret::new(format!("{}/secret-abc123.ics", dir.display()));
    crate::shell::worklog::links::add(&dir, "Work", &link).unwrap();
    settle(&mut pane, Ask::All);
    click(&mut pane, WIDE, "Week");
    let half_past_nine = |pane: &CalendarPane| {
        let mut days = pane.days.iter();
        days.all(|day| day.items.len() == 1 && day.items[0].start == 570)
    };
    assert_eq!(count(&pane, WIDE, "23 to 29 Mar 2026"), 1);
    assert!(pane.days.len() == 7 && half_past_nine(&pane));
    let today = pane.day;
    click_slot(&mut pane, WIDE, today, 14 * 60);
    // 14:00 in Dublin is 13:00 UTC from that day on.
    let plan = pane.log.plans().next().unwrap();
    assert_eq!(
        (plan.start, plan.end),
        (sunday + 4 * 3600, Some(sunday + 5 * 3600))
    );
    click(&mut pane, WIDE, "Later");
    assert_eq!(count(&pane, WIDE, "30 Mar to 5 Apr 2026"), 1);
    assert!(half_past_nine(&pane));
    gone(&pane);
}

#[test]
fn a_pane_left_open_over_midnight_moves_to_the_new_day() {
    let mut pane = monday("overnight");
    pane.fixed = Some(MONDAY + 7 * 86_400);
    let _ = pane.update(PANE, CalendarMessage::Tick);
    click(&mut pane, WIDE, "Week");
    assert_eq!(count(&pane, WIDE, "9 to 15 Mar 2026"), 1);
    gone(&pane);
}
