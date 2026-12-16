//! Touch on a simulator: what the pane does with a hub, with a sleeping
//! process standing in for the hub's group.

use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

use super::*;
use crate::preview::Platform;
use crate::preview::hub::Setup;
use crate::preview::hub::run::Hub;

const TOKEN: &str = "made-up-token-0123456789abcdef";

fn simulator(id: &str, power: Power) -> Device {
    Device {
        platform: Platform::Ios,
        id: String::from(id),
        name: format!("{id} name"),
        system: String::from("iOS 27.0"),
        power,
    }
}

fn tools() -> Tools {
    Tools {
        xcrun: Some(PathBuf::from("/fake/xcrun")),
        developer: None,
        adb: None,
        emulator: None,
    }
}

fn found(devices: Vec<Device>) -> PreviewMessage {
    PreviewMessage::Looked(
        tools(),
        Found {
            devices,
            problems: Vec::new(),
        },
    )
}

fn setup() -> Setup {
    Setup {
        node: Some(PathBuf::from("/fake/node")),
        npm: Some(PathBuf::from("/fake/npm")),
        folder: std::env::temp_dir().join(format!("krang-control-{}", std::process::id())),
        path: String::from("/usr/bin"),
        home: None,
    }
}

/// A group that stands in for a hub's.
fn sleeper() -> (std::process::Child, i32) {
    let child = Command::new("/bin/sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .unwrap();
    let group = i32::try_from(child.id()).unwrap();
    (child, group)
}

fn ended(child: &mut std::process::Child) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if child.try_wait().ok().flatten().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// A pane on simulator A, with a hub standing in on `group`.
fn controlling(group: i32) -> PreviewPane {
    let (mut pane, _) = PreviewPane::new(1, None);
    let _ = pane.update(1, found(vec![simulator("A", Power::On)]));
    let _ = pane.update(1, PreviewMessage::Height(600.0));
    let control = |message| PreviewMessage::Control(message);
    let _ = pane.update(1, control(ControlMessage::Checked(setup(), Ok(true))));
    assert_eq!(pane.control, Control::Starting);
    let start = pane.start;
    let _ = pane.update(1, control(ControlMessage::Spawned(start, group)));
    let hub = Hub::made_up(group, 3611, TOKEN);
    let _ = pane.update(1, control(ControlMessage::Started(start, Ok(hub))));
    assert!(pane.hub().is_some());
    pane
}

#[test]
fn nothing_installs_or_starts_without_a_press() {
    let (mut pane, _) = PreviewPane::new(1, None);
    pane.state_dir = Some(std::env::temp_dir());
    let _ = pane.update(1, found(vec![simulator("A", Power::On)]));
    let _ = pane.update(1, PreviewMessage::Height(600.0));
    let _ = pane.update(1, PreviewMessage::Look);
    let _ = pane.update(1, found(vec![simulator("A", Power::On)]));
    assert_eq!(pane.control, Control::Off);
    assert_eq!(pane.hub_group(), None);
    // Not installed: the question waits for Install.
    let asked = setup();
    let control = |message| PreviewMessage::Control(message);
    let _ = pane.update(
        1,
        control(ControlMessage::Checked(asked.clone(), Ok(false))),
    );
    assert_eq!(pane.control, Control::Asking(asked.clone()));
    assert!(!asked.folder.exists(), "nothing was written");
    let _ = pane.update(1, control(ControlMessage::Plain));
    assert_eq!(pane.control, Control::Off);
    // Install does nothing unless the question is on show.
    let _ = pane.update(1, control(ControlMessage::Install));
    assert_eq!(pane.control, Control::Off);
}

#[test]
fn what_is_missing_leaves_the_picture_and_says_why() {
    let (mut pane, _) = PreviewPane::new(1, None);
    let _ = pane.update(1, found(vec![simulator("A", Power::On)]));
    let _ = pane.update(1, PreviewMessage::Height(600.0));
    let why = String::from("Touch needs Node.js 20 or newer, and none was found.");
    let control = |message| PreviewMessage::Control(message);
    let _ = pane.update(
        1,
        control(ControlMessage::Checked(setup(), Err(why.clone()))),
    );
    assert_eq!(pane.control, Control::Failed(why));
    assert!(
        pane.watch(1, true, Path::new("/tmp")).is_some(),
        "the picture runs"
    );
}

#[test]
fn the_picture_stops_while_the_page_shows_and_comes_back_when_the_hub_dies() {
    let (mut child, group) = sleeper();
    let mut pane = controlling(group);
    assert!(pane.watch(1, true, Path::new("/tmp")).is_none());
    assert_eq!(pane.status_note(), "Touch");
    // An end from a start given up is not news.
    let _ = pane.update(1, PreviewMessage::Control(ControlMessage::Ended(0)));
    assert!(pane.hub().is_some());
    let start = pane.start;
    let _ = pane.update(1, PreviewMessage::Control(ControlMessage::Ended(start)));
    assert!(matches!(&pane.control, Control::Failed(why) if !why.contains('\n')));
    assert!(pane.watch(1, true, Path::new("/tmp")).is_some());
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn back_to_the_picture_stops_the_hub_in_one_press() {
    let (mut child, group) = sleeper();
    let mut pane = controlling(group);
    let _ = pane.update(1, PreviewMessage::Control(ControlMessage::Plain));
    assert_eq!(pane.control, Control::Off);
    assert_eq!(pane.hub_group(), None);
    assert!(ended(&mut child), "SIGTERM reached the group");
    assert!(pane.watch(1, true, Path::new("/tmp")).is_some());
}

#[test]
fn another_device_stops_the_hub() {
    let (mut child, group) = sleeper();
    let mut pane = controlling(group);
    let _ = pane.update(
        1,
        found(vec![simulator("A", Power::On), simulator("B", Power::On)]),
    );
    assert!(pane.hub().is_some(), "a new list alone changes nothing");
    let _ = pane.update(1, PreviewMessage::Watch(String::from("B")));
    assert_eq!(pane.control, Control::Off);
    assert!(ended(&mut child));
}

#[test]
fn a_simulator_that_restarts_gets_its_hub_back_with_no_press() {
    let (mut child, group) = sleeper();
    let mut pane = controlling(group);
    let first = pane.start;
    // Shut down: the hub stops, and the pane keeps to this simulator even
    // though another runs.
    let _ = pane.update(
        1,
        found(vec![simulator("A", Power::Off), simulator("B", Power::On)]),
    );
    assert_eq!(pane.control, Control::Waiting);
    assert!(ended(&mut child));
    assert_eq!(pane.watched.as_deref(), Some("A"));
    let _ = pane.update(1, found(vec![simulator("A", Power::Starting)]));
    assert_eq!(pane.control, Control::Waiting);
    // Booted again: a new start, with no press.
    let _ = pane.update(1, found(vec![simulator("A", Power::On)]));
    assert_eq!(pane.control, Control::Starting);
    assert!(pane.start > first);
    // A hub from the old start that turns up late is stopped.
    let (mut late, late_group) = sleeper();
    let _ = pane.update(
        1,
        PreviewMessage::Control(ControlMessage::Spawned(first, late_group)),
    );
    assert!(ended(&mut late));
    assert_eq!(pane.hub_group(), None);
}

#[test]
fn the_token_is_in_no_text_the_pane_gives_out() {
    let (mut child, group) = sleeper();
    let pane = controlling(group);
    let said = [
        pane.context(),
        pane.status_note(),
        format!("{:?}", pane.control),
        format!(
            "{:?}",
            PreviewMessage::Control(ControlMessage::Started(1, Ok(Hub::made_up(9, 1, TOKEN))))
        ),
    ];
    for text in said {
        assert!(!text.contains(TOKEN), "{text}");
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The real window state with a preview pane, in a state folder of its own.
#[test]
fn the_window_keeps_no_token_and_closing_the_pane_stops_the_hub() {
    use crate::app::{App, Body, Options};
    let state = std::env::temp_dir().join(format!("krang-control-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(&state).unwrap();
    let layout = state.join("preview.toml");
    let source = "title = \"demo-app\"\n[[panes]]\nid = \"phone\"\ntype = \"preview\"\n";
    std::fs::write(&layout, source).unwrap();
    let (mut app, _unrun) = App::boot(Options {
        layouts: vec![layout],
        fresh: true,
        state_dir: Some(state.clone()),
        ..Options::default()
    });
    app.persist = false;
    let preview = |pane: &crate::app::Pane| matches!(pane.body, Body::Preview(_));
    let id = app
        .panes
        .iter()
        .find_map(|(id, pane)| preview(pane).then_some(*id))
        .unwrap();
    let (mut child, group) = sleeper();
    let send = |app: &mut App, message| {
        let _ = app.preview(id, message);
    };
    send(&mut app, found(vec![simulator("A", Power::On)]));
    let control = |message| PreviewMessage::Control(message);
    send(
        &mut app,
        control(ControlMessage::Checked(setup(), Ok(true))),
    );
    let start = match &app.panes[&id].body {
        Body::Preview(preview) => preview.start,
        _ => 0,
    };
    send(&mut app, control(ControlMessage::Spawned(start, group)));
    let hubs = std::fs::read_to_string(state.join("running-hubs.json")).unwrap_or_default();
    assert!(
        hubs.contains(&group.to_string()),
        "noted for the next start"
    );
    let hub = Hub::made_up(group, 3611, TOKEN);
    send(&mut app, control(ControlMessage::Started(start, Ok(hub))));
    let shown = |app: &App| match &app.panes[&id].body {
        Body::Preview(preview) => preview.hub().is_some(),
        _ => false,
    };
    assert!(shown(&app));

    let saved = serde_json::to_string(&app.workspace()).unwrap();
    let listed = serde_json::to_string(&app.panes_info()).unwrap();
    for text in [saved, listed, app.pane_title(id).unwrap_or_default()] {
        assert!(!text.contains(TOKEN) && !text.contains(":3611"), "{text}");
    }

    app.drop_pane(id);
    assert!(ended(&mut child), "closing the pane stopped the hub");
    assert!(!state.join("running-hubs.json").exists());
    if let Some(tool) = &app.tool {
        tool.close();
    }
    let _ = std::fs::remove_dir_all(state);
}
