//! How each calendar is drawn: its colour, and whether it is shown.
//!
//! `calendar-looks.json` in the state folder holds what was chosen in the
//! app, by the calendar's name. It never holds a link. A calendar named in
//! `settings.toml` may give a `colour` and `shown` of its own there. What
//! was chosen in the app wins over them, and `settings.toml` is never
//! written.
//!
//! A calendar with no colour gets the first of [`Hue::ALL`] that no other
//! calendar has, and keeps it: it is written to the file at once.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::feeds::{self, Calendar};
use crate::shell::{jsonl, store};

/// Why nothing is changed when the file is there and cannot be read.
const REFUSED: &str = "calendar-looks.json could not be read";

/// The colours a calendar can be drawn in. Each has a shade for dark and
/// one for light: see `style::calendar_hue`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    Blue,
    Orange,
    Violet,
    Yellow,
    Teal,
    Pink,
    Brown,
    Grey,
}

impl Hue {
    /// In the order a new calendar gets them.
    pub const ALL: [Hue; 8] = [
        Hue::Blue,
        Hue::Orange,
        Hue::Violet,
        Hue::Yellow,
        Hue::Teal,
        Hue::Pink,
        Hue::Brown,
        Hue::Grey,
    ];

    /// The name shown, and the word for it in the files, in lower case.
    pub fn name(self) -> &'static str {
        match self {
            Hue::Blue => "Blue",
            Hue::Orange => "Orange",
            Hue::Violet => "Violet",
            Hue::Yellow => "Yellow",
            Hue::Teal => "Teal",
            Hue::Pink => "Pink",
            Hue::Brown => "Brown",
            Hue::Grey => "Grey",
        }
    }

    /// A colour by its name, in any case.
    pub fn named(name: &str) -> Option<Hue> {
        let name = name.trim();
        Self::ALL
            .into_iter()
            .find(|hue| hue.name().eq_ignore_ascii_case(name))
    }

    /// The names of every colour, for a message.
    pub fn every_name() -> String {
        let names: Vec<String> = Self::ALL
            .iter()
            .map(|hue| hue.name().to_ascii_lowercase())
            .collect();
        names.join(", ")
    }
}

/// How one calendar is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub hue: Hue,
    pub shown: bool,
}

/// A change made in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Hue(Hue),
    Shown(bool),
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    calendars: Vec<Row>,
}

/// What was chosen for one calendar. A choice not made is left out, so
/// `settings.toml` still decides it.
#[derive(Clone, Serialize, Deserialize)]
struct Row {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shown: Option<bool>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("calendar-looks.json")
}

fn read(dir: &Path) -> Result<Vec<Row>, String> {
    let bytes = jsonl::bytes(&file(dir)).map_err(|_| String::from(REFUSED))?;
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let kept: Kept = serde_json::from_slice(&bytes).map_err(|_| String::from(REFUSED))?;
    Ok(kept.calendars)
}

fn write(dir: &Path, rows: Vec<Row>) -> Result<(), String> {
    let kept = Kept { calendars: rows };
    let keep = || {
        std::fs::create_dir_all(dir)?;
        feeds::write_private(&file(dir), &serde_json::to_string_pretty(&kept)?)
    };
    keep().map_err(|error: std::io::Error| {
        format!("The calendar's look could not be kept ({}).", error.kind())
    })
}

fn row_of<'a>(rows: &'a [Row], name: &str) -> Option<&'a Row> {
    let slug = store::slug(name);
    rows.iter().find(|row| store::slug(&row.name) == slug)
}

/// The first colour no calendar has, or the one fewest have.
fn unused(taken: &[Hue]) -> Hue {
    let used = |hue: &Hue| taken.iter().filter(|known| *known == hue).count();
    let fewest = Hue::ALL.iter().map(used).min().unwrap_or(0);
    let found = Hue::ALL.into_iter().find(|hue| used(hue) == fewest);
    found.unwrap_or(Hue::Blue)
}

/// How each calendar is drawn, in their order. One with no colour yet gets
/// one, and it is kept. A file that cannot be read is left as it is.
pub fn resolve(dir: &Path, calendars: &[Calendar]) -> Vec<Look> {
    let (mut rows, readable) = match read(dir) {
        Ok(rows) => (rows, true),
        Err(_) => (Vec::new(), false),
    };
    let chosen: Vec<(Option<Hue>, bool)> = calendars
        .iter()
        .map(|calendar| {
            let row = row_of(&rows, &calendar.name);
            let colour = row.and_then(|row| row.colour.as_deref().and_then(Hue::named));
            let shown = row.and_then(|row| row.shown).or(calendar.shown);
            (colour.or(calendar.colour), shown.unwrap_or(true))
        })
        .collect();
    let mut taken: Vec<Hue> = chosen.iter().filter_map(|(hue, _)| *hue).collect();
    let mut changed = false;
    let mut looks = Vec::new();
    for (calendar, (hue, shown)) in calendars.iter().zip(chosen) {
        let hue = hue.unwrap_or_else(|| {
            let hue = unused(&taken);
            taken.push(hue);
            changed = true;
            let colour = Some(hue.name().to_ascii_lowercase());
            match rows
                .iter_mut()
                .find(|row| store::slug(&row.name) == store::slug(&calendar.name))
            {
                Some(row) => row.colour = colour,
                None => rows.push(Row {
                    name: calendar.name.clone(),
                    colour,
                    shown: None,
                }),
            }
            hue
        });
        looks.push(Look { hue, shown });
    }
    if changed && readable {
        // A colour that is not kept is given again at the next reading,
        // and the same one, so a failed write changes nothing on screen.
        let _ = write(dir, rows);
    }
    looks
}

