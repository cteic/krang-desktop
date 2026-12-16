use std::ffi::OsString;

use iced::{Point, Rectangle, Size};

use super::doors::stand_ins;
use super::hand::{Label, found};
use super::script::{self, Cue, Place};
use crate::chat::Agent;

fn label(words: &str, x: f32, y: f32) -> Label {
    Label {
        words: words.to_string(),
        bounds: Rectangle::new(Point::new(x, y), Size::new(80.0, 20.0)),
    }
}

#[test]
fn whole_words_come_before_words_inside_a_longer_label() {
    let labels = [
        label("Usage today", 0.0, 0.0),
        label("Usage", 0.0, 50.0),
        label("Usage", 0.0, 90.0),
    ];
    let place = |nth| Place::Words {
        words: String::from("Usage"),
        nth,
        offset: None,
    };
    assert_eq!(found(&place(1), &labels), Some(Point::new(40.0, 60.0)));
    assert_eq!(found(&place(2), &labels), Some(Point::new(40.0, 100.0)));
    let part = Place::Words {
        words: String::from("today"),
        nth: 1,
        offset: None,
    };
    assert_eq!(found(&part, &labels), Some(Point::new(40.0, 10.0)));
}

#[test]
fn a_key_is_written_as_a_mac_writes_it() {
    let name = |cue: &str| match script::parse(cue).as_deref() {
        Ok([(_, Cue::Press(key, modifiers))]) => script::written(key, *modifiers),
        other => panic!("{other:?}"),
    };
    assert_eq!(name("key cmd+k"), "⌘K");
    assert_eq!(name("key cmd+shift+o"), "⇧⌘O");
    assert_eq!(name("key ]"), "]");
    assert_eq!(name("key escape"), "Esc");
    assert!(script::parse("key cmd+nothing").is_err());
    assert!(script::parse("press the button").is_err());
}

#[test]
fn a_tour_needs_a_stand_in_for_every_program() {
    let all = |name: &str| match name {
        "KRANG_STATE_DIR" => Some(OsString::from("/tmp/demo")),
        _ => Some(OsString::from("/demo/scripts/fake-tool")),
    };
    assert_eq!(stand_ins(all), Ok(()));
    assert!(stand_ins(|_| None).is_err());
    let mut real = Agent::ALL.map(|agent| agent.override_env()).to_vec();
    real.extend([crate::work::ENV_BIN, crate::review::ENV_BIN]);
    real.extend(["KRANG_CODERABBIT_BIN", "KRANG_ADB_BIN", "KRANG_STATE_DIR"]);
    for real in real {
        let missing = |name: &str| if name == real { None } else { all(name) };
        assert!(stand_ins(missing).is_err(), "{real} is not set");
    }
    let gh = |name: &str| match name {
        "KRANG_GH_BIN" => Some(OsString::from("/opt/homebrew/bin/gh")),
        _ => all(name),
    };
    assert!(stand_ins(gh).is_err());
}
