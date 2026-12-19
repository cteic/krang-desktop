//! Which project an imported chat belongs to, and whether it is held to
//! models on this Mac. The first rule that fits wins:
//!
//! 1. `scope = noise`: Archive, hidden until noise is shown.
//! 2. `scope = client`: Archive. Never a cteic or personal project.
//! 3. `folder` names a project, by an alias in `[import.folders]` or by the
//!    project's folder name.
//! 4. `scope = personal` in a personal domain: that domain's folder.
//! 5. Anything else: Archive.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::ARCHIVE;
use super::archive::Row;

/// The personal domains. Each is a folder of its own under the sources
/// folder, and every chat in one is held to models on this Mac.
pub const PERSONAL_DOMAINS: [&str; 5] = ["career", "education", "household", "legal", "wellness"];

/// A `scope = personal` chat in one of these is held to this Mac wherever
/// it lands.
pub const HELD_DOMAINS: [&str; 4] = ["career", "household", "legal", "wellness"];

/// What the mapping knows about this Mac.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// Known projects, by folder name: `tide-times` to its folder.
    pub projects: BTreeMap<String, String>,
    /// `[import.folders]`: a `folder` the archive writes, to a project name.
    pub aliases: BTreeMap<String, String>,
    /// The folder that holds a folder for each personal domain.
    pub sources: PathBuf,
    /// Project names whose chats are held to this Mac, beside the personal
    /// domains: the projects of a `local_only` rail group.
    pub held: BTreeSet<String>,
}

/// Where one chat goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The project's name as the history keeps it, or [`ARCHIVE`].
    pub project: String,
    /// The project's folder. None for the Archive.
    pub directory: Option<String>,
    pub local_only: bool,
    pub noise: bool,
}

impl Rules {
    /// The folder of a personal domain.
    pub fn domain_folder(&self, domain: &str) -> PathBuf {
        self.sources.join(domain)
    }

    fn project(&self, folder: &str) -> Option<(String, String)> {
        let folder = folder.trim();
        if folder.is_empty() {
            return None;
        }
        let alias = self.aliases.get(folder).or_else(|| {
            let lower = folder.to_lowercase();
            self.aliases
                .iter()
                .find(|(written, _)| written.to_lowercase() == lower)
                .map(|(_, name)| name)
        });
        let name = alias.map_or(folder, String::as_str);
        let lower = name.to_lowercase();
        self.projects
            .get(name)
            .map(|path| (name.to_string(), path.clone()))
            .or_else(|| {
                self.projects
                    .iter()
                    .find(|(known, _)| known.to_lowercase() == lower)
                    .map(|(known, path)| (known.clone(), path.clone()))
            })
    }

    pub fn place(&self, row: &Row) -> Placement {
        let scope = row.scope.as_str();
        let domain = row.domain.as_str();
        let personal = scope == "personal";
        let noise = scope == "noise";
        let (project, directory) = if noise || scope == "client" {
            (ARCHIVE.to_string(), None)
        } else if let Some((name, path)) = self.project(&row.folder) {
            (name, Some(path))
        } else if personal && PERSONAL_DOMAINS.contains(&domain) {
            let folder = self.domain_folder(domain);
            (
                domain.to_string(),
                Some(folder.to_string_lossy().into_owned()),
            )
        } else {
            (ARCHIVE.to_string(), None)
        };
        let local_only = self.held_project(&project, directory.as_deref())
            || personal && HELD_DOMAINS.contains(&domain);
        Placement {
            project,
            directory,
            local_only,
            noise,
        }
    }

    /// A personal domain's folder, or a project the rail holds.
    fn held_project(&self, name: &str, directory: Option<&str>) -> bool {
        let in_domain = directory.is_some_and(|folder| {
            PERSONAL_DOMAINS
                .iter()
                .any(|domain| Path::new(folder) == self.domain_folder(domain))
        });
        in_domain || self.held.contains(name)
    }
}
