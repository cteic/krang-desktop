//! Simulators and emulators on this Mac: which there are, starting one,
//! reading its picture and, where a public tool allows it, touching it.
//!
//! Everything goes through the programs that Xcode and the Android SDK
//! put on the Mac. No private interface is used. `docs/preview.md` has the
//! list of what each one can and cannot do.

pub mod devices;
pub mod hub;
pub mod picture;
pub mod project;
pub mod tools;
pub mod touch;
pub mod watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Ios,
    Android,
}

impl Platform {
    /// How a saved layout names it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Ios, Self::Android]
            .into_iter()
            .find(|platform| platform.word() == word)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Power {
    On,
    /// It runs, and does not answer yet.
    Starting,
    Off,
}

/// One simulator or emulator. A real phone is never one of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Device {
    pub platform: Platform,
    /// What its tool calls it: a simulator's identifier, a running
    /// emulator's serial, or a virtual device's name when it is off.
    pub id: String,
    pub name: String,
    /// The system it runs, such as "iOS 26.5". Empty when not known.
    pub system: String,
    pub power: Power,
}
