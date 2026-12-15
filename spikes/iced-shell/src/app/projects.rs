//! Projects in the window: the switcher that opens one by name.

use std::path::Path;

use crate::shell::layout::expand_home;
use crate::shell::projects::{Projects, name_of};
use crate::vault::fuzzy;

#[derive(Debug, Clone)]
pub enum ProjectMessage {
    /// Go to the project's tab, opening one when it has none.
    Open(String),
    Query(String),
    /// Open the named project, or with none the one the switcher has chosen.
    Pick(Option<String>),
}

/// The list that opens a project: the known ones first, then the
/// repositories found on disk, narrowed by what is typed.
pub struct Switcher {
    pub query: String,
    candidates: Vec<String>,
    pub matches: Vec<String>,
    pub selected: usize,
}

impl Switcher {
    pub fn new(known: &Projects, found: Vec<String>) -> Self {
        let mut candidates: Vec<String> = known
            .ordered()
            .into_iter()
            .map(|project| project.path.clone())
            .collect();
        for path in found {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
        let mut switcher = Self {
            query: String::new(),
            candidates,
            matches: Vec::new(),
            selected: 0,
        };
        switcher.filter();
        switcher
    }

    /// A typed folder that exists is the one choice. Otherwise the
    /// projects whose names match, best first.
    pub fn filter(&mut self) {
        self.selected = 0;
        let query = self.query.trim();
        if query.is_empty() {
            self.matches = self.candidates.clone();
            return;
        }
        if query.starts_with(['/', '~']) {
            let folder = expand_home(query);
            self.matches = folder
                .is_dir()
                .then(|| folder.to_string_lossy().into_owned())
                .into_iter()
                .collect();
            return;
        }
        let query = query.to_lowercase();
        let mut scored: Vec<(i32, usize)> = self
            .candidates
            .iter()
            .enumerate()
            .filter_map(|(place, path)| Some((fuzzy::score(&query, &name_of(path))?, place)))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.matches = scored
            .into_iter()
            .map(|(_, place)| self.candidates[place].clone())
            .collect();
    }

    pub fn step(&mut self, by: i32) {
        if !self.matches.is_empty() {
            let count = self.matches.len() as i32;
            self.selected = (self.selected as i32 + by).rem_euclid(count) as usize;
        }
    }

    pub fn chosen(&self) -> Option<String> {
        self.matches.get(self.selected).cloned()
    }
}

/// The folder a project is opened as: an existing folder, with links and
/// `~` resolved, so one project never has two names.
pub fn resolve(path: &str) -> Option<String> {
    let folder = std::fs::canonicalize(expand_home(path)).ok()?;
    (folder.is_dir() && folder != Path::new("/")).then(|| folder.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(paths: &[&str]) -> Projects {
        let mut projects = Projects::default();
        for path in paths {
            projects.open(path);
        }
        projects
    }

    #[test]
    fn the_switcher_lists_known_projects_first_and_narrows_by_name() {
        let projects = known(&["/src/tonnta"]);
        let found = vec![String::from("/src/stackr"), String::from("/src/tonnta")];
        let mut switcher = Switcher::new(&projects, found);
        assert_eq!(switcher.matches, ["/src/tonnta", "/src/stackr"]);
        switcher.query = String::from("stk");
        switcher.filter();
        assert_eq!(switcher.chosen().as_deref(), Some("/src/stackr"));
        switcher.query = String::from("zzz");
        switcher.filter();
        assert_eq!(switcher.chosen(), None);
        switcher.step(1);
        assert_eq!(switcher.selected, 0);
    }

    #[test]
    fn a_typed_folder_is_offered_only_when_it_exists() {
        let mut switcher = Switcher::new(&Projects::default(), Vec::new());
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        switcher.query = here.clone();
        switcher.filter();
        assert_eq!(switcher.matches, [here]);
        switcher.query = String::from("/no/such/folder/here");
        switcher.filter();
        assert_eq!(switcher.chosen(), None);
        assert_eq!(resolve("/no/such/folder/here"), None);
        assert_eq!(resolve("/"), None);
    }
}
