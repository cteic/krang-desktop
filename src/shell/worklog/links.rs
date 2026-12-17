//! The calendars added in the app. They are kept apart from
//! `settings.toml`, which is the person's own file and is never written.
//!
//! `calendar-links.json` in the state folder holds each one's name and its
//! private link, and only the person's own account can read it. The link
//! is a secret: see [`feeds`](super::feeds). No error here quotes the file
//! or what was typed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::feeds::{self, Calendar, Secret};
use crate::shell::{jsonl, store};

/// Why nothing is changed when the file is there and cannot be read.
const REFUSED: &str = "calendar-links.json could not be read";

/// What the file holds. It has no `Debug`, so it cannot be printed.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    calendars: Vec<Row>,
}

#[derive(Serialize, Deserialize)]
struct Row {
    name: String,
    url: String,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("calendar-links.json")
}

/// The calendars added in the app. A missing file is no calendars.
pub fn read(dir: &Path) -> Result<Vec<Calendar>, String> {
    let bytes = jsonl::bytes(&file(dir)).map_err(|_| String::from(REFUSED))?;
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    // The parser's own message can quote a link, so it is not passed on.
    let kept: Kept = serde_json::from_slice(&bytes).map_err(|_| String::from(REFUSED))?;
    let calendar = |row: Row| Calendar::added(&row.name, &Secret::new(row.url));
    kept.calendars.into_iter().map(calendar).collect()
}

fn write(dir: &Path, calendars: &[Calendar]) -> Result<(), String> {
    let row = |calendar: &Calendar| Row {
        name: calendar.name.clone(),
        url: calendar.link().to_string(),
    };
    let kept = Kept {
        calendars: calendars.iter().map(row).collect(),
    };
    let keep = || {
        std::fs::create_dir_all(dir)?;
        feeds::write_private(&file(dir), &serde_json::to_string_pretty(&kept)?)
    };
    keep().map_err(|error: std::io::Error| {
        format!("The calendar could not be kept ({}).", error.kind())
    })
}

/// Keeps a calendar's name and link. Nothing is fetched here. The name may
/// not be in use, here or in `settings.toml`.
pub fn add(dir: &Path, name: &str, link: &Secret) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(String::from("Give the calendar a name."));
    }
    let calendar = Calendar::added(name, link)?;
    let mut added = read(dir).map_err(|why| format!("{why}, so nothing was changed."))?;
    let named = feeds::named(dir).unwrap_or_default();
    let slug = store::slug(name);
    let used = |known: &Calendar| store::slug(&known.name) == slug;
    if added.iter().chain(&named).any(used) {
        return Err(format!("There is already a calendar with the name {name}."));
    }
    added.push(calendar);
    // An older calendar of this name may have left its copy behind.
    feeds::forget(dir, name);
    write(dir, &added)
}

