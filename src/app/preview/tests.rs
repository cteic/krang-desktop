use super::*;
use crate::chat::Agent;
use crate::preview::Platform;
use crate::preview::project::Kind;
use crate::preview::touch::{Gesture, Key};

fn device(platform: Platform, id: &str, power: Power) -> Device {
    Device {
        platform,
        id: String::from(id),
        name: format!("{id} name"),
        system: String::from("demo 1"),
        power,
    }
}

fn tools() -> Tools {
    Tools {
        xcrun: None,
        developer: None,
        adb: Some(PathBuf::from("/fake/adb")),
        emulator: None,
    }
}

fn picture() -> Picture {
    Picture {
        handle: iced::advanced::image::Handle::from_rgba(1, 2, vec![255; 8]),
        shown: (1, 2),
        screen: (100, 200),
        mark: 7,
    }
}

/// A pane that has looked and found these, with no task run.
fn pane(devices: Vec<Device>) -> PreviewPane {
    let (mut pane, _) = PreviewPane::new(1, None);
    let found = Found {
        devices,
        problems: Vec::new(),
    };
    let _ = pane.update(1, PreviewMessage::Looked(tools(), found));
    pane
}

fn watching(pane: &PreviewPane) -> Option<String> {
    let watch = pane.watch(1, true, Path::new("/tmp"))?;
    Some(watch.device.id)
}

#[test]
fn the_first_running_device_is_watched_and_none_is_started() {
    let off = device(Platform::Ios, "A", Power::Off);
    let on = device(Platform::Ios, "B", Power::On);
    let mut pane = pane(vec![off.clone(), on]);
    assert_eq!(watching(&pane), None, "nothing is drawn yet");
    let _ = pane.update(1, PreviewMessage::Height(610.0));
    assert_eq!(pane.tall, 1400);
    assert_eq!(watching(&pane).as_deref(), Some("B"));

    let shut = Found {
        devices: vec![off],
        problems: Vec::new(),
    };
    let _ = pane.update(
        1,
        PreviewMessage::Seen(String::from("B"), Seen::Picture(picture())),
    );
    let _ = pane.update(1, PreviewMessage::Looked(tools(), shut));
    assert_eq!(watching(&pane), None);
    assert!(pane.picture().is_none(), "its last picture is let go");
    assert!(pane.starting.is_none());
}

#[test]
fn a_started_device_is_shown_once_it_is_up() {
    let off = device(Platform::Ios, "A", Power::Off);
    let mut pane = pane(vec![off.clone(), device(Platform::Ios, "B", Power::On)]);
    let _ = pane.update(1, PreviewMessage::Start(off.clone()));
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    assert_eq!(pane.status_note(), "Starting");
    let on = Found {
        devices: vec![
            device(Platform::Ios, "B", Power::On),
            device(Platform::Ios, "A", Power::On),
        ],
        problems: Vec::new(),
    };
    let _ = pane.update(1, PreviewMessage::Looked(tools(), on));
    assert_eq!(watching(&pane).as_deref(), Some("A"));
    assert!(pane.starting.is_none());
}

#[test]
fn choosing_a_device_that_is_off_offers_to_start_it_and_the_picture_waits() {
    let mut pane = pane(vec![
        device(Platform::Ios, "A", Power::On),
        device(Platform::Ios, "B", Power::Off),
    ]);
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    let _ = pane.update(1, PreviewMessage::Watch(String::from("B")));
    assert_eq!(watching(&pane), None);
    let mut ui = iced_test::simulator(pane.view(1, &[]));
    assert!(ui.find("B name is off").is_ok());
    drop(ui);
    let _ = pane.update(1, PreviewMessage::Watch(String::from("A")));
    assert_eq!(watching(&pane).as_deref(), Some("A"));
}

