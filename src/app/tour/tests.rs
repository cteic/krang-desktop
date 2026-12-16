use iced::{Point, Rectangle, Size};

use super::hand::{Label, found};
use super::script::{self, Cue, Place};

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
