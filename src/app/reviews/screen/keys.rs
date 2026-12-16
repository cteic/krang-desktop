//! The keys of the review screen. They are plain letters, so they work
//! only while the pane has the keyboard and no text field does.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Line(i32),
    Page(i32),
    Change(i32),
    File(i32),
    /// The next review that is not read, or the one before.
    Pull(i32),
    Viewed,
    /// Only what is new since the last look.
    Since,
    Split,
    /// Open the fold under the keys, or a folded file.
    Open,
    /// Show or hide the list of files.
    Files,
    /// What the change is about.
    About,
    /// Write a note on the line the keys are on.
    Note,
    /// Ask an agent about the part the keys are on.
    Ask,
    /// Write a review for GitHub.
    Review,
    Back,
}

/// What a key does here.
pub fn act(key: &Key, modifiers: Modifiers) -> Option<Act> {
    if modifiers.logo() || modifiers.control() || modifiers.alt() {
        return None;
    }
    Some(match key {
        Key::Named(named) => match named {
            Named::ArrowDown => Act::Line(1),
            Named::ArrowUp => Act::Line(-1),
            Named::ArrowRight => Act::File(1),
            Named::ArrowLeft => Act::File(-1),
            Named::PageDown => Act::Page(1),
            Named::PageUp => Act::Page(-1),
            Named::Space if modifiers.shift() => Act::Page(-1),
            Named::Space => Act::Page(1),
            Named::Enter => Act::Open,
            Named::Escape => Act::Back,
            _ => return None,
        },
        Key::Character(c) => match c.as_str() {
            "j" => Act::Line(1),
            "k" => Act::Line(-1),
            "n" => Act::Change(1),
            "p" => Act::Change(-1),
            "]" => Act::File(1),
            "[" => Act::File(-1),
            "N" | "}" => Act::Pull(1),
            "P" | "{" => Act::Pull(-1),
            "v" => Act::Viewed,
            "s" => Act::Since,
            "d" => Act::Split,
            "o" => Act::Open,
            "f" => Act::Files,
            "i" => Act::About,
            "c" => Act::Note,
            "a" => Act::Ask,
            "w" => Act::Review,
            _ => return None,
        },
        Key::Unidentified => return None,
    })
}

/// The keys as the screen's last line names them.
pub const NAMED: [(&str, &str); 12] = [
    ("n p", "change"),
    ("] [", "file"),
    ("v", "viewed"),
    ("N P", "review"),
    ("o", "open a fold"),
    ("c", "note"),
    ("a", "ask an agent"),
    ("w", "write a review"),
    ("s", "only what is new"),
    ("d", "side by side"),
    ("f", "files"),
    ("Esc", "queue"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_letters_act_and_shortcuts_are_left_alone() {
        let press = |c: &str, modifiers| act(&Key::Character(c.into()), modifiers);
        assert_eq!(press("v", Modifiers::empty()), Some(Act::Viewed));
        assert_eq!(press("N", Modifiers::SHIFT), Some(Act::Pull(1)));
        assert_eq!(press("n", Modifiers::LOGO), None);
        assert_eq!(press("s", Modifiers::CTRL), None);
        assert_eq!(press("x", Modifiers::empty()), None);
        let space = Key::Named(Named::Space);
        assert_eq!(act(&space, Modifiers::empty()), Some(Act::Page(1)));
        assert_eq!(act(&space, Modifiers::SHIFT), Some(Act::Page(-1)));
    }

    #[test]
    fn every_key_the_screen_names_does_something() {
        for (keys, _) in NAMED.iter().filter(|(keys, _)| *keys != "Esc") {
            for key in keys.split(' ') {
                let pressed = act(&Key::Character(key.into()), Modifiers::empty());
                assert!(pressed.is_some(), "{key}");
            }
        }
    }
}