#[test]
fn the_switch_lists_one_platform_and_shows_its_first_running_device() {
    let mut pane = pane(vec![
        device(Platform::Ios, "A", Power::On),
        device(Platform::Android, "emulator-1", Power::On),
        device(Platform::Android, "Off_Phone", Power::Off),
    ]);
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    assert_eq!(watching(&pane).as_deref(), Some("A"));
    let mut ui = iced_test::simulator(pane.view(1, &[]));
    assert!(ui.click("Android").is_ok());
    let sent: Vec<Message> = ui.into_messages().collect();
    assert!(sent.iter().any(|sent| matches!(
        sent,
        Message::Preview(1, PreviewMessage::Platform(Platform::Android))
    )));
    let _ = pane.update(1, PreviewMessage::Platform(Platform::Android));
    assert_eq!(watching(&pane).as_deref(), Some("emulator-1"));
    // A new look keeps to the platform chosen.
    let found = pane.found.clone();
    let _ = pane.update(1, PreviewMessage::Looked(tools(), found));
    assert_eq!(watching(&pane).as_deref(), Some("emulator-1"));
}

#[test]
fn a_platform_with_no_device_says_where_to_get_one() {
    let mut pane = pane(vec![device(Platform::Ios, "A", Power::On)]);
    let _ = pane.update(1, PreviewMessage::Platform(Platform::Android));
    assert_eq!(watching(&pane), None);
    let mut ui = iced_test::simulator(pane.view(1, &[]));
    assert!(ui.find("No Android emulator was found").is_ok());
}

#[test]
fn an_emulator_started_elsewhere_replaces_its_off_entry() {
    let mut pane = pane(vec![device(Platform::Android, "Phone", Power::Off)]);
    assert_eq!(pane.watched.as_deref(), Some("Phone"));
    let mut up = device(Platform::Android, "emulator-5", Power::On);
    up.name = String::from("Phone name");
    let found = Found {
        devices: vec![up],
        problems: Vec::new(),
    };
    let _ = pane.update(1, PreviewMessage::Looked(tools(), found));
    assert_eq!(pane.watched.as_deref(), Some("emulator-5"));
}

#[test]
fn a_late_picture_of_another_device_is_not_shown() {
    let mut pane = pane(vec![
        device(Platform::Ios, "A", Power::On),
        device(Platform::Ios, "B", Power::On),
    ]);
    let seen = |id: &str| PreviewMessage::Seen(String::from(id), Seen::Picture(picture()));
    let _ = pane.update(1, seen("A"));
    assert!(pane.picture().is_some());
    let _ = pane.update(1, PreviewMessage::Watch(String::from("B")));
    let _ = pane.update(1, seen("A"));
    assert!(pane.picture().is_none());
}

#[test]
fn a_lost_picture_stops_until_the_person_asks_again() {
    let mut pane = pane(vec![device(Platform::Ios, "A", Power::On)]);
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    let lost = Seen::Lost(String::from("no display"));
    let _ = pane.update(1, PreviewMessage::Seen(String::from("A"), lost));
    assert_eq!(watching(&pane), None);
    let mut ui = iced_test::simulator(pane.view(1, &[]));
    assert!(ui.find("no display").is_ok());
    assert!(ui.click("Try again").is_ok());
    let sent: Vec<Message> = ui.into_messages().collect();
    assert!(
        sent.iter()
            .any(|sent| matches!(sent, Message::Preview(1, PreviewMessage::Again)))
    );
    let _ = pane.update(1, PreviewMessage::Again);
    assert_eq!(watching(&pane).as_deref(), Some("A"));
}

#[test]
fn touches_go_one_at_a_time_and_the_wheel_cannot_pile_them_up() {
    let mut pane = pane(vec![device(Platform::Android, "emulator-1", Power::On)]);
    let from = String::from("emulator-1");
    let _ = pane.update(1, PreviewMessage::Seen(from, Seen::Picture(picture())));
    let tap = || PreviewMessage::Act(Act::Gesture(Gesture::Tap((0.5, 0.5))));
    for _ in 0..20 {
        let _ = pane.update(1, tap());
    }
    assert!(pane.sending);
    assert_eq!(pane.waiting.len(), WAITING);
    let _ = pane.update(
        1,
        PreviewMessage::Acted(Err(String::from("device offline"))),
    );
    assert_eq!(pane.waiting.len(), WAITING - 1);
    assert_eq!(pane.problem.as_deref(), Some("device offline"));
}

