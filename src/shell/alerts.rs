//! How the app calls the person: a banner, a sound, the Dock. The choices
//! are kept in `preferences.json` and set in Settings, under Alerts.
//!
//! `[notifications] enabled = false` in `settings.toml` still turns every
//! banner off, whatever is chosen here, and its `after_seconds` still
//! decides how long a turn must take before its end is worth a banner. The
//! file is the person's own switch, so it wins. It has no say over sounds
//! or the Dock.
//!
//! The rules are plain functions. The sounds are macOS's own, so the app
//! ships no sound files: `chime.rs` plays them and works the Dock.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The system sound for "needs you": a clear, short chime.
pub const NEEDS_SOUND: &str = "Glass";
/// The system sound for "finished": softer than the one for "needs you".
pub const FINISHED_SOUND: &str = "Tink";
/// The least time between two sounds, from any pane.
pub const SOUND_GAP: Duration = Duration::from_secs(5);

/// What the person chose under Alerts in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// A banner when an agent or a terminal needs the person.
    pub needs_banner: bool,
    pub needs_sound: bool,
    /// The Dock icon bounces once, and shows how many wait.
    pub needs_dock: bool,
    /// A banner when a chat's turn ends.
    pub finished_banner: bool,
    pub finished_sound: bool,
    /// A plain bell from a terminal raises a banner too. Off, because
    /// shells ring it for tab completion.
    pub bell_banner: bool,
    /// No sound, banner or bounce while a break is on.
    pub quiet_on_break: bool,
    /// No sound, banner or bounce during a Pomodoro or deep work block.
    pub quiet_in_focus: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            needs_banner: true,
            needs_sound: true,
            needs_dock: true,
            finished_banner: true,
            finished_sound: false,
            bell_banner: false,
            quiet_on_break: true,
            quiet_in_focus: false,
        }
    }
}

/// One of the [`Choices`], for the switch that sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    NeedsBanner,
    NeedsSound,
    NeedsDock,
    FinishedBanner,
    FinishedSound,
    BellBanner,
    QuietOnBreak,
    QuietInFocus,
}

impl Choices {
    pub fn get(&self, choice: Choice) -> bool {
        match choice {
            Choice::NeedsBanner => self.needs_banner,
            Choice::NeedsSound => self.needs_sound,
            Choice::NeedsDock => self.needs_dock,
            Choice::FinishedBanner => self.finished_banner,
            Choice::FinishedSound => self.finished_sound,
            Choice::BellBanner => self.bell_banner,
            Choice::QuietOnBreak => self.quiet_on_break,
            Choice::QuietInFocus => self.quiet_in_focus,
        }
    }

    pub fn set(&mut self, choice: Choice, on: bool) {
        let kept = match choice {
            Choice::NeedsBanner => &mut self.needs_banner,
            Choice::NeedsSound => &mut self.needs_sound,
            Choice::NeedsDock => &mut self.needs_dock,
            Choice::FinishedBanner => &mut self.finished_banner,
            Choice::FinishedSound => &mut self.finished_sound,
            Choice::BellBanner => &mut self.bell_banner,
            Choice::QuietOnBreak => &mut self.quiet_on_break,
            Choice::QuietInFocus => &mut self.quiet_in_focus,
        };
        *kept = on;
    }
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// An agent or a terminal waits on the person, or a turn failed.
    NeedsYou,
    /// A chat's turn ended.
    Finished,
}

/// Where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Chat,
    /// A notification sequence from a terminal.
    TerminalMessage,
    /// A plain bell from a terminal.
    TerminalBell,
}

/// The moment it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Moment {
    /// The window is in front and the pane has the keyboard.
    pub looking: bool,
    /// The window is in front.
    pub window_focused: bool,
    /// A break is on.
    pub on_break: bool,
    /// A Pomodoro or deep work block runs.
    pub in_focus: bool,
}

/// What to do about it. A banner still passes the `[notifications]` rules
/// in `notify::should_notify` after this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plan {
    pub banner: bool,
    pub sound: Option<&'static str>,
    pub bounce: bool,
}

/// The one rule for every alert. Nothing for the pane the person is
/// looking at, nothing but the marks during a quiet time, and each part
/// only when chosen.
pub fn plan(what: What, from: Source, choices: &Choices, moment: Moment) -> Plan {
    let quiet =
        (moment.on_break && choices.quiet_on_break) || (moment.in_focus && choices.quiet_in_focus);
    if moment.looking || quiet {
        return Plan::default();
    }
    match what {
        What::NeedsYou => Plan {
            banner: choices.needs_banner && (from != Source::TerminalBell || choices.bell_banner),
            sound: choices.needs_sound.then_some(NEEDS_SOUND),
            bounce: choices.needs_dock && !moment.window_focused,
        },
        What::Finished => Plan {
            banner: choices.finished_banner,
            sound: choices.finished_sound.then_some(FINISHED_SOUND),
            bounce: false,
        },
    }
}