/// Keeps a change made in the app.
pub fn set(dir: &Path, name: &str, change: Change) -> Result<(), String> {
    let mut rows = read(dir).map_err(|why| format!("{why}, so nothing was changed."))?;
    let slug = store::slug(name);
    let at = match rows.iter().position(|row| store::slug(&row.name) == slug) {
        Some(at) => at,
        None => {
            rows.push(Row {
                name: name.to_string(),
                colour: None,
                shown: None,
            });
            rows.len() - 1
        }
    };
    match change {
        Change::Hue(hue) => rows[at].colour = Some(hue.name().to_ascii_lowercase()),
        Change::Shown(shown) => rows[at].shown = Some(shown),
    }
    write(dir, rows)
}

/// Forgets what was chosen for a calendar that was taken away, so one
/// added later under its name starts afresh.
pub(super) fn forget(dir: &Path, name: &str) {
    let Ok(mut rows) = read(dir) else {
        return;
    };
    let slug = store::slug(name);
    let before = rows.len();
    rows.retain(|row| store::slug(&row.name) != slug);
    if rows.len() != before {
        let _ = write(dir, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::worklog::feeds::configured;

    const LINK: &str = "https://calendar.example.com/private-abc123/basic.ics";

    fn temporary(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-looks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn calendars(names: &[&str]) -> Vec<Calendar> {
        let mut text = String::new();
        for name in names {
            text.push_str(&format!(
                "[[calendars]]\nname = \"{name}\"\nurl = \"{LINK}\"\n"
            ));
        }
        configured(&text).unwrap()
    }

    fn hues(looks: &[Look]) -> Vec<Hue> {
        looks.iter().map(|look| look.hue).collect()
    }

    #[test]
    fn each_new_calendar_gets_the_next_colour_and_keeps_it() {
        let dir = temporary("next");
        let looks = resolve(&dir, &calendars(&["Family", "Availability"]));
        assert_eq!(hues(&looks), [Hue::Blue, Hue::Orange]);
        assert!(looks.iter().all(|look| look.shown));
        // Blue is given away and the first one goes: the others keep theirs,
        // and a new one takes the colour that is free.
        set(&dir, "Family", Change::Hue(Hue::Violet)).unwrap();
        let looks = resolve(&dir, &calendars(&["Availability", "Gym", "Family"]));
        assert_eq!(hues(&looks), [Hue::Orange, Hue::Blue, Hue::Violet]);
        // Past eight, the colour fewest have, first in the list.
        let many = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
        let dir = temporary("many");
        let looks = resolve(&dir, &calendars(&many));
        let mut every = hues(&looks);
        assert_eq!(every.pop(), Some(Hue::Blue));
        assert_eq!(every, Hue::ALL);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_choice_in_the_app_wins_over_the_settings_and_the_link_is_never_kept() {
        let dir = temporary("settings");
        let text = format!(
            "[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\"\ncolour = \"Teal\"\nshown = false\n"
        );
        let named = configured(&text).unwrap();
        let looks = resolve(&dir, &named);
        assert_eq!(
            looks,
            [Look {
                hue: Hue::Teal,
                shown: false
            }]
        );
        // Nothing was free to give, so nothing was written.
        assert!(!file(&dir).exists());
        set(&dir, "work", Change::Shown(true)).unwrap();
        let looks = resolve(&dir, &named);
        assert_eq!((looks[0].hue, looks[0].shown), (Hue::Teal, true));
        let kept = std::fs::read_to_string(file(&dir)).unwrap();
        assert!(
            !kept.contains("example") && !kept.contains("abc123"),
            "{kept}"
        );
        forget(&dir, "Work");
        assert!(!resolve(&dir, &named)[0].shown);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_does_not_read_is_left_alone() {
        let dir = temporary("broken");
        std::fs::write(file(&dir), "{").unwrap();
        let looks = resolve(&dir, &calendars(&["Work"]));
        assert_eq!(hues(&looks), [Hue::Blue]);
        let refused = set(&dir, "Work", Change::Shown(false)).unwrap_err();
        assert_eq!(
            refused,
            "calendar-looks.json could not be read, so nothing was changed."
        );
        assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), "{");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_colour_is_read_in_any_case() {
        assert_eq!(Hue::named(" pink "), Some(Hue::Pink));
        assert_eq!(Hue::named("GREY"), Some(Hue::Grey));
        assert_eq!(Hue::named("green"), None);
    }
}