#[test]
fn a_simulator_says_it_takes_no_touches_and_an_emulator_has_keys() {
    let mut ios = pane(vec![device(Platform::Ios, "A", Power::On)]);
    let _ = ios.update(
        1,
        PreviewMessage::Seen(String::from("A"), Seen::Picture(picture())),
    );
    let mut ui = iced_test::simulator(ios.view(1, &[Agent::Local]));
    assert!(ui.find("Show its window").is_ok());
    assert!(ui.find("Back").is_err());
    assert!(ui.find("No installed agent can read a picture.").is_ok());

    let mut android = pane(vec![device(Platform::Android, "B", Power::On)]);
    let _ = android.update(
        1,
        PreviewMessage::Seen(String::from("B"), Seen::Picture(picture())),
    );
    let project = project::read(r#"{"dependencies":{"expo":"1","react-native-web":"1"}}"#);
    let project = project.unwrap_or_else(|| panic!("not read"));
    assert_eq!(project.kind, Kind::Expo);
    let read = Some((project, Metro::Ready));
    let _ = android.update(1, PreviewMessage::Project(read));
    let mut ui = iced_test::simulator(android.view(1, &[Agent::Local, Agent::Claude]));
    for name in [
        "Back",
        "Developer menu",
        "Open the web version",
        "Ask about this screen",
    ] {
        assert!(ui.click(name).is_ok(), "{name}");
    }
    let sent: Vec<Message> = ui.into_messages().collect();
    let asked = |wanted: fn(&PreviewMessage) -> bool| {
        sent.iter()
            .any(|sent| matches!(sent, Message::Preview(1, message) if wanted(message)))
    };
    assert!(asked(|sent| matches!(
        sent,
        PreviewMessage::Act(Act::Key(Key::Back))
    )));
    assert!(asked(|sent| matches!(
        sent,
        PreviewMessage::Act(Act::Key(Key::Menu))
    )));
    assert!(asked(|sent| matches!(sent, PreviewMessage::Web)));
    assert!(asked(|sent| matches!(
        sent,
        PreviewMessage::Ask(Agent::Claude)
    )));
}

#[test]
fn a_device_that_is_off_is_started_only_by_a_press() {
    let pane = pane(vec![device(Platform::Ios, "A", Power::Off)]);
    let mut ui = iced_test::simulator(pane.view(1, &[]));
    assert!(ui.find("A name is off").is_ok());
    assert!(ui.click("Start").is_ok());
    let sent: Vec<Message> = ui.into_messages().collect();
    let start = |sent: &Message| matches!(sent, Message::Preview(1, PreviewMessage::Start(_)));
    assert!(sent.iter().any(start));
}

#[test]
fn a_pane_kept_to_one_platform_shows_its_first_running_device() {
    let (mut pane, _) = PreviewPane::new(1, None);
    pane.platform = Some(Platform::Android);
    let found = Found {
        devices: vec![
            device(Platform::Ios, "A", Power::On),
            device(Platform::Android, "B", Power::On),
        ],
        problems: Vec::new(),
    };
    let _ = pane.update(1, PreviewMessage::Looked(tools(), found.clone()));
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    assert_eq!(watching(&pane).as_deref(), Some("B"));
    // Choosing the other one moves the pane to its platform, and it stays.
    let _ = pane.update(1, PreviewMessage::Watch(String::from("A")));
    assert_eq!(pane.platform, Some(Platform::Ios));
    let _ = pane.update(1, PreviewMessage::Looked(tools(), found));
    assert_eq!(watching(&pane).as_deref(), Some("A"));
}