/// Keeps sounds apart: never more than one in [`SOUND_GAP`].
#[derive(Debug, Clone, Default)]
pub struct Spacing {
    last: Option<Instant>,
}

impl Spacing {
    pub fn allow(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < SOUND_GAP)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn away() -> Moment {
        Moment::default()
    }

    #[test]
    fn needs_you_chimes_bounces_and_posts_for_a_person_who_looks_away() {
        let made = plan(What::NeedsYou, Source::Chat, &Choices::default(), away());
        assert_eq!(
            made,
            Plan {
                banner: true,
                sound: Some(NEEDS_SOUND),
                bounce: true
            }
        );
        // The window in front but another pane: a chime, no bounce.
        let near = Moment {
            window_focused: true,
            ..away()
        };
        let made = plan(
            What::NeedsYou,
            Source::TerminalMessage,
            &Choices::default(),
            near,
        );
        assert_eq!((made.sound, made.bounce), (Some(NEEDS_SOUND), false));
    }

    #[test]
    fn nothing_for_the_pane_the_person_is_looking_at() {
        let looking = Moment {
            looking: true,
            window_focused: true,
            ..away()
        };
        for what in [What::NeedsYou, What::Finished] {
            assert_eq!(
                plan(what, Source::Chat, &Choices::default(), looking),
                Plan::default()
            );
        }
    }

    #[test]
    fn a_plain_bell_marks_and_chimes_but_posts_no_banner_by_default() {
        let made = plan(
            What::NeedsYou,
            Source::TerminalBell,
            &Choices::default(),
            away(),
        );
        assert!(!made.banner && made.sound.is_some());
        let choices = Choices {
            bell_banner: true,
            ..Choices::default()
        };
        assert!(plan(What::NeedsYou, Source::TerminalBell, &choices, away()).banner);
    }

    #[test]
    fn finished_has_its_own_choices_and_never_bounces() {
        let made = plan(What::Finished, Source::Chat, &Choices::default(), away());
        assert_eq!(
            made,
            Plan {
                banner: true,
                sound: None,
                bounce: false
            }
        );
        let choices = Choices {
            finished_sound: true,
            ..Choices::default()
        };
        let made = plan(What::Finished, Source::Chat, &choices, away());
        assert_eq!(made.sound, Some(FINISHED_SOUND));
        assert_ne!(FINISHED_SOUND, NEEDS_SOUND);
    }

    #[test]
    fn a_break_is_quiet_and_a_focus_block_only_when_chosen() {
        let on_break = Moment {
            on_break: true,
            ..away()
        };
        let focus = Moment {
            in_focus: true,
            ..away()
        };
        let choices = Choices::default();
        assert_eq!(
            plan(What::NeedsYou, Source::Chat, &choices, on_break),
            Plan::default()
        );
        assert_ne!(
            plan(What::NeedsYou, Source::Chat, &choices, focus),
            Plan::default()
        );
        let choices = Choices {
            quiet_in_focus: true,
            quiet_on_break: false,
            ..choices
        };
        assert_eq!(
            plan(What::NeedsYou, Source::Chat, &choices, focus),
            Plan::default()
        );
        assert_ne!(
            plan(What::NeedsYou, Source::Chat, &choices, on_break),
            Plan::default()
        );
    }

    #[test]
    fn each_switch_sets_its_own_choice() {
        let all = [
            Choice::NeedsBanner,
            Choice::NeedsSound,
            Choice::NeedsDock,
            Choice::FinishedBanner,
            Choice::FinishedSound,
            Choice::BellBanner,
            Choice::QuietOnBreak,
            Choice::QuietInFocus,
        ];
        for choice in all {
            let mut choices = Choices::default();
            let was = choices.get(choice);
            choices.set(choice, !was);
            let changed = all
                .iter()
                .filter(|other| choices.get(**other) != Choices::default().get(**other));
            assert_eq!(changed.copied().collect::<Vec<_>>(), [choice]);
        }
    }

    #[test]
    fn sounds_are_kept_apart() {
        let mut spacing = Spacing::default();
        let start = Instant::now();
        assert!(spacing.allow(start));
        assert!(!spacing.allow(start + Duration::from_secs(1)));
        assert!(!spacing.allow(start + Duration::from_millis(4_999)));
        assert!(spacing.allow(start + SOUND_GAP));
    }

    #[test]
    fn an_older_preferences_file_gets_the_defaults() {
        let kept: Choices = serde_json::from_str(r#"{"needs_sound":false}"#).unwrap();
        assert!(!kept.needs_sound && kept.needs_banner && !kept.bell_banner);
    }
}
