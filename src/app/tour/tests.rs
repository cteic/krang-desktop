use std::ffi::OsString;

use iced::Rectangle;

use super::doors::stand_ins;
use super::*;
use crate::chat::Agent;

fn far(a: Point, b: Point) -> f32 {
    (b - a).x.hypot((b - a).y)
}

fn label(words: &str, x: f32, y: f32) -> Label {
    Label {
        words: words.to_string(),
        bounds: Rectangle::new(Point::new(x, y), Size::new(80.0, 20.0)),
    }
}

/// Plays a script on labels that never change, for at most so many ticks.
fn play(script: &str, labels: &[Label], ticks: usize) -> (Director, Vec<Event>) {
    let mut director = Director::new(script::parse(script).unwrap_or_default());
    let start = Instant::now();
    let mut events = Vec::new();
    for tick in 0..ticks {
        if director.over {
            break;
        }
        let now = start + Duration::from_secs(1) * u32::try_from(tick).unwrap_or(0);
        events.extend(director.tick(labels, now));
    }
    (director, events)
}

fn presses(events: &[Event]) -> usize {
    let press = |event: &&Event| matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
    events.iter().filter(press).count()
}

#[test]
fn a_click_lands_on_the_words_it_names() {
    let labels = [label("Usage", 10.0, 100.0), label("Reviews", 10.0, 200.0)];
    let (director, events) = play("click \"Reviews\"", &labels, 200);
    assert!(director.over && director.out.is_none());
    assert_eq!(presses(&events), 1);
    assert!(far(director.pointer, Point::new(50.0, 210.0)) < 0.5);
    // An offset is from the words' own corner.
    let (director, _) = play("click \"Usage\" -6,10", &labels, 200);
    assert!(far(director.pointer, Point::new(4.0, 110.0)) < 0.5);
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
fn a_tour_never_presses_a_button_that_answers_or_posts() {
    for words in NEVER {
        let labels = [label(words, 300.0, 300.0)];
        // By name, and by a place that only happens to be on it.
        for script in [format!("click \"{words}\""), "click @310,290".to_string()] {
            let (director, events) = play(&script, &labels, 200);
            assert_eq!(presses(&events), 0, "{script}");
            assert!(director.over);
        }
        let (_, events) = play("point @310,310\ndrag 40,0", &labels, 200);
        assert_eq!(presses(&events), 0);
    }
    // The words are the ones on the real buttons.
    let posting = include_str!("../reviews/screen/posting.rs");
    for words in &NEVER[1..] {
        assert!(posting.contains(words), "{words}");
    }
    assert!(include_str!("../running.rs").contains(ALLOW));
    assert!(include_str!("../chat/asking.rs").contains(ALLOW));
}

#[test]
fn allow_does_nothing_unless_the_self_test_was_told_to() {
    // Tests run with no KRANG_SELFTEST, so there is no answer to give.
    let labels = [label(ALLOW, 300.0, 300.0)];
    let (director, events) = play("allow", &labels, 200);
    assert!(director.over && presses(&events) == 0);
    let answers = |step: &Step| matches!(step, Step::Answer);
    assert!(!director.said.iter().any(answers));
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

#[test]
fn the_recording_stops_with_cut_and_goes_on_with_roll() {
    let (director, _) = play("cut\nwait 100", &[], 1);
    assert!(!director.rolling);
    let (director, _) = play("cut\nroll\nwait 100", &[], 1);
    assert!(director.rolling);
}

#[test]
fn every_kept_script_is_made_of_cues() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/demos");
    let mut read = 0;
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if path.extension().is_some_and(|kind| kind == "tour") {
            let script = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                script::parse(&script).is_ok_and(|cues| !cues.is_empty()),
                "{path:?}"
            );
            read += 1;
        }
    }
    assert!(read > 0);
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
