//! Which project an imported chat belongs to, and whether it is held to
//! models on this Mac. The first rule that fits wins:
//!
//! 1. `scope = noise`: Archive, hidden until noise is shown.
//! 2. `scope = client`: Archive. Never a cteic or personal project.
//! 3. `folder` names a project, by an alias in `[import.folders]` or by the
//!    project's folder name.
//! 4. `scope = personal`, and a `[[subjects]]` entry has a word that is in
//!    the title or the start of the first message: that subject's folder. A
//!    subject takes chats from its own domain and from `other`.
//! 5. `scope = personal` in a personal domain: that domain's folder.
//! 6. Anything else: Archive.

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

/// The domain of a chat the archive could not put in one.
const UNSORTED: &str = "other";

/// How much of a first message is looked at for a subject's words. A long
/// paste further down says little about what the chat is about.
const OPENING: usize = 400;

/// A folder inside a personal domain's folder, and the words that say a
/// chat is about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    domain: String,
    name: String,
    /// As [`spaced`] writes them.
    words: Vec<String>,
}

impl Subject {
    pub fn new<Word: AsRef<str>>(domain: &str, name: &str, words: &[Word]) -> Self {
        let words = words.iter().map(|word| spaced(word.as_ref()));
        Self {
            domain: domain.to_string(),
            name: name.to_string(),
            words: words.filter(|word| !word.trim().is_empty()).collect(),
        }
    }

    fn fits(&self, domain: &str, text: &str) -> bool {
        (domain == self.domain || domain == UNSORTED)
            && self.words.iter().any(|word| text.contains(word.as_str()))
    }
}

/// The words of a text in lower case, with one space round each. A search
/// in it for a word kept the same way finds whole words only.
fn spaced(text: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    format!(" {} ", words.join(" "))
}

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
    /// `[[subjects]]`, the first that fits wins.
    pub subjects: Vec<Subject>,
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

    /// The subject a personal chat is about, from its title and the start
    /// of its first message.
    fn subject(&self, row: &Row, first: &str) -> Option<&Subject> {
        if self.subjects.is_empty() {
            return None;
        }
        let opening: String = first.chars().take(OPENING).collect();
        let (title, opening) = (spaced(&row.title), spaced(&opening));
        let fits = |subject: &&Subject| {
            subject.fits(&row.domain, &title) || subject.fits(&row.domain, &opening)
        };
        self.subjects.iter().find(fits)
    }

    /// Where a chat goes. `first` is its first message.
    pub fn place(&self, row: &Row, first: &str) -> Placement {
        let scope = row.scope.as_str();
        let domain = row.domain.as_str();
        let personal = scope == "personal";
        let noise = scope == "noise";
        let (project, directory) = if noise || scope == "client" {
            (ARCHIVE.to_string(), None)
        } else if let Some((name, path)) = self.project(&row.folder) {
            (name, Some(path))
        } else if let Some(subject) = self.subject(row, first).filter(|_| personal) {
            let folder = self.domain_folder(&subject.domain).join(&subject.name);
            (
                subject.name.clone(),
                Some(folder.to_string_lossy().into_owned()),
            )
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

    /// A personal domain's folder or one inside it, or a project the rail
    /// holds.
    fn held_project(&self, name: &str, directory: Option<&str>) -> bool {
        let in_domain = directory.is_some_and(|folder| {
            PERSONAL_DOMAINS
                .iter()
                .any(|domain| Path::new(folder).starts_with(self.domain_folder(domain)))
        });
        in_domain || self.held.contains(name)
    }
}
