//! Tells the person a chat finished, failed or needs them, when they are
//! not looking at it.
//!
//! The rules and the words are plain functions. `[notifications]` in
//! `settings.toml` turns them off or changes how long a turn must take.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::chat::Agent;
use crate::chat::failure::{self, Cause};
use crate::chat::harness::SETTINGS_FILE;

/// A turn shorter than this ends without a word, unless the settings say
/// otherwise: the person is most likely still looking.
pub const DEFAULT_AFTER_SECONDS: f32 = 10.0;

/// The title when a chat has none.
pub const APP_NAME: &str = "Krang Shell";

const TITLE_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The turn ended and the reply is ready.
    Done,
    /// The turn ended in an error.
    Failed,
    /// The agent waits on the person, such as for trust in a folder.
    NeedsYou,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
    pub kind: Kind,
}

/// The `[notifications]` table of `settings.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    /// How long a turn must take before its end is worth a notification.
    pub after_seconds: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            after_seconds: DEFAULT_AFTER_SECONDS,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    notifications: Settings,
}

/// The settings `settings.toml` gives, such as `after_seconds = 30` under
/// `[notifications]`. A key that is not known is an error, so a typo is not
/// silently ignored.
pub fn configured(text: &str) -> Result<Settings, String> {
    let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
    let seconds = file.notifications.after_seconds;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(format!(
            "[notifications] after_seconds is {seconds}, which is not zero or more"
        ));
    }
    Ok(file.notifications)
}

/// The person's own settings, read once. A file that is missing or wrong
/// leaves the defaults.
pub fn settings() -> Settings {
    static SAVED: OnceLock<Settings> = OnceLock::new();
    *SAVED.get_or_init(|| {
        let Some(file) = crate::shell::store::state_dir().map(|dir| dir.join(SETTINGS_FILE)) else {
            return Settings::default();
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            return Settings::default();
        };
        configured(&text).unwrap_or_else(|error| {
            eprintln!("krang-shell: {} was not used: {error}", file.display());
            Settings::default()
        })
    })
}

/// Whether the end of a turn is worth a notification. Never when the
/// person is looking at that chat: the window has the keyboard and the
/// pane is on show. A finished turn must also have taken long enough. A
/// failure, or an agent that waits on the person, always counts.
pub fn should_notify(
    kind: Kind,
    window_focused: bool,
    pane_visible: bool,
    turn_seconds: f32,
    settings: &Settings,
) -> bool {
    if !settings.enabled || (window_focused && pane_visible) {
        return false;
    }
    match kind {
        Kind::Done => turn_seconds >= settings.after_seconds,
        Kind::Failed | Kind::NeedsYou => true,
    }
}

/// The few words for a failure's cause. These are fixed, so nothing the
/// agent or the person wrote can reach a lock screen through them.
fn cause_words(cause: Cause) -> &'static str {
    match cause {
        Cause::Limit => "usage limit",
        Cause::SignedOut => "not signed in",
        Cause::Busy => "provider busy",
        Cause::Model => "model not found",
    }
}

/// One line, cut to a length a banner shows whole.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > TITLE_CHARS {
        let cut: String = line.chars().take(TITLE_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        line
    }
}

/// The last part of a folder's path, which names the project.
fn folder_name(folder: &str) -> Option<String> {
    let name = folder.trim_end_matches('/').rsplit('/').next()?;
    (!name.is_empty() && name != "~").then(|| short(name))
}

