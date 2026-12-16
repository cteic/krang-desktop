//! The script of a tour: one cue on each line, read before the window opens.
//!
//! | Cue                     | What it does                                        |
//! | ----------------------- | --------------------------------------------------- |
//! | `wait 800`              | Rests that many milliseconds of the recording       |
//! | `await "Usage"`         | Waits until the words are in the window             |
//! | `await-gone "Usage"`    | Waits until they are not                            |
//! | `cut`, `roll`           | Stops and starts the recording, not the app         |
//! | `point "Usage"`         | Moves the pointer there                             |
//! | `click "Usage"`         | Moves there and clicks, `double-click` twice        |
//! | `drag 120,0`            | Drags that far from where the pointer is            |
//! | `scroll 300`            | Turns the wheel under the pointer                   |
//! | `type some words`       | Types a letter at a time                            |
//! | `key cmd+k`             | Presses one key and shows its name                  |
//! | `break`                 | Puts the work timer on a break, 48 seconds in        |
//! | `allow`                 | Answers the request on show: see `tour::answer`     |
//!
//! A place is words that are in the window, `"Usage"`. `#2` after it takes
//! the second such words, and `-20,8` is that far from their left end and
//! top. `@640,300` is a place in the window by itself.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::{Point, Vector};

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    At(Point),
    Words {
        words: String,
        nth: usize,
        offset: Option<Vector>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cue {
    Wait(u32),
    Await { words: String, gone: bool },
    Roll(bool),
    Point(Place),
    Click { place: Place, times: u8 },
    Drag(Vector),
    Scroll(f32),
    Type(String),
    Press(Key, Modifiers),
    Break,
    Allow,
}

/// The cues of a script with the number of the line each is on.
pub fn parse(script: &str) -> Result<Vec<(usize, Cue)>, String> {
    let lines = script.lines().enumerate().map(|(at, line)| (at + 1, line));
    lines
        .map(|(number, line)| (number, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(number, line)| match cue(line) {
            Some(cue) => Ok((number, cue)),
            None => Err(format!("line {number} is no cue: {line}")),
        })
        .collect()
}

fn cue(line: &str) -> Option<Cue> {
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    Some(match verb {
        "wait" => Cue::Wait(rest.parse().ok()?),
        "await" | "await-gone" => Cue::Await {
            words: quoted(rest)?.0.to_string(),
            gone: verb == "await-gone",
        },
        "roll" | "cut" => Cue::Roll(verb == "roll"),
        "point" => Cue::Point(place(rest)?),
        "click" | "double-click" => Cue::Click {
            place: place(rest)?,
            times: if verb == "click" { 1 } else { 2 },
        },
        "drag" => Cue::Drag(pair(rest)?),
        "scroll" => Cue::Scroll(rest.parse().ok()?),
        "type" if !rest.is_empty() => Cue::Type(rest.to_string()),
        "key" => chord(rest)?,
        "break" => Cue::Break,
        "allow" => Cue::Allow,
        _ => return None,
    })
}

/// The words between the first two quotes, and what follows them.
fn quoted(rest: &str) -> Option<(&str, &str)> {
    let (words, after) = rest.strip_prefix('"')?.split_once('"')?;
    (!words.is_empty()).then_some((words, after.trim()))
}

fn pair(words: &str) -> Option<Vector> {
    let (x, y) = words.split_once(',')?;
    Some(Vector::new(x.parse().ok()?, y.parse().ok()?))
}

fn place(rest: &str) -> Option<Place> {
    if let Some(at) = rest.strip_prefix('@') {
        let at = pair(at)?;
        return Some(Place::At(Point::new(at.x, at.y)));
    }
    let (words, after) = quoted(rest)?;
    let (mut nth, mut offset) = (1, None);
    for word in after.split_whitespace() {
        match word.strip_prefix('#') {
            Some(number) => nth = number.parse().ok().filter(|nth| *nth > 0)?,
            None => offset = Some(pair(word)?),
        }
    }
    Some(Place::Words {
        words: words.to_string(),
        nth,
        offset,
    })
}

fn chord(words: &str) -> Option<Cue> {
    let mut modifiers = Modifiers::empty();
    let mut rest = words;
    while let Some((modifier, after)) = rest.split_once('+').filter(|(_, after)| !after.is_empty())
    {
        modifiers |= match modifier {
            "cmd" => Modifiers::LOGO,
            "shift" => Modifiers::SHIFT,
            "ctrl" => Modifiers::CTRL,
            "alt" => Modifiers::ALT,
            _ => return None,
        };
        rest = after;
    }
    let key = match rest {
        "enter" => Key::Named(Named::Enter),
        "escape" => Key::Named(Named::Escape),
        "up" => Key::Named(Named::ArrowUp),
        "down" => Key::Named(Named::ArrowDown),
        "left" => Key::Named(Named::ArrowLeft),
        "right" => Key::Named(Named::ArrowRight),
        "home" => Key::Named(Named::Home),
        "end" => Key::Named(Named::End),
        one if one.chars().count() == 1 => Key::Character(one.into()),
        _ => return None,
    };
    Some(Cue::Press(key, modifiers))
}

/// How a key is written on screen.
pub fn written(key: &Key, modifiers: Modifiers) -> String {
    let marks = [
        (modifiers.control(), "⌃"),
        (modifiers.alt(), "⌥"),
        (modifiers.shift(), "⇧"),
        (modifiers.logo(), "⌘"),
    ];
    let name = match key {
        Key::Character(letter) if modifiers.logo() => letter.to_uppercase(),
        Key::Character(letter) => letter.to_string(),
        Key::Named(Named::Escape) => String::from("Esc"),
        Key::Named(Named::ArrowUp) => String::from("Up"),
        Key::Named(Named::ArrowDown) => String::from("Down"),
        Key::Named(Named::ArrowLeft) => String::from("Left"),
        Key::Named(Named::ArrowRight) => String::from("Right"),
        Key::Named(named) => format!("{named:?}"),
        Key::Unidentified => String::new(),
    };
    let held = marks
        .iter()
        .filter(|(held, _)| *held)
        .map(|(_, mark)| *mark);
    held.chain([name.as_str()]).collect()
}
