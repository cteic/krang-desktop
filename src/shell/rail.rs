//! Which projects Home's rail lists, and under which headings. `[rail]` in
//! `settings.toml` names the groups. Without it there are two: Projects,
//! and Personal with a folder for each personal domain.
//!
//! ```toml
//! [rail]
//! pinned = ["~/plans/spring"]
//!
//! [[rail.groups]]
//! name = "Products"
//! projects = ["tide-times", "ledger-app"]
//!
//! [[rail.groups]]
//! name = "Personal"
//! projects = ["~/notes/garden"]
//! local_only = true
//! ```
//!
//! It also says which folders are held: every chat in one stays on models
//! that run on this Mac. The personal domain folders always are. The file
//! can add to that, and never take away.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::shell::import::{self, place::PERSONAL_DOMAINS};
use crate::shell::layout::expand_home;
use crate::shell::prefs::Side;
use crate::shell::projects::{Projects, name_of};

#[derive(Debug, Default, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    rail: Table,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[serde(default)]
    pinned: Vec<String>,
    #[serde(default)]
    groups: Vec<Wanted>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted {
    name: String,
    #[serde(default)]
    projects: Vec<String>,
    #[serde(default)]
    local_only: bool,
    side: Option<Side>,
}

/// One heading and the project folders under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub projects: Vec<String>,
    /// The side of the Chat and Code switch it is listed on.
    pub side: Side,
}

/// What the rail lists, with every name matched to a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rail {
    pub pinned: Vec<String>,
    pub groups: Vec<Group>,
    /// What the projects in no group are listed under.
    pub rest: &'static str,
    /// Names in the file that match no folder.
    pub unknown: Vec<String>,
    /// Why `[rail]` was not used, when it was not.
    pub refused: Option<String>,
    /// The folders whose chats stay on this Mac.
    held: Vec<PathBuf>,
    /// The names of the projects the file holds, for the import.
    pub held_names: Vec<String>,
    /// The chat archive `[import]` names.
    archive: Option<PathBuf>,
    /// `[import]` could not be read, so its folders are not known.
    pub import_unread: bool,
}

/// Turns the names in the file into folders.
struct Finder<'a, F: FnOnce() -> Vec<String>> {
    known: &'a Projects,
    /// Looks on disk, at most once, and only for a name not known.
    look: Option<F>,
    found: Vec<String>,
    unknown: Vec<String>,
}

impl<F: FnOnce() -> Vec<String>> Finder<'_, F> {
    /// Every folder a name stands for, the one to list first.
    fn folders(&mut self, written: &str) -> Vec<String> {
        let written = written.trim();
        if written.starts_with(['/', '~']) {
            let real = std::fs::canonicalize(expand_home(written)).ok();
            let folder = real.filter(|folder| folder.is_dir());
            return folder
                .map(|folder| folder.to_string_lossy().into_owned())
                .into_iter()
                .collect();
        }
        let wanted = written.to_lowercase();
        let named = |path: &String| name_of(path).to_lowercase() == wanted;
        let known = self.known.ordered();
        let known: Vec<String> = known
            .into_iter()
            .map(|project| project.path.clone())
            .collect();
        let known: Vec<String> = known.into_iter().filter(named).collect();
        if !known.is_empty() || wanted.is_empty() {
            return known;
        }
        if let Some(look) = self.look.take() {
            self.found = look();
        }
        self.found
            .iter()
            .filter(|path| named(path))
            .cloned()
            .collect()
    }

    fn folders_or_note(&mut self, written: &str) -> Vec<String> {
        let folders = self.folders(written);
        if folders.is_empty() {
            self.unknown.push(written.to_string());
        }
        folders
    }
}

/// The folder a project's hold covers. A repository kept as
/// `<project>/main` has its worktrees beside it, so it is `<project>`.
fn whole(folder: &Path) -> PathBuf {
    match (folder.file_name(), folder.parent()) {
        (Some(name), Some(parent)) if name == "main" && parent.parent().is_some() => {
            parent.to_path_buf()
        }
        _ => folder.to_path_buf(),
    }
}