/// The words for a turn's end: the chat's title, then the agent and what
/// happened, such as "Codex finished in demo-api".
///
/// `failure` is the agent's own error text. Only the cause it names is
/// used, as fixed words such as "usage limit". The reply and the error
/// text themselves never go into a note.
pub fn note(
    kind: Kind,
    agent: Agent,
    chat_title: &str,
    folder: Option<&str>,
    failure: Option<&str>,
) -> Note {
    let agent = agent.label();
    let place = folder
        .and_then(folder_name)
        .map(|name| format!(" in {name}"))
        .unwrap_or_default();
    let body = match kind {
        Kind::Done => format!("{agent} finished{place}"),
        Kind::NeedsYou => format!("{agent} needs you{place}"),
        Kind::Failed => match failure.and_then(failure::cause) {
            Some(cause) => format!("{agent} failed: {}", cause_words(cause)),
            None => format!("{agent} failed{place}"),
        },
    };
    let title = short(chat_title);
    Note {
        title: if title.is_empty() {
            String::from(APP_NAME)
        } else {
            title
        },
        body,
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_and_refuse_a_typo() {
        assert_eq!(configured(""), Ok(Settings::default()));
        assert_eq!(
            configured("[agents]\ncodex = \"/opt/codex\"\n"),
            Ok(Settings::default())
        );
        assert_eq!(
            configured("[notifications]\nenabled = false\n"),
            Ok(Settings {
                enabled: false,
                after_seconds: DEFAULT_AFTER_SECONDS
            })
        );
        // A whole number and a fraction both read as seconds.
        for (text, seconds) in [("after_seconds = 30", 30.0), ("after_seconds = 2.5", 2.5)] {
            assert_eq!(
                configured(&format!("[notifications]\n{text}\n")),
                Ok(Settings {
                    enabled: true,
                    after_seconds: seconds
                })
            );
        }
        let wrong = configured("[notifications]\nafter_second = 3\n");
        assert!(wrong.is_err_and(|error| error.contains("after_second")));
        assert!(configured("[notifications]\nafter_seconds = -1\n").is_err());
        assert!(configured("[notifications").is_err());
    }

    #[test]
    fn nothing_is_said_while_the_person_looks_at_the_chat() {
        let settings = Settings::default();
        for kind in [Kind::Done, Kind::Failed, Kind::NeedsYou] {
            assert!(!should_notify(kind, true, true, 600.0, &settings));
        }
    }

    #[test]
    fn a_long_turn_a_failure_and_a_question_reach_a_person_who_looks_away() {
        let settings = Settings::default();
        // Another app has the keyboard, or the chat is in another tab.
        for (focused, visible) in [(false, true), (true, false), (false, false)] {
            assert!(should_notify(Kind::Done, focused, visible, 10.0, &settings));
            assert!(!should_notify(Kind::Done, focused, visible, 9.9, &settings));
            assert!(should_notify(
                Kind::Failed,
                focused,
                visible,
                0.1,
                &settings
            ));
            assert!(should_notify(
                Kind::NeedsYou,
                focused,
                visible,
                0.1,
                &settings
            ));
        }
        let patient = Settings {
            enabled: true,
            after_seconds: 60.0,
        };
        assert!(!should_notify(Kind::Done, false, false, 30.0, &patient));
    }

    #[test]
    fn turned_off_means_nothing_is_said() {
        let off = Settings {
            enabled: false,
            after_seconds: 0.0,
        };
        for kind in [Kind::Done, Kind::Failed, Kind::NeedsYou] {
            assert!(!should_notify(kind, false, false, 600.0, &off));
        }
    }

    #[test]
    fn a_note_names_the_chat_the_agent_and_the_outcome() {
        let done = note(
            Kind::Done,
            Agent::Codex,
            "Fix the login form",
            Some("/Users/demo/src/demo-api/"),
            None,
        );
        assert_eq!(done.title, "Fix the login form");
        assert_eq!(done.body, "Codex finished in demo-api");
        let waits = note(
            Kind::NeedsYou,
            Agent::Claude,
            "",
            Some("~/src/demo-api"),
            None,
        );
        assert_eq!(waits.title, APP_NAME);
        assert_eq!(waits.body, "Claude Code needs you in demo-api");
        let nowhere = note(Kind::Done, Agent::Local, "Notes", None, None);
        assert_eq!(nowhere.body, "Local (text only) finished");
        assert_eq!(
            note(Kind::Done, Agent::Qwen, "x", Some("~"), None).body,
            "Qwen Code (local) finished"
        );
    }

    #[test]
    fn a_failure_gives_its_cause_and_never_the_agents_own_words() {
        let text = "You've hit your usage limit. token sk-demo-123 resets at 3pm";
        let failed = note(
            Kind::Failed,
            Agent::Claude,
            "Demo",
            Some("/src/demo-api"),
            Some(text),
        );
        assert_eq!(failed.body, "Claude Code failed: usage limit");
        let unknown = note(
            Kind::Failed,
            Agent::Codex,
            "Demo",
            Some("/src/demo-api"),
            Some("panic: secret-plan.md could not be parsed"),
        );
        assert_eq!(unknown.body, "Codex failed in demo-api");
        for made in [&failed, &unknown] {
            assert!(!made.body.contains("sk-demo") && !made.body.contains("secret"));
        }
    }

    #[test]
    fn a_long_title_is_one_short_line() {
        let long = "Rewrite the\nwhole billing module ".repeat(6);
        let made = note(Kind::Done, Agent::Codex, &long, None, None);
        assert!(made.title.chars().count() <= TITLE_CHARS);
        assert!(made.title.ends_with('…') && !made.title.contains('\n'));
    }
}
