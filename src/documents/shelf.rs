//! Finds a project's documents and lists them by group.
//!
//! In a git repository `git ls-files` names the files, so every ignore rule
//! git knows is followed. Any other folder is walked. Both block, so they
//! run off the window's thread.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::rules::{Group, Rules, is_document, is_private};

/// The most documents a list holds, the most folders deep it looks, and
/// the most folders a walk opens.
pub const LIMITS: Limits = Limits {
    documents: 2_000,
    depth: 8,
    folders: 5_000,
};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub documents: usize,
    pub depth: usize,
    pub folders: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// Relative to the project's folder, with `/` between parts.
    pub path: String,
    pub group: Group,
}

/// The documents of one project, in the order they are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shelf {
    pub documents: Vec<Document>,
    /// A limit was reached, so some documents may be missing.
    pub cut: bool,
    /// How many were left out because their names mark them as private.
    pub private: usize,
    /// Why `[documents]` in `settings.toml` was not used, when it was not.
    pub problem: Option<String>,
}

/// Why a path is not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Missing,
    /// It leads out of the project's folder, as written or through a link.
    Outside,
    Private,
}

/// The real file a path in a project names, with links followed. A path
/// that leads out of the folder, or to a private name, is refused.
pub fn resolve(root: &Path, path: &str) -> Result<PathBuf, Refusal> {
    if is_private(path) {
        return Err(Refusal::Private);
    }
    let root = std::fs::canonicalize(root).map_err(|_| Refusal::Missing)?;
    let real = std::fs::canonicalize(root.join(path)).map_err(|_| Refusal::Missing)?;
    let Some(inside) = crate::vault::index::relative(&root, &real) else {
        return Err(Refusal::Outside);
    };
    if is_private(&inside) {
        return Err(Refusal::Private);
    }
    Ok(real)
}

/// Whether a path leads out of a folder, as written or through a link. A
/// path that names nothing yet leads nowhere.
pub fn leaves(root: &Path, path: &str) -> bool {
    let inside = std::fs::canonicalize(root).and_then(|root| {
        let real = std::fs::canonicalize(root.join(path))?;
        Ok(real.starts_with(root))
    });
    matches!(inside, Ok(false))
}

/// What git tracks in a folder, and what it neither tracks nor ignores.
/// `None` when the folder is in no repository or there is no git.
fn listed_by_git(root: &Path) -> Option<Vec<String>> {
    let output = Command::new("git")
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
        .arg(root)
        .args(["ls-files", "-z", "--cached", "--others"])
        .args(["--exclude-standard", "--", "."])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let paths = output.stdout.split(|byte| *byte == 0);
    let paths: Vec<String> = paths
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect();
    // A folder inside a repository that ignores all of it, such as a home
    // folder kept in git, has no files of its own to git.
    (!paths.is_empty() || root.join(".git").exists()).then_some(paths)
}

/// The documents under a folder that is in no repository, nearest first.
/// A link to a folder is not followed. The flag says a limit was reached.
fn walked(root: &Path, rules: &Rules, limits: Limits) -> (Vec<String>, bool) {
    let mut found = Vec::new();
    let mut pending = VecDeque::from([(root.to_path_buf(), String::new(), 0)]);
    let (mut opened, mut cut) = (0, false);
    while let Some((folder, prefix, depth)) = pending.pop_front() {
        if opened == limits.folders {
            return (found, true);
        }
        opened += 1;
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{prefix}{name}");
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if is_document(&path) {
                    found.push(path);
                }
            } else if rules.skips(&name) {
                continue;
            } else if depth == limits.depth {
                cut = true;
            } else {
                pending.push_back((entry.path(), format!("{path}/"), depth + 1));
            }
        }
    }
    (found, cut)
}

/// The order within a group: what is nearest the top of the project first,
/// a README before its neighbours, then by name.
fn order(document: &Document) -> (Group, usize, bool, String) {
    let path = document.path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let readme = name.starts_with("readme.");
    (document.group, path.matches('/').count(), !readme, path)
}

impl Shelf {
    /// Reads the list for a project's folder.
    pub fn read(root: &Path, rules: &Rules, limits: Limits) -> Self {
        let (paths, mut cut) = match listed_by_git(root) {
            Some(paths) => (paths, false),
            None => walked(root, rules, limits),
        };
        let mut private = 0;
        let mut documents = Vec::new();
        for path in paths {
            if !is_document(&path) || rules.skips_path(&path) {
                continue;
            }
            if path.matches('/').count() > limits.depth {
                cut = true;
            } else if is_private(&path) {
                private += 1;
            } else {
                let group = rules.group(&path);
                documents.push(Document { path, group });
            }
        }
        // Sorted before it is cut, so plans outlast the pages of `Other`.
        documents.sort_by_cached_key(order);
        documents.dedup();
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let mut kept = Vec::new();
        let mut seen = HashSet::new();
        for document in documents {
            // A link is listed as the file it leads to, once, and only when
            // that file could be in the list itself.
            let real = match resolve(&root, &document.path) {
                Ok(real) if real.is_file() => real,
                Err(Refusal::Private) => {
                    private += 1;
                    continue;
                }
                _ => continue,
            };
            let Some(path) = crate::vault::index::relative(&root, &real)
                .filter(|path| is_document(path) && !rules.skips_path(path))
            else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            if kept.len() == limits.documents {
                cut = true;
                break;
            }
            let group = rules.group(&path);
            kept.push(Document { path, group });
        }
        kept.sort_by_cached_key(order);
        Self {
            documents: kept,
            cut,
            private,
            problem: None,
        }
    }

    /// The line above the list: how many there are, and what was left out.
    pub fn summary(&self) -> String {
        let mut line = match (self.documents.len(), self.cut) {
            (count, true) => format!("First {count} documents. There may be more."),
            (0, false) => String::from("No documents found"),
            (1, false) => String::from("1 document"),
            (count, false) => format!("{count} documents"),
        };
        if self.private > 0 {
            line.push_str(if self.cut { " " } else { ", " });
            line.push_str(&format!("{} private hidden", self.private));
        }
        line
    }
}

#[cfg(test)]
#[path = "shelf_tests.rs"]
mod tests;
