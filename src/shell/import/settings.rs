//! `[import]` in `settings.toml`: where the archive is, where the personal
//! domain folders are, and what an archive `folder` means.
//!
//! ```toml
//! [import]
//! archive = "~/Documents/chat-archive"
//! sources = "~/.krang/sources"
//!
//! [import.folders]
//! "Tide Times" = "tide-times"
//!
//! [[subjects]]
//! folder = "wellness/fitness"
//! words = ["gym", "half marathon"]
//! ```
//!
//! `[[subjects]]` is a table of its own because `[import]` refuses a key it
//! does not know: an older build can still read a file that has subjects.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::place::{PERSONAL_DOMAINS, Subject};
use crate::shell::layout::expand_home;

/// Where the personal domain folders are when `sources` is not set.
#[cfg(not(test))]
pub const SOURCES: &str = "~/.krang/sources";
/// A test never looks at the real folders, not even for whether they exist.
#[cfg(test)]
pub const SOURCES: &str = "/made-up/krang-sources";

#[derive(Debug, Default, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    import: Table,
    #[serde(default)]
    subjects: Vec<Written>,
}

/// One `[[subjects]]` entry as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    folder: String,
    words: Vec<String>,
}

impl Written {
    /// The subject it names: one folder inside a personal domain's folder.
    fn subject(self) -> Result<Subject, String> {
        let parts: Vec<&str> = self.folder.trim().split('/').collect();
        match parts[..] {
            [domain, name]
                if PERSONAL_DOMAINS.contains(&domain)
                    && !matches!(name.trim(), "" | "." | "..") =>
            {
                Ok(Subject::new(domain, name.trim(), &self.words))
            }
            _ => Err(format!(
                "{:?} under [[subjects]] is not a folder in a personal domain, such as \"wellness/fitness\"",
                self.folder
            )),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    archive: Option<String>,
    sources: Option<String>,
    #[serde(default)]
    folders: BTreeMap<String, String>,
}

/// What `[import]` says, with `~` resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// None: no archive is named, so nothing can be imported.
    pub archive: Option<PathBuf>,
    pub sources: PathBuf,
    pub folders: BTreeMap<String, String>,
    pub subjects: Result<Vec<Subject>, String>,
}

/// `[import]` from the text of `settings.toml`. A key it does not know is
/// an error, so a typo is not silently ignored.
pub fn configured(text: &str) -> Result<Settings, String> {
    let file: SettingsFile =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    let table = file.import;
    let path = |text: Option<&str>| {
        text.map(str::trim)
            .filter(|text| !text.is_empty())
            .map(expand_home)
    };
    Ok(Settings {
        archive: path(table.archive.as_deref()),
        sources: path(table.sources.as_deref()).unwrap_or_else(|| expand_home(SOURCES)),
        folders: table.folders,
        // Kept apart, so a slip in a subject stops an import and not the
        // rail, which reads the same file for the folders it holds.
        subjects: file.subjects.into_iter().map(Written::subject).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_archive_is_named_and_the_rest_has_defaults() {
        let none = configured("").unwrap();
        assert_eq!(none.archive, None);
        assert_eq!(none.sources, expand_home(SOURCES));
        let set = configured(
            "[import]\narchive = \"/made-up/archive\"\nsources = \"/made-up/sources\"\n\
             [import.folders]\n\"Tide Times\" = \"tide-times\"\n",
        )
        .unwrap();
        assert_eq!(set.archive, Some(PathBuf::from("/made-up/archive")));
        assert_eq!(set.sources, PathBuf::from("/made-up/sources"));
        assert_eq!(set.folders["Tide Times"], "tide-times");
        let typo = configured("[import]\narchve = \"x\"\n").unwrap_err();
        assert!(typo.contains("archve"), "{typo}");
    }

    #[test]
    fn a_subject_is_a_folder_in_a_personal_domain() {
        let subjects = |folder: &str| {
            let text = format!("[[subjects]]\nfolder = {folder:?}\nwords = [\"Gym\"]\n");
            configured(&text).unwrap().subjects
        };
        assert_eq!(
            subjects("wellness/fitness").unwrap(),
            [Subject::new("wellness", "fitness", &["gym"])]
        );
        for wrong in [
            "fitness",
            "wellness/..",
            "wellness/",
            "executive/plan",
            "/wellness/x",
        ] {
            let refused = subjects(wrong).unwrap_err();
            assert!(refused.contains(wrong), "{refused}");
        }
        assert_eq!(configured("").unwrap().subjects, Ok(Vec::new()));
    }
}
