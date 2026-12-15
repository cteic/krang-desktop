//! A git worktree for each agent session, so two sessions never edit the
//! same files and no work is thrown away without the person knowing.
//!
//! A worktree is a second working folder of one repository, on its own
//! branch. `docs/worktree-layout.md` says why they go where they go.
//! Nothing here can force a removal, on purpose.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

/// The variable that names the folder for worktrees of a project that has
/// no `worktrees` folder of its own. It beats `settings.toml`.
pub const ENV_ROOT: &str = "KRANG_WORKTREE_ROOT";

/// The folder under the home folder used when nothing else is named.
pub const DEFAULT_ROOT: &str = ".krang-worktrees";

/// A branch name is cut to this many characters, `feat/` included.
pub const BRANCH_LIMIT: usize = 50;

const BRANCH_KIND: &str = "feat";

#[derive(Debug, Default, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    worktrees: Table,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    root: Option<String>,
}

/// Where worktrees go for a project that is not laid out as
/// `<project>/main`. `None` is `~/.krang-worktrees`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub root: Option<PathBuf>,
}

/// The `root` that `settings.toml` names under `[worktrees]`. Any other
/// key there is an error, so a typo is not silently ignored.
pub fn configured(text: &str) -> Result<Settings, String> {
    let file: SettingsFile = toml::from_str(text).map_err(|error| error.to_string())?;
    let root = file.worktrees.root.as_deref().map(str::trim);
    Ok(Settings {
        root: root
            .filter(|root| !root.is_empty())
            .map(super::layout::expand_home),
    })
}

impl Settings {
    /// The variable when it is set, or else the person's settings file.
    pub fn load() -> Self {
        let named = std::env::var(ENV_ROOT).ok();
        if let Some(root) = named
            .as_deref()
            .map(str::trim)
            .filter(|root| !root.is_empty())
        {
            return Self {
                root: Some(super::layout::expand_home(root)),
            };
        }
        let file =
            super::store::state_dir().map(|dir| dir.join(crate::chat::harness::SETTINGS_FILE));
        let Some(text) = file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
        else {
            return Self::default();
        };
        configured(&text).unwrap_or_else(|error| {
            eprintln!("krang-shell: [worktrees] was not used: {error}");
            Self::default()
        })
    }
}

/// Runs git in a folder and gives what it printed, or what it complained
/// about. The folder is passed with `-C`, so a path with spaces is safe.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|error| format!("git could not be run: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_string())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!("git {}: {}", args.join(" "), said.trim()))
    }
}

/// The repository's first checkout, the one that holds `.git`. A session
/// may start in a worktree or a subfolder, and both lead back here.
pub fn main_checkout(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let common = git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).map_err(|_| {
        format!(
            "{} is not in a git repository, so a session cannot have its own worktree there. Run `git init` in it first.",
            dir.display()
        )
    })?;
    let common = PathBuf::from(common);
    common
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("{} has no parent folder", common.display()))
}

/// The branch new work starts from and is judged against: the remote's
/// default branch when there is one, or else the branch the first
/// checkout is on. No branch name is assumed.
pub fn base(dir: &Path) -> Result<String, String> {
    let main = main_checkout(dir)?;
    if let Ok(remote) = git(
        &main,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    ) {
        return Ok(remote);
    }
    git(&main, &["symbolic-ref", "--quiet", "--short", "HEAD"]).map_err(|_| {
        format!(
            "{} has no origin/HEAD and is on no branch, so there is no branch to start from",
            main.display()
        )
    })
}

/// A short name for a task from its issue id and title, such as
/// `cte-123-short-title`. Only `a-z`, `0-9` and `-` are kept.
pub fn slug(issue: Option<&str>, title: &str) -> String {
    let joined = format!("{} {title}", issue.unwrap_or_default());
    let mut words: Vec<String> = Vec::new();
    for word in joined.split(|c: char| !c.is_ascii_alphanumeric()) {
        if !word.is_empty() {
            words.push(word.to_ascii_lowercase());
        }
    }
    // Room is left for `feat/` in front and a `-99` after.
    let room = BRANCH_LIMIT - BRANCH_KIND.len() - 1 - 3;
    let mut name = String::new();
    for word in words {
        if !name.is_empty() && name.len() + 1 + word.len() > room {
            break;
        }
        if !name.is_empty() {
            name.push('-');
        }
        name.push_str(&word);
    }
    name.truncate(room);
    if name.is_empty() {
        name.push_str("session");
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs git for a test with a made-up author and no settings of the
    /// person's own.
    fn run(dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Demo", "-c", "user.email=demo@example.com"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// An empty folder for one test, with the links in its path resolved
    /// because git prints resolved paths.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("krang-worktree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// A repository with one commit on `trunk`, in a new folder.
    fn repo(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        run(dir, &["init", "-q", "-b", "trunk"]);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        run(dir, &["add", "a.txt"]);
        run(dir, &["commit", "-q", "-m", "first"]);
    }

    #[test]
    fn settings_name_a_root_and_refuse_an_unknown_key() {
        let named = configured("[worktrees]\nroot = \"/opt/trees\"\n").unwrap();
        assert_eq!(named.root, Some(PathBuf::from("/opt/trees")));
        assert_eq!(
            configured("[agents]\ncodex = \"/x\"\n").unwrap(),
            Settings::default()
        );
        assert_eq!(
            configured("[worktrees]\nroot = \"  \"\n").unwrap(),
            Settings::default()
        );
        assert!(configured("[worktrees]\nrot = \"/x\"\n").is_err());
    }

    #[test]
    fn a_slug_is_kebab_case_and_short() {
        assert_eq!(slug(Some("CTE-123"), "Short title"), "cte-123-short-title");
        assert_eq!(
            slug(None, "  Fix: the *thing*, now!  "),
            "fix-the-thing-now"
        );
        assert_eq!(slug(None, "!!!"), "session");
        let long = slug(
            Some("CTE-9"),
            "a very long title that keeps going on and on and on for ever",
        );
        assert_eq!(long, "cte-9-a-very-long-title-that-keeps-going");
        assert!(format!("feat/{long}-99").len() <= BRANCH_LIMIT);
        assert_eq!(slug(None, &"x".repeat(80)).len(), 42);
    }

    #[test]
    fn the_base_is_the_remote_default_and_never_a_guess() {
        let dir = scratch("base");
        repo(&dir.join("upstream"));
        run(&dir, &["clone", "-q", "upstream", "clone"]);
        let clone = dir.join("clone");
        run(&clone, &["checkout", "-q", "-b", "side"]);
        assert_eq!(base(&clone).unwrap(), "origin/trunk");
        assert_eq!(base(&dir.join("upstream")).unwrap(), "trunk");
        run(&clone, &["remote", "remove", "origin"]);
        assert_eq!(base(&clone).unwrap(), "side");
    }
}
