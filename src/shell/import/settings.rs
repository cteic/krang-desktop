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
//! ```

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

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
}
