//! The sound and the Dock: macOS's own sounds, played by name through
//! AppKit, and the Dock icon's bounce and count. A quiet run, a self-test
//! and the tests do none of it.

/// Plays a system sound by name. A quiet run plays nothing. Returns
/// whether it was asked to play.
pub fn play(name: &str) -> bool {
    if super::notify::quiet() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        mac::play(name)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        false
    }
}

/// Bounces the Dock icon once, unless the person asked macOS to reduce
/// motion. AppKit does nothing when the app is already in front.
pub fn bounce() {
    if super::notify::quiet() {
        return;
    }
    #[cfg(target_os = "macos")]
    mac::bounce();
}

/// The words on the Dock icon: how many wait, or none.
pub fn badge_words(waiting: usize) -> Option<String> {
    (waiting > 0).then(|| waiting.to_string())
}

/// Shows how many wait on the Dock icon. A quiet run leaves it alone.
pub fn badge(waiting: usize) {
    if super::notify::quiet() {
        return;
    }
    #[cfg(target_os = "macos")]
    mac::badge(badge_words(waiting).as_deref());
    #[cfg(not(target_os = "macos"))]
    let _ = waiting;
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSRequestUserAttentionType, NSSound, NSWorkspace};
    use objc2_foundation::NSString;

    pub fn play(name: &str) -> bool {
        NSSound::soundNamed(&NSString::from_str(name)).is_some_and(|sound| sound.play())
    }

    pub fn bounce() {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            return;
        }
        NSApplication::sharedApplication(main)
            .requestUserAttention(NSRequestUserAttentionType::InformationalRequest);
    }

    pub fn badge(words: Option<&str>) {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let words = words.map(NSString::from_str);
        NSApplication::sharedApplication(main)
            .dockTile()
            .setBadgeLabel(words.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::alerts::NEEDS_SOUND;

    #[test]
    fn a_quiet_run_makes_no_sound_and_leaves_the_dock() {
        assert!(!play(NEEDS_SOUND));
        bounce();
        badge(3);
        assert_eq!(badge_words(0), None);
        assert_eq!(badge_words(3).as_deref(), Some("3"));
    }
}