impl Rail {
    /// Reads `[rail]`, and `[import] sources` for the personal domains.
    /// `look` lists the repositories on disk: it runs only when the file
    /// has a name that no known project has.
    pub fn read(text: &str, known: &Projects, look: impl FnOnce() -> Vec<String>) -> Self {
        let mut rail = Self::default();
        let sources = match import::settings::configured(text) {
            Ok(settings) => {
                rail.archive = settings.archive;
                settings.sources
            }
            Err(_) => {
                rail.import_unread = true;
                expand_home(import::settings::SOURCES)
            }
        };
        let table = match toml::from_str::<SettingsFile>(text) {
            Ok(file) => file.rail,
            Err(error) => {
                rail.refused = Some(crate::shell::store::settings_refusal(&error));
                Table::default()
            }
        };
        let domains = PERSONAL_DOMAINS.map(|domain| sources.join(domain));
        for folder in &domains {
            rail.hold(folder);
        }
        let mut finder = Finder {
            known,
            look: Some(look),
            found: Vec::new(),
            unknown: Vec::new(),
        };
        for written in &table.pinned {
            rail.pinned
                .extend(finder.folders_or_note(written).into_iter().next());
        }
        let default = table.groups.is_empty();
        rail.rest = if default { "Projects" } else { "Other" };
        for wanted in table.groups {
            let mut projects: Vec<String> = Vec::new();
            for written in &wanted.projects {
                let folders = finder.folders_or_note(written);
                if wanted.local_only {
                    // A folder that is not there yet is held all the same.
                    if written.trim().starts_with(['/', '~']) {
                        rail.hold(&expand_home(written.trim()));
                    }
                    rail.held_names.push(name_of(written.trim()));
                    for folder in &folders {
                        rail.hold(&whole(Path::new(folder)));
                        rail.held_names.push(name_of(folder));
                    }
                }
                projects.extend(
                    folders
                        .into_iter()
                        .next()
                        .filter(|one| !projects.contains(one)),
                );
            }
            let personal = !projects.is_empty() && projects.iter().all(|path| rail.holds(path));
            let side = match wanted.local_only || personal {
                true => Side::Chat,
                false => Side::Code,
            };
            rail.groups.push(Group {
                name: wanted.name,
                projects,
                side: wanted.side.unwrap_or(side),
            });
        }
        if default {
            let there = domains.iter().filter_map(|folder| {
                let real = std::fs::canonicalize(folder).ok()?;
                real.is_dir().then(|| real.to_string_lossy().into_owned())
            });
            rail.groups.push(Group {
                name: String::from("Personal"),
                projects: there.collect(),
                side: Side::Chat,
            });
        }
        rail.unknown = finder.unknown;
        rail
    }

    fn hold(&mut self, folder: &Path) {
        let real = std::fs::canonicalize(folder).ok();
        for folder in [Some(folder.to_path_buf()), real].into_iter().flatten() {
            // Never the whole disk, from a slip such as `"/"`.
            if folder.parent().is_some() && !self.held.contains(&folder) {
                self.held.push(folder);
            }
        }
    }

    /// Takes over what was held before, for a file that can no longer be
    /// read: a slip in it must not let a held folder go.
    pub fn keep_holds(&mut self, before: &Self) {
        for folder in &before.held {
            if !self.held.contains(folder) {
                self.held.push(folder.clone());
            }
        }
        self.held_names.extend(before.held_names.iter().cloned());
        self.archive = self.archive.take().or_else(|| before.archive.clone());
    }

    /// What an agent whose model is not on this Mac may never read: the
    /// held folders, the chat archive, and the chats and drafts the app
    /// keeps under `state`.
    pub fn private(&self, state: Option<&Path>) -> Vec<PathBuf> {
        let kept = state.map(crate::shell::store::kept_chats);
        let mut paths = self.held.clone();
        paths.extend(self.archive.iter().cloned());
        paths.extend(kept.into_iter().flatten());
        paths
    }

    /// Whether a folder is held, or is inside one that is.
    pub fn holds(&self, folder: &str) -> bool {
        let folder = expand_home(folder);
        self.held.iter().any(|held| folder.starts_with(held))
    }

    /// As [`Rail::holds`], with links followed. It asks the disk.
    pub fn holds_really(&self, folder: &str) -> bool {
        self.holds(folder)
            || std::fs::canonicalize(expand_home(folder))
                .is_ok_and(|real| self.holds(&real.to_string_lossy()))
    }

    /// The side a project is on: its group's, or Chat when it is pinned or
    /// held, or Code.
    pub fn side_of(&self, path: &str) -> Side {
        let has = |list: &[String]| list.iter().any(|known| known == path);
        if has(&self.pinned) {
            return Side::Chat;
        }
        let group = self.groups.iter().find(|group| has(&group.projects));
        match group {
            Some(group) => group.side,
            None if self.holds(path) => Side::Chat,
            None => Side::Code,
        }
    }

    /// Whether the project is pinned or in a group.
    pub fn places(&self, path: &str) -> bool {
        let mut lists = self.groups.iter().map(|group| &group.projects);
        self.pinned.iter().any(|known| known == path)
            || lists.any(|list| list.iter().any(|known| known == path))
    }

