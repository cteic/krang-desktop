//! What git on this Mac can say about joining a branch to its base: how far
//! behind it is, and which files would conflict. Nothing is fetched, and the
//! trial merge touches no file, no branch and no index.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use super::local::{git, parse_counts};

/// Both must be here already, because nothing is fetched.
fn here(folder: &Path, base: &str, head: &str) -> Result<(), String> {
    for name in [base, head] {
        let commit = format!("{name}^{{commit}}");
        if git(folder, &["rev-parse", "--verify", "--quiet", &commit]).is_err() {
            let short = match name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                true => &name[..7],
                false => name,
            };
            return Err(format!("{short} was not fetched to this Mac"));
        }
    }
    Ok(())
}

/// How many commits the base has that the branch does not. It blocks.
pub fn behind(folder: &Path, base: &str, head: &str) -> Result<u32, String> {
    here(folder, base, head)?;
    let range = format!("{base}...{head}");
    let printed = git(folder, &["rev-list", "--left-right", "--count", &range])?;
    let counts = parse_counts(&printed).ok_or("git printed no count")?;
    Ok(counts.0)
}

/// An empty folder that is removed with all that is in it when it is let go.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let number = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("krang-merge-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The files that would conflict when the two are merged. It blocks.
///
/// `git merge-tree` works the merge out in memory and writes the result as
/// objects. Those go to a folder of their own that is removed again, so the
/// repository is only read.
pub fn conflicts(folder: &Path, base: &str, head: &str) -> Result<Vec<String>, String> {
    here(folder, base, head)?;
    let asked = [
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "objects",
    ];
    let objects = git(folder, &asked)?;
    let scratch = Scratch::new()?;
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
        ])
        .args([base, head])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_OBJECT_DIRECTORY", &scratch.0)
        .env(
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            objects.trim_end_matches('\n'),
        )
        .output()
        .map_err(|error| format!("start git: {error}"))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    match output.status.code() {
        Some(0) => Ok(Vec::new()),
        // The first name is that of the tree, and the files come after it.
        // Git also ends with 1 for a commit it does not have, and then it
        // prints no tree.
        Some(1) if !printed.is_empty() => {
            let names = printed.split('\0').skip(1);
            let names = names.filter(|name| !name.is_empty());
            Ok(names.map(String::from).collect())
        }
        _ => {
            let said = String::from_utf8_lossy(&output.stderr);
            Err(said.lines().next().unwrap_or("git failed").to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::local::tests::repository;
    use super::*;

    #[test]
    fn a_conflict_is_found_without_writing_to_the_repository() {
        let root = repository("merge");
        let (main, tree) = (root.join("demo-api"), root.join("blank"));
        let run = |folder: &Path, arguments: &[&str]| {
            git(folder, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
        };
        let asked = || {
            let of = |base: &str| conflicts(&tree, base, "fix/blank-dates");
            (of("trunk"), behind(&tree, "trunk", "fix/blank-dates"))
        };
        assert_eq!(asked(), (Ok(Vec::new()), Ok(0)));
        // The same line on both sides, and a file only the base has.
        std::fs::write(main.join("rows.rs"), "fn rows() {}\nfn other() {}\n").unwrap();
        std::fs::write(main.join("more.md"), "more\n").unwrap();
        run(&main, &["add", "."]);
        run(&main, &["commit", "-q", "-m", "feat(import): more"]);
        let before = run(&main, &["count-objects", "-v"]);
        let status = run(&tree, &["status", "--porcelain"]);
        assert_eq!(asked(), (Ok(vec!["rows.rs".into()]), Ok(1)));
        assert_eq!(run(&main, &["count-objects", "-v"]), before);
        assert_eq!(run(&tree, &["status", "--porcelain"]), status);
        // What cannot be worked out is an error, and never "no conflict".
        assert!(conflicts(&tree, "gone", "fix/blank-dates").is_err());
        assert!(behind(&tree, "gone", "fix/blank-dates").is_err());
        let gone = "0".repeat(39) + "1";
        let said = behind(&tree, "trunk", &gone).unwrap_err();
        assert_eq!(said, "0000000 was not fetched to this Mac");
        assert_eq!(conflicts(&tree, "trunk", &gone).unwrap_err(), said);
        let _ = std::fs::remove_dir_all(root);
    }
}
