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

#[test]
fn the_first_running_device_is_watched() {
    let off = device(Platform::Ios, "A", Power::Off);
    let on = device(Platform::Ios, "B", Power::On);
    let mut pane = pane(vec![off.clone(), on]);
    assert_eq!(pane.watched.as_deref(), Some("B"));

    let shut = Found {
        devices: vec![off],
        problems: Vec::new(),
    };
    let _ = pane.update(1, PreviewMessage::Looked(tools(), shut));
    assert_eq!(pane.watched, None);
}