    /// What the settings say about the file, when it needs a look.
    pub fn said(&self) -> Option<String> {
        if let Some(refused) = &self.refused {
            return Some(format!("[rail] in settings.toml was not used: {refused}."));
        }
        let names = self.unknown.join(", ");
        match self.unknown.len() {
            0 => None,
            1 => Some(format!("1 name under [rail] matches no folder: {names}.")),
            count => Some(format!(
                "{count} names under [rail] match no folder: {names}."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("krang-rail-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for made in [
                "src/tide-times",
                "src/ledger-app/main",
                "sources/household",
                "plan",
            ] {
                std::fs::create_dir_all(dir.join(made)).unwrap();
            }
            Self(std::fs::canonicalize(dir).unwrap())
        }

        fn path(&self, of: &str) -> String {
            self.0.join(of).to_string_lossy().into_owned()
        }

        fn known(&self) -> Projects {
            let mut known = Projects::default();
            known.open(&self.path("src/tide-times"));
            known
        }

        fn import(&self) -> String {
            format!("[import]\nsources = {:?}\n", self.path("sources"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn never() -> Vec<String> {
        panic!("looked on disk")
    }

    #[test]
    fn with_no_groups_there_is_personal_and_the_rest_are_projects() {
        let folder = Folder::new("default");
        let rail = Rail::read(&folder.import(), &folder.known(), never);
        assert_eq!(rail.rest, "Projects");
        // Only the domain folders that are there.
        assert_eq!(
            rail.groups,
            [Group {
                name: String::from("Personal"),
                projects: vec![folder.path("sources/household")],
                side: Side::Chat,
            }]
        );
        assert!(rail.holds(&folder.path("sources/household/boiler")));
        assert!(rail.holds(&folder.path("sources/legal")), "not there yet");
        assert!(!rail.holds(&folder.path("sources/executive")));
        assert!(!rail.holds(&folder.path("src/tide-times")));
        assert_eq!(rail.said(), None);
    }

    #[test]
    fn names_match_known_projects_then_the_disk_and_the_rest_are_said() {
        let folder = Folder::new("names");
        let text = format!(
            "{}[rail]\npinned = [{:?}]\n\
             [[rail.groups]]\nname = \"Products\"\n\
             projects = [\"Tide-Times\", \"ledger-app\", \"foo\", \"/no/such\"]\n",
            folder.import(),
            folder.path("plan"),
        );
        let ledger = folder.path("src/ledger-app/main");
        let rail = Rail::read(&text, &folder.known(), || vec![ledger.clone()]);
        assert_eq!(rail.pinned, [folder.path("plan")]);
        assert_eq!(rail.rest, "Other");
        assert_eq!(rail.groups.len(), 1);
        assert_eq!(
            rail.groups[0].projects,
            [folder.path("src/tide-times"), ledger.clone()]
        );
        assert_eq!(rail.side_of(&ledger), Side::Code);
        assert_eq!(rail.side_of(&folder.path("plan")), Side::Chat);
        assert_eq!(rail.side_of(&folder.path("sources/household")), Side::Chat);
        assert_eq!(
            rail.said().unwrap(),
            "2 names under [rail] match no folder: foo, /no/such."
        );
        // The file named no personal folder, and they are held anyway.
        assert!(rail.holds(&folder.path("sources/household")));
    }

    #[test]
    fn a_local_only_group_holds_its_projects_and_their_worktrees() {
        let folder = Folder::new("held");
        let text = format!(
            "{}[[rail.groups]]\nname = \"Quiet\"\nlocal_only = true\n\
             projects = [{:?}, \"/not/there/yet\"]\n",
            folder.import(),
            folder.path("src/ledger-app/main"),
        );
        let rail = Rail::read(&text, &folder.known(), never);
        assert_eq!(rail.groups[0].side, Side::Chat);
        assert!(rail.holds(&folder.path("src/ledger-app/main/src")));
        assert!(rail.holds(&folder.path("src/ledger-app/worktrees/fix")));
        assert!(rail.holds("/not/there/yet/one"));
        assert!(!rail.holds("/not/there/yet-another"));
        assert!(!rail.holds(&folder.path("src/tide-times")));
        assert!(rail.held_names.iter().any(|name| name == "ledger-app"));
        // Held code can still be listed with the code.
        let code = text.replace("local_only = true", "local_only = true\nside = \"code\"");
        let rail = Rail::read(&code, &folder.known(), never);
        assert_eq!(rail.groups[0].side, Side::Code);
        assert!(rail.holds(&folder.path("src/ledger-app/main")));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_a_held_folder_is_held() {
        let folder = Folder::new("link");
        let link = folder.path("shortcut");
        std::os::unix::fs::symlink(folder.path("sources/household"), &link).unwrap();
        let rail = Rail::read(&folder.import(), &folder.known(), never);
        assert!(!rail.holds(&link));
        assert!(rail.holds_really(&link));
    }

    #[test]
    fn a_file_it_cannot_read_is_said_and_the_personal_folders_stay_held() {
        let folder = Folder::new("refused");
        let text = format!("{}[rail]\ngruops = []\n", folder.import());
        let rail = Rail::read(&text, &folder.known(), never);
        let said = rail.said().unwrap();
        assert!(
            said.contains("[rail] in settings.toml was not used"),
            "{said}"
        );
        assert!(said.contains("gruops"), "{said}");
        assert!(rail.holds(&folder.path("sources/household")));
        assert_eq!(rail.rest, "Projects");
    }

    #[test]
    fn the_example_file_is_read() {
        let text = include_str!("../../docs/examples/rail.toml");
        let rail = Rail::read(text, &Projects::default(), Vec::new);
        assert_eq!(rail.refused, None);
        assert!(rail.groups.len() > 1);
    }
}
