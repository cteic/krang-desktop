//! These tests lay the pane out without a window, with iced's own test
//! simulator, and write to a folder of their own.

use std::sync::Mutex;

use iced_test::Simulator;
use iced_test::selector::Candidate;

use super::links::{self, LinkField};
use super::*;
use crate::app::worklog::calendars;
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

/// Fills in a name and a link as two pastes, and presses Add. A key in
/// each field shows that what is typed there is sent.
fn add(pane: &mut CalendarPane, name: &str, link: &str) {
    for (field, value) in [(LinkField::Name, name), (LinkField::Link, link)] {
        let mut ui = laid_out(pane, WIDE);
        assert!(ui.click(field.id(PANE)).is_ok(), "no field {field:?}");
        ui.typewrite("k");
        let sent: Vec<Message> = ui.into_messages().collect();
        let message = match (field, &sent[..]) {
            (LinkField::Name, [Message::Calendar(_, CalendarMessage::Name(key))]) => {
                assert_eq!(key, "k");
                CalendarMessage::Name(value.to_string())
            }
            (LinkField::Link, [Message::Calendar(_, CalendarMessage::Link(key))]) => {
                assert_eq!(key.typed(), "k");
                CalendarMessage::Link(Secret::new(value.to_string()))
            }
            _ => panic!("{field:?} sent something else"),
        };
        let _ = pane.update(PANE, message);
    }
    click(pane, WIDE, "Add");
}

fn gone(pane: &CalendarPane) {
    let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
}

#[test]
fn a_calendar_is_added_shown_and_removed_and_its_link_is_never_drawn() {
    let mut pane = monday("add");
    let link = format!(
        "file://{}/secret-abc123.ics",
        pane.dir.as_ref().unwrap().display()
    );
    let held = |pane: &CalendarPane| {
        let widths = [WIDE, NARROW].map(|width| words(pane, width).join(" "));
        widths
            .iter()
            .any(|words| words.contains("abc123") || words.contains("file:"))
            || format!("{:?}", pane.form).contains("abc123")
    };
    // With no calendar the way to add one is on show.
    assert_eq!(count(&pane, WIDE, "Add a calendar"), 1);
    assert_eq!(count(&pane, NARROW, "Add a calendar"), 1);
    add(&mut pane, "Work", &link);
    assert_eq!(pane.problem, None);
    assert!(pane.calendars.fetching);
    assert!(pane.form.link.typed().is_empty() && !held(&pane));
    settle(&mut pane, Ask::Old);
    // Its first fetch shows the week.
    assert_eq!(count(&pane, WIDE, "2 to 8 Mar 2026"), 1);
    assert_eq!(count(&pane, WIDE, "Stand-up"), 3);
    assert_eq!(count(&pane, WIDE, "Bank holiday · Work"), 1);
    assert!(!held(&pane));
    click(&mut pane, WIDE, "Calendars");
    assert!(!held(&pane) && count(&pane, WIDE, "fetched 09:00") == 1);

    // A failed fetch says why, and where is not said.
    std::fs::remove_file(pane.dir.as_ref().unwrap().join("secret-abc123.ics")).unwrap();
    pane.calendars.fetching = false;
    settle(&mut pane, Ask::All);
    let failed = "Not fetched: Work: the file could not be read. The last good copy is shown.";
    assert!(!held(&pane));
    assert_eq!(count(&pane, WIDE, failed), 1, "{:?}", words(&pane, WIDE));

    click(&mut pane, WIDE, "Remove");
    settle(&mut pane, Ask::Read);
    assert_eq!(count(&pane, WIDE, "Your calendars"), 0);
    assert_eq!(count(&pane, WIDE, "Remove") + count(&pane, WIDE, failed), 0);
    click(&mut pane, WIDE, "Week");
    assert_eq!(count(&pane, WIDE, "Stand-up"), 0);
    gone(&pane);
}

