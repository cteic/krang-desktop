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

/// Where a session's worktree will go and what branch it gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The repository's first checkout, where git is run from.
    pub repo: PathBuf,
    pub path: PathBuf,
    pub branch: String,
    pub base: String,
}

/// The folder that holds a project's worktrees, and whether it is the
/// project's own. `<project>/main` uses `<project>/worktrees` when that
/// folder is there, or when `<project>` holds nothing else to see.
fn worktrees_folder(
    main: &Path,
    settings: &Settings,
    home: Option<&Path>,
) -> Result<PathBuf, String> {
    let name = main
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    if let (Some("main"), Some(parent)) = (name.as_deref(), main.parent()) {
        let own = parent.join("worktrees");
        if own.is_dir() || (!own.exists() && holds_only_main(parent)) {
            return Ok(own);
        }
    }
    let name = name.ok_or_else(|| format!("{} has no folder name", main.display()))?;
    let root = match (&settings.root, home) {
        (Some(root), _) => root.clone(),
        (None, Some(home)) => home.join(DEFAULT_ROOT),
        (None, None) => return Err(format!("no home folder was found. Set {ENV_ROOT}.")),
    };
    Ok(root.join(name))
}

/// True when a folder shows nothing but `main`, so it is a project folder
/// and not a folder of many projects. Hidden files do not count.
fn holds_only_main(parent: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return false;
    };
    entries.flatten().all(|entry| {
        let name = entry.file_name();
        name == "main" || name.to_string_lossy().starts_with('.')
    })
}

/// Plans a worktree for a task. The branch is `feat/<task>` and the folder
/// is `<task>`. When either is taken, both get `-2`, then `-3`, and so on.
pub fn plan(project_dir: &Path, task_slug: &str, settings: &Settings) -> Result<Plan, String> {
    plan_from(
        project_dir,
        task_slug,
        settings,
        dirs::home_dir().as_deref(),
    )
}

fn plan_from(
    project_dir: &Path,
    task_slug: &str,
    settings: &Settings,
    home: Option<&Path>,
) -> Result<Plan, String> {
    let repo = main_checkout(project_dir)?;
    let base = base(&repo)?;
    let folder = worktrees_folder(&repo, settings, home)?;
    let task = slug(None, task_slug);
    let refs = git(
        &repo,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let taken = |branch: &str| {
        refs.lines().any(|name| {
            name.strip_prefix("refs/heads/") == Some(branch)
                || name
                    .strip_prefix("refs/remotes/")
                    .and_then(|name| name.split_once('/'))
                    .is_some_and(|(_, name)| name == branch)
        })
    };
    for count in 1..100 {
        let name = if count == 1 {
            task.clone()
        } else {
            format!("{task}-{count}")
        };
        let branch = format!("{BRANCH_KIND}/{name}");
        let path = folder.join(&name);
        if !taken(&branch) && !path.exists() {
            return Ok(Plan {
                repo,
                path,
                branch,
                base,
            });
        }
    }
    Err(format!(
        "{task} already has 99 worktrees or branches. Remove some first."
    ))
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
    fn a_main_folder_gets_sibling_worktrees() {
        let dir = scratch("nested");
        let main = dir.join("demo/main");
        repo(&main);
        let plan = plan_from(&main, "cte-1-add-thing", &Settings::default(), None).unwrap();
        assert_eq!(plan.path, dir.join("demo/worktrees/cte-1-add-thing"));
        assert_eq!(plan.branch, "feat/cte-1-add-thing");
        assert_eq!(plan.base, "trunk");
        assert_eq!(plan.repo, main);
    }

    #[test]
    fn a_main_folder_among_other_projects_uses_the_central_root() {
        let dir = scratch("crowded");
        repo(&dir.join("main"));
        std::fs::create_dir_all(dir.join("another")).unwrap();
        let home = dir.join("home");
        let plan = plan_from(&dir.join("main"), "t", &Settings::default(), Some(&home)).unwrap();
        assert_eq!(plan.path, home.join(".krang-worktrees/main/t"));
    }

    #[test]
    fn a_flat_project_uses_the_central_root_or_the_named_one() {
        let dir = scratch("flat");
        let project = dir.join("my demo");
        repo(&project);
        let home = dir.join("home");
        let plan = plan_from(&project, "t", &Settings::default(), Some(&home)).unwrap();
        assert_eq!(plan.path, home.join(".krang-worktrees/my demo/t"));
        let settings = Settings {
            root: Some(dir.join("trees")),
        };
        let plan = plan_from(&project, "t", &settings, Some(&home)).unwrap();
        assert_eq!(plan.path, dir.join("trees/my demo/t"));
        assert!(
            plan_from(&project, "t", &Settings::default(), None)
                .unwrap_err()
                .contains(ENV_ROOT)
        );
    }

    #[test]
    fn a_taken_branch_or_folder_gets_a_number() {
        let dir = scratch("taken");
        let main = dir.join("demo/main");
        repo(&main);
        let settings = Settings::default();
        run(&main, &["branch", "feat/t"]);
        assert_eq!(
            plan_from(&main, "t", &settings, None).unwrap().branch,
            "feat/t-2"
        );
        std::fs::create_dir_all(dir.join("demo/worktrees/t-2")).unwrap();
        let plan = plan_from(&main, "t", &settings, None).unwrap();
        assert_eq!(plan.branch, "feat/t-3");
        assert_eq!(plan.path, dir.join("demo/worktrees/t-3"));
        // A branch that is only on the remote is taken too.
        run(
            &main,
            &["update-ref", "refs/remotes/origin/feat/t-3", "HEAD"],
        );
        assert_eq!(
            plan_from(&main, "t", &settings, None).unwrap().branch,
            "feat/t-4"
        );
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

    #[test]
    fn a_folder_that_is_no_repository_says_so() {
        let dir = scratch("plain");
        let error = plan_from(&dir, "t", &Settings::default(), None).unwrap_err();
        assert!(error.contains("is not in a git repository"), "{error}");
        assert!(error.contains("git init"), "{error}");
        let error = main_checkout(&dir.join("missing")).unwrap_err();
        assert!(error.contains("is not a folder"), "{error}");
    }
}
