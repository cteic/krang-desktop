//! The projects the person works in: a folder each, kept between runs with
//! which ones are favourites and when each was last opened.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The variable that lists the folders to look for projects in, separated
/// by colons. Unset, it is `~/src`.
pub const ENV_ROOTS: &str = "KRANG_PROJECT_ROOTS";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// The project's folder, which is also how a tab names its project.
    pub path: String,
    #[serde(default)]
    pub favourite: bool,
    /// When it was last opened, in seconds since 1970. Zero is never.
    #[serde(default)]
    pub opened: u64,
}

impl Project {
    /// The folder's own name, which is what the sidebar shows.
    pub fn name(&self) -> String {
        name_of(&self.path)
    }
}

/// What a project folder is called: its own name, or for a repository kept
/// as `<project>/main` beside its worktrees, the name of `<project>`.
pub fn name_of(path: &str) -> String {
    let folder = Path::new(path);
    let outer = folder
        .file_name()
        .filter(|name| *name == "main")
        .and_then(|_| folder.parent()?.file_name());
    outer.or(folder.file_name()).map_or_else(
        || path.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projects {
    #[serde(default)]
    pub list: Vec<Project>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("projects.json")
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Projects {
    /// The saved projects. A missing or unreadable file is an empty list.
    pub fn load(dir: &Path) -> Self {
        let saved: Self = std::fs::read_to_string(file(dir))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        // A list written before two spellings of one folder were told
        // apart may hold a project twice.
        let mut projects = Self::default();
        for project in saved.list {
            match projects.place(&project.path) {
                Some(index) => {
                    let known = &mut projects.list[index];
                    known.favourite |= project.favourite;
                    known.opened = known.opened.max(project.opened);
                }
                None => projects.list.push(project),
            }
        }
        projects
    }

    /// Where a project is in the list, by its path as written or by the
    /// folder the path leads to. One folder reached through a link, such
    /// as `/tmp` and `/private/tmp`, is one project.
    fn place(&self, path: &str) -> Option<usize> {
        let written = self.list.iter().position(|project| project.path == path);
        written.or_else(|| {
            let real = std::fs::canonicalize(path).ok()?;
            self.list.iter().position(|project| {
                std::fs::canonicalize(&project.path).ok().as_ref() == Some(&real)
            })
        })
    }

    /// Writes to a temporary file and renames it, as the workspace does.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let temporary = dir.join("projects.json.tmp");
        std::fs::write(&temporary, json)?;
        std::fs::rename(temporary, file(dir))
    }

    pub fn get(&self, path: &str) -> Option<&Project> {
        self.place(path).map(|index| &self.list[index])
    }

    /// Notes that a project was opened now, adding it when it is new.
    pub fn open(&mut self, path: &str) {
        self.open_at(path, now());
    }

    fn open_at(&mut self, path: &str, at: u64) {
        match self.place(path) {
            Some(index) => self.list[index].opened = at,
            None => self.list.push(Project {
                path: path.to_string(),
                favourite: false,
                opened: at,
            }),
        }
    }

    /// Returns whether the project is a favourite afterwards.
    pub fn toggle_favourite(&mut self, path: &str) -> bool {
        match self.place(path) {
            Some(index) => {
                let project = &mut self.list[index];
                project.favourite = !project.favourite;
                project.favourite
            }
            None => false,
        }
    }

    /// Takes a project off the list. Its folder is not touched.
    pub fn forget(&mut self, path: &str) {
        if let Some(index) = self.place(path) {
            self.list.remove(index);
        }
    }

    /// The order the sidebar lists them in: favourites by name, then the
    /// rest with the most recently opened first.
    pub fn ordered(&self) -> Vec<&Project> {
        let mut projects: Vec<&Project> = self.list.iter().collect();
        projects.sort_by(|a, b| {
            b.favourite
                .cmp(&a.favourite)
                .then_with(|| match a.favourite {
                    true => a.name().to_lowercase().cmp(&b.name().to_lowercase()),
                    false => b.opened.cmp(&a.opened),
                })
                .then_with(|| a.path.cmp(&b.path))
        });
        projects
    }

    /// The project a folder belongs to: the one whose folder is the
    /// longest that holds it.
    pub fn holding(&self, directory: &Path) -> Option<&Project> {
        self.list
            .iter()
            .filter(|project| directory.starts_with(&project.path))
            .max_by_key(|project| project.path.len())
    }
}

/// The folders to look in, from the variable's value or else `~/src`.
pub fn roots(listed: Option<&str>, home: Option<&Path>) -> Vec<PathBuf> {
    let listed: Vec<PathBuf> = listed
        .unwrap_or_default()
        .split(':')
        .filter(|part| !part.trim().is_empty())
        .map(|part| super::layout::expand_home(part.trim()))
        .collect();
    if listed.is_empty() {
        home.map(|home| home.join("src")).into_iter().collect()
    } else {
        listed
    }
}

/// The git repositories directly inside each root, by name, and those kept
/// as `<project>/main`. It reads one folder listing per root and opens no
/// repository.
pub fn discover(roots: &[PathBuf]) -> Vec<String> {
    let mut found = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let repository = [path.clone(), path.join("main")]
                .into_iter()
                .find(|folder| folder.join(".git").exists());
            if let Some(repository) = repository.filter(|_| !hidden) {
                found.push(repository.to_string_lossy().into_owned());
            }
        }
    }
    found.sort_by_key(|path| name_of(path).to_lowercase());
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn favourites_come_first_by_name_then_the_most_recent() {
        let mut projects = Projects::default();
        projects.open_at("/src/tide-times", 10);
        projects.open_at("/src/shop", 30);
        projects.open_at("/src/Foundry", 20);
        projects.open_at("/src/krang", 5);
        assert!(projects.toggle_favourite("/src/tide-times"));
        assert!(projects.toggle_favourite("/src/Foundry"));
        let names: Vec<String> = projects.ordered().iter().map(|p| p.name()).collect();
        assert_eq!(names, ["Foundry", "tide-times", "shop", "krang"]);
        // Opening again moves a project up, and never adds it twice.
        projects.open_at("/src/krang", 40);
        assert_eq!(projects.list.len(), 4);
        assert_eq!(projects.ordered()[2].name(), "krang");
        assert!(!projects.toggle_favourite("/src/tide-times"));
        assert!(!projects.toggle_favourite("/src/unknown"));
        projects.forget("/src/shop");
        assert_eq!(projects.get("/src/shop"), None);
    }

    #[cfg(unix)]
    #[test]
    fn one_folder_reached_through_a_link_is_one_project() {
        let dir = scratch("link");
        let (real, link) = (dir.join("real"), dir.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let (real, link) = (real.to_string_lossy(), link.to_string_lossy());
        let mut projects = Projects::default();
        projects.open_at(&real, 1);
        projects.open_at(&link, 2);
        assert_eq!(projects.list.len(), 1);
        assert_eq!(projects.get(&link).map(|p| p.opened), Some(2));
        assert!(projects.toggle_favourite(&link));
        // A list saved with both spellings loads as one project.
        projects.list.push(Project {
            path: link.to_string(),
            favourite: false,
            opened: 9,
        });
        projects.save(&dir).unwrap();
        let loaded = Projects::load(&dir);
        assert_eq!(loaded.list.len(), 1);
        assert!(loaded.list[0].favourite);
        assert_eq!(loaded.list[0].opened, 9);
        projects.forget(&link);
        projects.forget(&link);
        assert!(projects.list.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_belongs_to_the_deepest_project_that_holds_it() {
        let mut projects = Projects::default();
        projects.open_at("/src/labs", 1);
        projects.open_at("/src/labs/apps/site", 2);
        let holding = |dir: &str| projects.holding(Path::new(dir)).map(|p| p.path.as_str());
        assert_eq!(holding("/src/labs/docs"), Some("/src/labs"));
        assert_eq!(
            holding("/src/labs/apps/site/src"),
            Some("/src/labs/apps/site")
        );
        // A folder whose name only starts the same way is another folder.
        assert_eq!(holding("/src/labs-old"), None);
    }

    #[test]
    fn projects_are_saved_and_a_broken_file_is_an_empty_list() {
        let dir = scratch("projects");
        let mut projects = Projects::default();
        projects.open_at("/src/tide-times", 10);
        projects.toggle_favourite("/src/tide-times");
        assert!(projects.save(&dir).is_ok());
        assert_eq!(Projects::load(&dir), projects);
        let _ = std::fs::write(file(&dir), "{not json");
        assert_eq!(Projects::load(&dir), Projects::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn discovery_finds_repositories_and_nothing_else() {
        let root = scratch("roots");
        for made in [
            "zeta/.git",
            "Alpha/.git",
            "plain/src",
            ".hidden/.git",
            "nested/main/.git",
            "nested/worktrees/fix/.git",
        ] {
            let _ = std::fs::create_dir_all(root.join(made));
        }
        // A worktree's `.git` is a file, and it is a project too.
        let _ = std::fs::create_dir_all(root.join("tree"));
        let _ = std::fs::write(root.join("tree/.git"), "gitdir: elsewhere");
        let found = discover(&[root.clone(), root.join("missing")]);
        let names: Vec<String> = found.iter().map(|path| name_of(path)).collect();
        assert_eq!(names, ["Alpha", "nested", "tree", "zeta"]);
        assert!(found[1].ends_with("nested/main"));
        assert_eq!(name_of("main"), "main");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_roots_are_the_listed_folders_or_src_at_home() {
        let home = Path::new("/home/me");
        assert_eq!(roots(None, Some(home)), [home.join("src")]);
        assert_eq!(roots(Some(" : "), Some(home)), [home.join("src")]);
        assert_eq!(
            roots(Some("/work:/clients/a"), Some(home)),
            [PathBuf::from("/work"), PathBuf::from("/clients/a")]
        );
        assert_eq!(roots(None, None), Vec::<PathBuf>::new());
    }
}
