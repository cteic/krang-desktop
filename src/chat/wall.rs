//! Keeps an agent that can edit out of the private folders: the chat
//! archive, the app's own kept chats, and every folder held to this Mac.
//!
//! An agent in edit mode may read the whole disk, and what a hosted one
//! reads goes to its provider. So macOS itself refuses these paths to the
//! agent and to everything it starts. Codex is the exception: its shell has
//! a macOS sandbox of its own, one cannot start inside another, and so it
//! is given the same paths as a rule of its own, see
//! [`super::guard::wall_codex`]. See `docs/read-guard.md`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The program that starts another one behind a profile.
pub const SANDBOX: &str = "/usr/bin/sandbox-exec";

/// The paths an agent is kept out of, as written and with links followed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wall(Vec<PathBuf>);

impl Wall {
    pub fn around(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut kept: Vec<PathBuf> = Vec::new();
        for path in paths {
            for path in [real(&path), path] {
                // Never the whole disk: no agent would start.
                if path.is_absolute() && path.parent().is_some() && !kept.contains(&path) {
                    kept.push(path);
                }
            }
        }
        Self(kept)
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.0
    }

    /// Whether a folder is behind the wall, so no agent could work in it.
    pub fn covers(&self, folder: &Path) -> bool {
        let real = real(folder);
        self.0
            .iter()
            .any(|kept| folder.starts_with(kept) || real.starts_with(kept))
    }

    /// The macOS sandbox profile: all is allowed but these paths. Writing
    /// is refused with reading, and so is moving a folder that holds one,
    /// or a private folder could be moved out and then read.
    pub fn profile(&self) -> String {
        let mut profile = String::from("(version 1)(allow default)");
        let mut above: Vec<&Path> = Vec::new();
        for path in &self.0 {
            let path_text = quoted(path);
            profile.push_str(&format!(
                "(deny file-read* file-write* (subpath {path_text}))"
            ));
            for folder in path.ancestors().skip(1) {
                if folder.parent().is_some() && !above.contains(&folder) {
                    above.push(folder);
                }
            }
        }
        for folder in above {
            profile.push_str(&format!(
                "(deny file-write-unlink (literal {}))",
                quoted(folder)
            ));
        }
        profile
    }
}

/// A path as a string in a profile.
fn quoted(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A path with links followed as far as it exists, so a folder that is not
/// there yet is kept too.
fn real(path: &Path) -> PathBuf {
    let mut rest: Vec<OsString> = Vec::new();
    for at in path.ancestors() {
        if let Ok(found) = std::fs::canonicalize(at) {
            return rest.iter().rev().fold(found, |path, name| path.join(name));
        }
        rest.extend(at.file_name().map(OsString::from));
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("krang-wall-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("notes/held \"one\"")).unwrap();
            std::fs::create_dir_all(dir.join("project")).unwrap();
            let dir = std::fs::canonicalize(dir).unwrap();
            std::fs::write(dir.join("notes/held \"one\"/a.txt"), "MARIGOLD").unwrap();
            std::fs::write(dir.join("project/b.txt"), "TEAPOT").unwrap();
            Self(dir)
        }

        fn held(&self) -> PathBuf {
            self.0.join("notes/held \"one\"")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_wall_covers_what_is_in_it_and_a_folder_not_there_yet() {
        let folder = Folder::new("covers");
        let later = folder.0.join("later/on");
        let wall = Wall::around([folder.held(), later.clone(), PathBuf::from("/")]);
        assert_eq!(wall.paths(), [folder.held(), later.clone()]);
        assert!(wall.covers(&folder.held().join("deeper")));
        assert!(wall.covers(&later));
        assert!(!wall.covers(&folder.0.join("notes")));
        assert!(!wall.covers(&folder.0.join("project")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_refuses_a_private_folder_however_it_is_reached() {
        let folder = Folder::new("macos");
        std::os::unix::fs::symlink(folder.held(), folder.0.join("project/link")).unwrap();
        let profile = Wall::around([folder.held()]).profile();
        // One shell that starts others, as an agent does.
        let script = "/bin/cat '../notes/held \"one\"/a.txt'; /bin/cat link/a.txt; \
             /bin/mv '../notes/held \"one\"' moved && /bin/cat moved/a.txt; \
             /bin/mv ../notes away && /bin/cat away/*/a.txt; \
             /bin/ln '../notes/held \"one\"/a.txt' hard && /bin/cat hard; \
             /bin/cat b.txt; echo changed > b.txt; /bin/cat b.txt";
        let output = std::process::Command::new(SANDBOX)
            .args(["-p", &profile, "/bin/sh", "-c", script])
            .current_dir(folder.0.join("project"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(said, "TEAPOTchanged\n", "{output:?}");
        assert!(folder.held().join("a.txt").is_file());
    }
}
