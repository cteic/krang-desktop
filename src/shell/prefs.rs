//! What the person chose in the app itself: the theme, the width of the
//! rail, which side of the rail is shown. Kept as `preferences.json` in the
//! state folder. `settings.toml` is the person's own file, so the app never
//! writes to it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "preferences.json";

/// Light or dark, or whatever macOS is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    #[default]
    System,
    Dark,
    Light,
}

/// The family of colours. Each has a dark and a light set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    #[default]
    Krang,
    Midnight,
    Graphite,
    Clay,
}

/// Which half of the work the rail lists at Home: chats with no folder, or
/// chats and terminals tied to a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Chat,
    Code,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub look: Look,
    pub paint: Paint,
    /// The rail's width in pixels.
    pub rail: f32,
    /// How large everything is drawn, 1.0 as designed.
    pub scale: f32,
    /// Show the titles of sensitive issues on the dashboard.
    pub show_sensitive: bool,
    /// Show the titles of chats held to this Mac in the rail, the sessions
    /// list and search. An agent that asks `kd` is never given them.
    pub show_held: bool,
    /// Count what the other apps' own records say, on the usage page.
    pub outside_usage: bool,
    /// Keep an icon in the menu bar.
    pub menu_bar: bool,
    /// Who pays for each agent's turns, by the agent's name. An agent not
    /// named here uses the person's own login. No key is ever kept here.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub billing: BTreeMap<String, crate::chat::billing::Choice>,
    /// How the app calls the person: banners, sounds, the Dock.
    pub alerts: super::alerts::Choices,
    /// The switch at the top of the rail.
    pub side: Side,
    /// The rail's headings the person opened or closed, true for open. One
    /// not named here is as it came.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub headings: BTreeMap<String, bool>,
}

pub const RAIL: f32 = 248.0;
pub const RAIL_LEAST: f32 = 184.0;
pub const RAIL_MOST: f32 = 440.0;
pub const SCALES: [f32; 5] = [0.9, 1.0, 1.1, 1.25, 1.5];

impl Default for Prefs {
    fn default() -> Self {
        Self {
            look: Look::default(),
            paint: Paint::default(),
            rail: RAIL,
            scale: 1.0,
            show_sensitive: false,
            show_held: false,
            outside_usage: true,
            menu_bar: true,
            billing: BTreeMap::new(),
            alerts: super::alerts::Choices::default(),
            side: Side::default(),
            headings: BTreeMap::new(),
        }
    }
}

impl Prefs {
    /// What was kept, with any figure outside its range brought back in. A
    /// missing or damaged file gives the defaults.
    pub fn load(dir: &Path) -> Self {
        let kept: Self = std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            rail: kept.rail.clamp(RAIL_LEAST, RAIL_MOST),
            scale: kept.scale.clamp(SCALES[0], SCALES[SCALES.len() - 1]),
            ..kept
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let next = dir.join("preferences.json.next");
        std::fs::write(&next, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(next, dir.join(FILE))
    }
}

/// Reads what is kept, makes one change and keeps it, so two parts of the
/// app never undo each other's choice.
pub fn change(dir: &Path, edit: impl FnOnce(&mut Prefs)) -> std::io::Result<Prefs> {
    let mut prefs = Prefs::load(dir);
    edit(&mut prefs);
    prefs.save(dir)?;
    Ok(prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_and_a_bad_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("krang-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Prefs::load(&dir), Prefs::default());
        change(&dir, |prefs| prefs.look = Look::Light).unwrap();
        change(&dir, |prefs| prefs.rail = 9000.0).unwrap();
        let kept = Prefs::load(&dir);
        assert_eq!((kept.look, kept.rail), (Look::Light, RAIL_MOST));
        // An older file names fewer choices. The rest are the defaults.
        std::fs::write(dir.join(FILE), r#"{"show_sensitive":true}"#).unwrap();
        let kept = Prefs::load(&dir);
        assert!(kept.show_sensitive && kept.look == Look::System);
        std::fs::write(dir.join(FILE), "{").unwrap();
        assert_eq!(Prefs::load(&dir), Prefs::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
