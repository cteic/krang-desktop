//! The window's keyboard shortcuts. The modifier is Cmd on macOS and Super
//! on Linux: iced reports both as the logo key, and a terminal program never
//! sees it, so no shortcut takes a key a shell needs.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NewTab,
    /// A new tab with a chat on the first installed agent.
    NewChat,
    /// Open the settings, with the key every Mac app uses.
    Settings,
    /// Open the list of projects.
    Projects,
    /// Show the sessions list, on the dashboard.
    Sessions,
    /// Go to the chat that most needs the person.
    UrgentChat,
    SplitRight,
    SplitDown,
    Magnify,
    NextPane,
    PreviousPane,
    NextTab,
    PreviousTab,
    ClosePane,
    CloseTab,
    Palette,
    QuickSwitcher,
    VaultSearch,
    /// Search every chat in the history by what was said.
    SearchChats,
    /// The rail's switch, to the side not shown: Chat or Code.
    SwitchSide,
    Find,
    Save,
    TogglePreview,
    FollowLink,
    Undo,
    Redo,
    FocusAddress,
    Reload,
    /// Files: show or hide hidden files, with the Finder's keys.
    ToggleHidden,
    GoToTab(usize),
    Escape,
}

pub fn action(key: &Key, modifiers: Modifiers) -> Option<Action> {
    if let Key::Named(Named::Escape) = key {
        return Some(Action::Escape);
    }
    if !modifiers.logo() {
        return None;
    }
    let shift = modifiers.shift();
    Some(match key {
        Key::Named(Named::Enter) if shift => Action::Magnify,
        Key::Named(Named::Enter) => Action::FollowLink,
        Key::Character(c) => match (c.to_lowercase().as_str(), shift) {
            ("t", false) => Action::NewTab,
            ("n", false) => Action::NewChat,
            (",", false) => Action::Settings,
            ("d", false) => Action::SplitRight,
            ("d", true) => Action::SplitDown,
            ("]" | "}", false) => Action::NextPane,
            ("[" | "{", false) => Action::PreviousPane,
            ("]" | "}", true) => Action::NextTab,
            ("[" | "{", true) => Action::PreviousTab,
            ("w", false) => Action::ClosePane,
            ("w", true) => Action::CloseTab,
            ("k", _) | ("p", true) => Action::Palette,
            ("o", false) => Action::QuickSwitcher,
            ("o", true) => Action::Projects,
            ("j", false) => Action::UrgentChat,
            ("j", true) => Action::Sessions,
            ("f", true) => Action::VaultSearch,
            ("y", false) => Action::SearchChats,
            ("m", true) => Action::SwitchSide,
            ("f", false) => Action::Find,
            ("s", false) => Action::Save,
            ("e", false) => Action::TogglePreview,
            ("z", false) => Action::Undo,
            ("z", true) => Action::Redo,
            ("l", false) => Action::FocusAddress,
            ("r", false) => Action::Reload,
            ("." | ">", true) => Action::ToggleHidden,
            (digit, false) if digit.len() == 1 && ("1"..="9").contains(&digit) => {
                Action::GoToTab(usize::from(digit.as_bytes()[0] - b'1'))
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// The keys that move through a list. Up and Down are not here: the
/// palette and the quick switcher take those too.
pub fn nav(key: Named) -> Option<super::files::Nav> {
    use super::files::Nav;
    Some(match key {
        Named::ArrowLeft => Nav::Left,
        Named::ArrowRight => Nav::Right,
        Named::Enter => Nav::Open,
        Named::Home => Nav::First,
        Named::End => Nav::Last,
        Named::PageUp => Nav::PageUp,
        Named::PageDown => Nav::PageDown,
        _ => return None,
    })
}

/// The same mapping for a shortcut pressed inside a web page, which reports
/// the key's name as the page saw it. A page's script can send a key that
/// nobody pressed, so a page never closes a pane or a tab and never opens
/// one.
pub fn web_action(key: &str, shift: bool) -> Option<Action> {
    let key = match key {
        "Enter" => Key::Named(Named::Enter),
        other => Key::Character(other.into()),
    };
    let modifiers = if shift {
        Modifiers::LOGO | Modifiers::SHIFT
    } else {
        Modifiers::LOGO
    };
    action(&key, modifiers).filter(|action| {
        !matches!(
            action,
            Action::ClosePane
                | Action::CloseTab
                | Action::NewTab
                | Action::NewChat
                | Action::SplitRight
                | Action::SplitDown
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(c: &str, modifiers: Modifiers) -> Option<Action> {
        action(&Key::Character(c.into()), modifiers)
    }

    #[test]
    fn the_current_apps_shortcuts() {
        let cmd = Modifiers::LOGO;
        let cmd_shift = Modifiers::LOGO | Modifiers::SHIFT;
        assert_eq!(press("t", cmd), Some(Action::NewTab));
        assert_eq!(press("d", cmd), Some(Action::SplitRight));
        assert_eq!(press("D", cmd_shift), Some(Action::SplitDown));
        assert_eq!(press("]", cmd), Some(Action::NextPane));
        assert_eq!(press("}", cmd_shift), Some(Action::NextTab));
        assert_eq!(press("w", cmd_shift), Some(Action::CloseTab));
        assert_eq!(
            action(&Key::Named(Named::Enter), cmd_shift),
            Some(Action::Magnify)
        );
        assert_eq!(press("3", cmd), Some(Action::GoToTab(2)));
        assert_eq!(press("j", cmd), Some(Action::UrgentChat));
        assert_eq!(press("J", cmd_shift), Some(Action::Sessions));
        assert_eq!(press("y", cmd), Some(Action::SearchChats));
        assert_eq!(press("M", cmd_shift), Some(Action::SwitchSide));
        assert_eq!(press("m", cmd), None);
    }

    #[test]
    fn keys_without_the_modifier_belong_to_the_pane() {
        assert_eq!(press("d", Modifiers::CTRL), None);
        assert_eq!(press("t", Modifiers::empty()), None);
    }

    #[test]
    fn a_shortcut_from_a_web_page() {
        assert_eq!(web_action("k", false), Some(Action::Palette));
        assert_eq!(web_action("]", false), Some(Action::NextPane));
        assert_eq!(web_action("Enter", true), Some(Action::Magnify));
    }

    #[test]
    fn a_web_page_never_closes_or_opens_a_pane() {
        for (key, shift) in [
            ("w", false),
            ("W", true),
            ("t", false),
            ("n", false),
            ("d", false),
            ("D", true),
        ] {
            assert_eq!(web_action(key, shift), None, "{key}");
            // The same key from the keyboard still acts.
            let modifiers = if shift {
                Modifiers::LOGO | Modifiers::SHIFT
            } else {
                Modifiers::LOGO
            };
            assert!(press(key, modifiers).is_some(), "{key}");
        }
    }
}