#[test]
fn a_bad_link_is_refused_without_being_quoted_and_nothing_is_fetched() {
    let mut pane = monday("bad");
    add(
        &mut pane,
        "Work",
        "http://calendar.example.com/private-abc123",
    );
    let refused = "That is not a link this app can read. It starts with https:// or webcal://, or it is the path of a file on this Mac.";
    assert_eq!(count(&pane, WIDE, refused), 1);
    assert!(!pane.calendars.fetching, "nothing was fetched");
    let all = words(&pane, WIDE).join(" ");
    assert!(!all.contains("abc123") && !all.contains("example.com"));
    // What was typed is still there to put right, under its dots.
    assert!(pane.form.link.typed().contains("abc123"));
    assert!(!format!("{:?}", CalendarMessage::Link(pane.form.link.clone())).contains("abc123"));
    assert!(
        !pane
            .dir
            .as_ref()
            .unwrap()
            .join("calendar-links.json")
            .exists()
    );
    gone(&pane);
}

#[test]
fn a_link_added_while_the_calendars_are_read_is_read_after() {
    let mut pane = monday("again");
    pane.view = Some(View::Calendars);
    pane.calendars.fetching = true;
    add(&mut pane, "Work", "/Users/demo/none.ics");
    assert_eq!(pane.again, Some(Ask::Old));
    settle(&mut pane, Ask::Read);
    assert!(pane.calendars.fetching && pane.again.is_none());
    // It cannot be fetched: the list stays, where it can be removed.
    settle(&mut pane, Ask::Old);
    assert_eq!(pane.shown(), View::Calendars);
    gone(&pane);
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

/// A second made-up calendar beside the first, with a swim on Monday.
const SWIM: &str = "BEGIN:VCALENDAR\n\
BEGIN:VEVENT\nSUMMARY:Swim\nDTSTART:20260302T070000Z\nDTEND:20260302T080000Z\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:School play\nDTSTART;VALUE=DATE:20260303\nEND:VEVENT\n\
END:VCALENDAR\n";

/// Adds Work and Family through the form, and fetches both.
fn two_calendars(name: &str) -> CalendarPane {
    let mut pane = monday(name);
    let dir = pane.dir.clone().unwrap();
    std::fs::write(dir.join("secret-def456.ics"), SWIM).unwrap();
    for (calendar, file) in [
        ("Work", "secret-abc123.ics"),
        ("Family", "secret-def456.ics"),
    ] {
        pane.view = Some(View::Calendars);
        add(&mut pane, calendar, &format!("{}/{file}", dir.display()));
        settle(&mut pane, Ask::Old);
    }
    pane
}

fn hues(pane: &CalendarPane) -> Vec<Hue> {
    let looks = pane.calendars.looks.iter();
    looks.map(|look| look.hue).collect()
}

#[test]
fn each_new_calendar_gets_its_own_colour_and_its_events_wear_it() {
    let pane = two_calendars("hues");
    assert_eq!(hues(&pane), [Hue::Blue, Hue::Orange]);
    let monday = &pane.days[0];
    let hue_of = |title: &str| {
        let found = monday.items.iter().find(|item| item.title == title);
        found.map(|item| item.what)
    };
    assert_eq!(hue_of("Stand-up"), Some(timeline::What::Event(Hue::Blue)));
    assert_eq!(hue_of("Swim"), Some(timeline::What::Event(Hue::Orange)));
    let tuesday = &pane.days[1].calendar.all_day;
    assert_eq!(
        tuesday,
        &[(String::from("School play · Family"), Hue::Orange)]
    );
    gone(&pane);
}

#[test]
fn a_hidden_calendar_leaves_the_week_and_the_day_and_frees_its_time() {
    let mut pane = two_calendars("hide");
    click(&mut pane, WIDE, "Calendars");
    // The tick is a checkbox named for its calendar.
    click(&mut pane, WIDE, "Work");
    assert!(!pane.calendars.look(0).shown && pane.calendars.look(1).shown);
    assert_eq!(count(&pane, WIDE, "fetched 09:00, hidden"), 1);
    click(&mut pane, WIDE, "Week");
    assert_eq!(count(&pane, WIDE, "Stand-up"), 0);
    assert_eq!(count(&pane, WIDE, "Bank holiday · Work"), 0);
    assert_eq!(count(&pane, WIDE, "Swim"), 1);
    click(&mut pane, WIDE, "Day");
    assert_eq!(count(&pane, WIDE, "Stand-up"), 0);
    assert_eq!(count(&pane, WIDE, "Swim"), 1);
    // The time the stand-up took is free to plan on.
    let today = pane.day;
    click(&mut pane, WIDE, "Week");
    click_slot(&mut pane, WIDE, today, 9 * 60 + 45);
    assert_eq!(pane.log.plans().count(), 1);
    // It was kept: ticked again, it is back at once, with nothing fetched.
    click(&mut pane, WIDE, "Calendars");
    click(&mut pane, WIDE, "Work");
    assert!(!pane.calendars.fetching);
    click(&mut pane, WIDE, "Week");
    assert_eq!(count(&pane, WIDE, "Stand-up"), 3);
    // Shown, it covers the slot: a click there opens the day instead.
    let wednesday = today + 2;
    click_slot(&mut pane, WIDE, wednesday, 9 * 60 + 45);
    assert_eq!(pane.log.plans().count(), 1);
    assert_eq!(pane.shown(), View::Day);
    gone(&pane);
}

#[test]
fn tick_and_colour_survive_a_restart_and_the_link_is_not_kept_with_them() {
    let mut pane = two_calendars("keep");
    click(&mut pane, WIDE, "Calendars");
    let mut ui = laid_out(&pane, WIDE);
    assert!(ui.click(links::colour_id(PANE, "Family")).is_ok());
    let sent: Vec<Message> = ui.into_messages().collect();
    send(&mut pane, sent);
    assert_eq!(count(&pane, WIDE, "Teal"), 1);
    click(&mut pane, WIDE, "Teal");
    assert_eq!(count(&pane, WIDE, "Teal"), 0, "the colours are put away");
    click(&mut pane, WIDE, "Family");
    assert_eq!(hues(&pane), [Hue::Blue, Hue::Teal]);

    let dir = pane.dir.clone().unwrap();
    let mut again = CalendarPane::open(Some(dir.clone()), pane.zone.clone(), pane.fixed);
    settle(&mut again, Ask::Read);
    assert_eq!(again.calendars.looks, pane.calendars.looks);
    assert!(again.calendars.look(0).shown && !again.calendars.look(1).shown);
    click(&mut again, WIDE, "Week");
    assert_eq!(count(&again, WIDE, "Swim"), 0);
    assert_eq!(count(&again, WIDE, "Stand-up"), 3);

    let kept = std::fs::read_to_string(dir.join("calendar-looks.json")).unwrap();
    for secret in ["abc123", "def456", "file:", "/"] {
        assert!(!kept.contains(secret), "{kept}");
    }
    assert!(kept.contains("\"teal\"") && kept.contains("\"shown\": false"));
    gone(&pane);
}

#[test]
fn a_small_pane_keeps_its_buttons_in_sight_and_its_notes_put_away() {
    let mut pane = monday("small");
    // With no calendar set the pane opens on the form that adds one.
    let _ = pane.update(PANE, CalendarMessage::Show(View::Day));
    let draw = |pane: &CalendarPane, click: bool| -> (bool, Vec<Message>) {
        let size = (310.0, 360.0);
        let mut ui = Simulator::with_size(iced::Settings::default(), size, pane.view(PANE));
        let later = ui.find("Later").unwrap();
        let bounds = iced_test::selector::Bounded::bounds(&later);
        assert!(bounds.x + bounds.width <= size.0, "{bounds:?}");
        let open = ui.find("Hide the notes").is_ok();
        if click {
            assert!(ui.click("Notes on this day").is_ok());
        }
        (open, ui.into_messages().collect())
    };
    let (open, sent) = draw(&pane, true);
    assert!(!open);
    send(&mut pane, sent);
    assert!(draw(&pane, false).0);
    // A tall pane has room for them.
    assert_eq!(count(&pane, NARROW, "Hide the notes"), 0);
}
