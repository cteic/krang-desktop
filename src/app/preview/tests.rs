use std::path::PathBuf;

use super::*;
use crate::preview::Platform;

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
fn the_first_running_device_is_watched() {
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
    assert!(pane.picture.is_none(), "its last picture is let go");
}

#[test]
fn a_late_picture_of_another_device_is_not_shown() {
    let mut pane = pane(vec![
        device(Platform::Ios, "A", Power::On),
        device(Platform::Ios, "B", Power::On),
    ]);
    let seen = |id: &str| PreviewMessage::Seen(String::from(id), Seen::Picture(picture()));
    let _ = pane.update(1, seen("A"));
    assert!(pane.picture.is_some());
    let _ = pane.update(1, PreviewMessage::Watch(String::from("B")));
    let _ = pane.update(1, seen("A"));
    assert!(pane.picture.is_none());
}

#[test]
fn a_lost_picture_stops_until_the_person_asks_again() {
    let mut pane = pane(vec![device(Platform::Ios, "A", Power::On)]);
    let _ = pane.update(1, PreviewMessage::Height(400.0));
    let lost = Seen::Lost(String::from("no display"));
    let _ = pane.update(1, PreviewMessage::Seen(String::from("A"), lost));
    assert_eq!(watching(&pane), None);
    let mut ui = iced_test::simulator(pane.view(1));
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