/// Takes a calendar that was added in the app away, with its kept copy.
pub fn remove(dir: &Path, name: &str) -> Result<(), String> {
    let mut added = read(dir).map_err(|why| format!("{why}, so nothing was changed."))?;
    added.retain(|known| known.name != name);
    write(dir, &added)?;
    // The copy may be one that `settings.toml` names the same way.
    let named = feeds::named(dir).unwrap_or_default();
    let slug = store::slug(name);
    if !named.iter().any(|known| store::slug(&known.name) == slug) {
        feeds::forget(dir, name);
        super::looks::forget(dir, name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://calendar.example.com/private-abc123/basic.ics";

    fn temporary(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-links-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn secret(link: &str) -> Secret {
        Secret::new(link.to_string())
    }

    fn names(dir: &Path) -> Vec<String> {
        let (calendars, _) = feeds::load(dir);
        calendars.into_iter().map(|known| known.name).collect()
    }

    #[test]
    fn a_calendar_is_added_beside_those_of_the_settings_and_removed_again() {
        let dir = temporary("add");
        let settings = format!("[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\"\n");
        std::fs::write(dir.join("settings.toml"), &settings).unwrap();
        add(
            &dir,
            " Home ",
            &secret(" webcal://calendar.example.com/home.ics\n"),
        )
        .unwrap();
        assert_eq!(names(&dir), ["Work", "Home"]);
        let home = &read(&dir).unwrap()[0];
        assert_eq!(home.link(), "https://calendar.example.com/home.ics");
        // A name is used once, in whichever of the two files it is.
        for name in ["work", "HOME"] {
            let used = add(&dir, name, &secret(LINK)).unwrap_err();
            let words = format!("There is already a calendar with the name {name}.");
            assert_eq!(used, words);
        }
        // Its copy goes with it. The settings file was never written.
        std::fs::create_dir_all(dir.join("calendars")).unwrap();
        for copy in ["home.ics", "home.fetched", "work.ics"] {
            std::fs::write(dir.join("calendars").join(copy), "1").unwrap();
        }
        remove(&dir, "Home").unwrap();
        assert_eq!(names(&dir), ["Work"]);
        let left = std::fs::read_dir(dir.join("calendars")).unwrap();
        let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["work.ics"]);
        let kept = std::fs::read_to_string(dir.join("settings.toml")).unwrap();
        assert_eq!(kept, settings);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_person_can_read_the_file_of_links() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temporary("mode");
        // A file left half written by a crash, open to everyone.
        std::fs::write(dir.join("calendar-links.tmp"), "{").unwrap();
        for name in ["Work", "Home"] {
            add(&dir, name, &secret(LINK)).unwrap();
            let mode = std::fs::metadata(file(&dir)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_link_that_is_refused_is_never_quoted_and_nothing_is_kept() {
        let dir = temporary("bad");
        for bad in [
            "",
            "https://",
            "http://calendar.example.com/private-abc123/basic.ics",
            "https://calendar.example.com/private-abc123/basic.ics and more",
            "https://calendar.example.com/private-abc123\"\nurl = \"x",
            "calendar.example.com/private-abc123/basic.ics",
            "ftp://calendar.example.com/private-abc123/basic.ics",
        ] {
            let refused = add(&dir, "Work", &secret(bad)).unwrap_err();
            assert!(!refused.contains("example") && !refused.contains("abc123"));
        }
        assert!(add(&dir, "  ", &secret(LINK)).is_err());
        assert!(!file(&dir).exists());
        // A file that does not read is left as it is, and not quoted.
        let broken = format!("{{\"calendars\":\"{LINK}\"}}");
        std::fs::write(file(&dir), &broken).unwrap();
        for refused in [add(&dir, "Home", &secret(LINK)), remove(&dir, "Work")] {
            let words = "calendar-links.json could not be read, so nothing was changed.";
            assert_eq!(refused.unwrap_err(), words);
        }
        assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), broken);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_calendar_removed_while_it_is_fetched_leaves_no_copy() {
        let dir = temporary("late");
        let source = dir.canonicalize().unwrap().join("made-up.ics");
        std::fs::write(&source, "BEGIN:VCALENDAR\nEND:VCALENDAR\n").unwrap();
        add(&dir, "Work", &secret(&source.display().to_string())).unwrap();
        let (asked, _) = feeds::load(&dir);
        assert!(feeds::refresh(&dir, &asked, 5).is_empty());
        assert_eq!(feeds::fetched_at(&dir, &asked[0]), Some(5));
        remove(&dir, "Work").unwrap();
        assert!(feeds::refresh(&dir, &asked, 6).is_empty());
        assert_eq!(feeds::fetched_at(&dir, &asked[0]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_path_to_a_file_is_read_as_a_link_to_it() {
        let dir = temporary("path");
        add(&dir, "Local", &secret("/Users/demo/My calendar.ics")).unwrap();
        let link = read(&dir).unwrap()[0].link().to_string();
        assert_eq!(link, "file:///Users/demo/My%20calendar.ics");
        let _ = std::fs::remove_dir_all(dir);
    }
}
