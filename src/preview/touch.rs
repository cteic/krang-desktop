//! Touching an emulator, through Android's own `input` command.
//!
//! There is no such command for a simulator: `simctl` and `devicectl` have
//! none that taps, scrolls or types. See `docs/preview.md`.

use std::time::Duration;

use super::tools::{self, Tools};
use super::{Device, Platform};

const WITHIN: Duration = Duration::from_secs(15);

/// What the person did on the picture. Places run from 0 to 1 across and
/// down it, so they do not depend on the size it is drawn at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    Tap((f32, f32)),
    Drag {
        from: (f32, f32),
        to: (f32, f32),
        ms: u32,
    },
}

/// The keys the pane has a button for, as Android numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Back,
    Home,
    Enter,
    Delete,
    /// Opens React Native's developer menu, as its documentation says.
    Menu,
    /// R twice, which is how React Native reloads on Android. An app with
    /// the cursor in a text box gets the letters instead.
    Reload,
}

impl Key {
    fn codes(self) -> &'static str {
        match self {
            Key::Home => "3",
            Key::Back => "4",
            Key::Enter => "66",
            Key::Delete => "67",
            Key::Menu => "82",
            Key::Reload => "46 46",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Gesture(Gesture),
    Key(Key),
    Text(String),
}

/// Whether the person can touch a device through the pane.
pub fn works_on(platform: Platform) -> bool {
    platform == Platform::Android
}

/// The line the device's shell runs. `screen` is its size in pixels.
pub fn line(act: &Act, screen: (u32, u32)) -> Result<String, String> {
    let at = |place: (f32, f32)| {
        let pixel = |part: f32, size: u32| {
            let last = size.saturating_sub(1);
            ((part.clamp(0.0, 1.0) * size as f32) as u32).min(last)
        };
        format!("{} {}", pixel(place.0, screen.0), pixel(place.1, screen.1))
    };
    Ok(match act {
        Act::Gesture(Gesture::Tap(place)) => format!("input tap {}", at(*place)),
        Act::Gesture(Gesture::Drag { from, to, ms }) => {
            let ms = (*ms).clamp(50, 2000);
            format!("input swipe {} {} {ms}", at(*from), at(*to))
        }
        Act::Key(key) => format!("input keyevent {}", key.codes()),
        Act::Text(text) => typed(text)?,
    })
}

/// `input text` takes plain ASCII with `%s` for a space. The words go to a
/// shell, so they are quoted and nothing in them can be a command.
fn typed(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err(String::from("Nothing to type"));
    }
    if !text.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return Err(String::from(
            "Android's input command types only plain letters, digits and signs, with no accents or emoji",
        ));
    }
    // A written "%s" would come out as a space, so it is cut in two.
    let parts = text.replace("%s", "%\ns");
    let parts = parts.split('\n').map(|part| {
        let words = part.replace(' ', "%s").replace('\'', r"'\''");
        format!("input text '{words}'")
    });
    Ok(parts.collect::<Vec<_>>().join(" && "))
}

/// Sends it. The person did this on the picture of this very device.
pub async fn send(
    tools: &Tools,
    device: &Device,
    act: &Act,
    screen: (u32, u32),
) -> Result<(), String> {
    if !works_on(device.platform) {
        return Err(String::from(
            "A simulator takes touches only in its own window",
        ));
    }
    let adb = tools.adb.as_ref().ok_or("adb was not found")?;
    let line = line(act, screen)?;
    tools::run(adb, &["-s", &device.id, "shell", &line], WITHIN).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (u32, u32) = (1080, 2400);

    #[test]
    fn a_place_on_the_picture_is_a_pixel_on_the_device() {
        let tap = |x, y| line(&Act::Gesture(Gesture::Tap((x, y))), SCREEN);
        assert_eq!(tap(0.5, 0.25).as_deref(), Ok("input tap 540 600"));
        assert_eq!(tap(1.0, 1.4).as_deref(), Ok("input tap 1079 2399"));
        let drag = Act::Gesture(Gesture::Drag {
            from: (0.5, 0.75),
            to: (0.5, 0.25),
            ms: 9,
        });
        assert_eq!(
            line(&drag, SCREEN).as_deref(),
            Ok("input swipe 540 1800 540 600 50")
        );
        assert_eq!(
            line(&Act::Key(Key::Menu), SCREEN).as_deref(),
            Ok("input keyevent 82")
        );
    }

    #[test]
    fn typed_words_never_become_a_command() {
        let typed = |text: &str| line(&Act::Text(String::from(text)), SCREEN);
        assert_eq!(
            typed("it's 5; reboot $(id)").as_deref(),
            Ok(r"input text 'it'\''s%s5;%sreboot%s$(id)'")
        );
        assert_eq!(
            typed("100%sure").as_deref(),
            Ok("input text '100%' && input text 'sure'")
        );
        assert!(typed("a\nreboot").is_err());
        assert!(typed("café").is_err());
        assert!(typed("").is_err());
    }

    /// Touches a real emulator, which must be one made for this: it is left
    /// on its home screen. KRANG_LIVE_EMULATOR names it, as
    /// `emulator-5580`, and it must have the Settings app in front with the
    /// cursor in its search box.
    #[tokio::test]
    #[ignore = "needs an emulator made for it, see above"]
    async fn a_real_emulator_takes_words_a_drag_and_a_key() {
        let id = std::env::var("KRANG_LIVE_EMULATOR").unwrap_or_default();
        assert!(
            id.starts_with("emulator-"),
            "KRANG_LIVE_EMULATOR is not set"
        );
        let tools = Tools::find().await;
        let device = Device {
            platform: Platform::Android,
            name: id.clone(),
            id,
            system: String::new(),
            power: crate::preview::Power::On,
        };
        let drag = Act::Gesture(Gesture::Drag {
            from: (0.5, 0.7),
            to: (0.5, 0.3),
            ms: 300,
        });
        let words = Act::Text(String::from("it's 100%sure; echo $HOME"));
        for act in [words, drag, Act::Gesture(Gesture::Tap((0.5, 0.5)))] {
            let began = std::time::Instant::now();
            assert_eq!(send(&tools, &device, &act, SCREEN).await, Ok(()));
            println!("{act:?} took {} ms", began.elapsed().as_millis());
            if matches!(act, Act::Text(_)) {
                let dump = "uiautomator dump /sdcard/seen.xml >/dev/null; cat /sdcard/seen.xml";
                let adb = tools.adb.clone().unwrap_or_default();
                let seen = tools::ask(&adb, &["-s", &device.id, "shell", dump]).await;
                let seen = seen.unwrap_or_default().replace("&apos;", "'");
                assert!(seen.contains("it's 100%sure; echo $HOME"), "{seen}");
            }
        }
        assert_eq!(
            send(&tools, &device, &Act::Key(Key::Home), SCREEN).await,
            Ok(())
        );
    }
}
