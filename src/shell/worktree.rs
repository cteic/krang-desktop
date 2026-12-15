//! A git worktree for each agent session, so two sessions never edit the
//! same files and no work is thrown away without the person knowing.
//!
//! A worktree is a second working folder of one repository, on its own
//! branch. `docs/worktree-layout.md` says why they go where they go.
//! Nothing here can force a removal, on purpose.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    let file: SettingsFile =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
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
            eprintln!("krang-desktop: [worktrees] was not used: {error}");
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
    /// The fetch before it took too long and was stopped, so the base is
    /// what was on disk.
    pub fetch_stopped: bool,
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

/// The folder that holds a project's session worktrees, whether or not
/// any has been made yet.
pub fn sessions_folder(project_dir: &Path, settings: &Settings) -> Result<PathBuf, String> {
    let main = main_checkout(project_dir)?;
    worktrees_folder(&main, settings, dirs::home_dir().as_deref())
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
                fetch_stopped: false,
            });
        }
    }
    Err(format!(
        "{task} already has 99 worktrees or branches. Remove some first."
    ))
}

/// The key in the repository's own git settings that keeps the branch a
/// session branch started from, so a later check judges it against that.
fn base_key(branch: &str) -> String {
    format!("branch.{branch}.krangBase")
}

fn text_of(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("{} is not a name git can be given here", path.display()))
}

/// Makes the planned worktree on its new branch. The branch follows no
/// remote branch, so its first push has to say where it goes. Nothing is
/// fetched first: the base is as fresh as the last fetch.
pub fn create(plan: &Plan) -> Result<(), String> {
    if let Some(parent) = plan.path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{} could not be made: {error}", parent.display()))?;
    }
    let path = text_of(&plan.path)?;
    git(
        &plan.repo,
        &[
            "worktree",
            "add",
            "--no-track",
            "-b",
            &plan.branch,
            path,
            &plan.base,
        ],
    )
    .map_err(|error| format!("no worktree was made at {path}: {error}"))?;
    git(&plan.repo, &["config", &base_key(&plan.branch), &plan.base])?;
    Ok(())
}

/// Where a session on an issue works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A new worktree on a new branch.
    Worktree(Plan),
    /// The folder is not a git repository, so the session works in it.
    Folder(PathBuf),
}

impl Place {
    pub fn path(&self) -> &Path {
        match self {
            Place::Worktree(plan) => &plan.path,
            Place::Folder(path) => path,
        }
    }
}

/// Makes the worktree a session on an issue works in. It fetches first, so
/// the branch starts from the newest integration branch it can reach. A
/// failed fetch is not an error: the Mac may be offline. Nor is one that
/// takes over [`FETCH_LIMIT`]: it is stopped, and the plan says so. Any
/// other failure is one, and no session should start in the project's own
/// checkout then.
pub fn start(
    project_dir: &Path,
    issue: &str,
    title: &str,
    settings: &Settings,
) -> Result<Place, String> {
    if main_checkout(project_dir).is_err() {
        return Ok(Place::Folder(project_dir.to_path_buf()));
    }
    let fetched = fetch_within(project_dir, FETCH_LIMIT);
    let mut plan = plan(project_dir, &slug(Some(issue), title), settings)?;
    plan.fetch_stopped = !fetched;
    create(&plan)?;
    Ok(Place::Worktree(plan))
}

/// How long a fetch may take before a session starts from what is on disk.
const FETCH_LIMIT: Duration = Duration::from_secs(60);

/// Fetches from `origin`. False when it was still going after `limit` and
/// was stopped, with whatever it had started, such as `ssh`.
fn fetch_within(project_dir: &Path, limit: Duration) -> bool {
    let started = Command::new("git")
        .arg("-C")
        .arg(project_dir)
        .args(["fetch", "--quiet", "--prune", "origin"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let Ok(mut fetch) = started else {
        return true;
    };
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if !matches!(fetch.try_wait(), Ok(None)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Ok(group) = i32::try_from(fetch.id()) {
        crate::chat::runner::stop_group(group);
    }
    let _ = fetch.wait();
    false
}

/// One working folder of a repository, as git lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// The branch's short name. `None` is a bare repository or no branch.
    pub branch: Option<String>,
    /// The commit it is on. Empty for a bare repository.
    pub head: String,
    /// Locked, so git will not remove or prune it.
    pub locked: bool,
    /// Its folder is gone, so `git worktree prune` would forget it.
    pub prunable: bool,
}

/// Reads what `git worktree list --porcelain` prints: a block of lines for
/// each folder, with an empty line between blocks.
pub fn parse_list(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == "worktree" {
            entries.push(Entry {
                path: PathBuf::from(rest),
                ..Entry::default()
            });
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        match word {
            "HEAD" => entry.head = rest.to_string(),
            "branch" => {
                let name = rest.strip_prefix("refs/heads/").unwrap_or(rest);
                entry.branch = Some(name.to_string());
            }
            "locked" => entry.locked = true,
            "prunable" => entry.prunable = true,
            _ => {}
        }
    }
    entries
}

/// Every working folder of the project's repository. The first is the
/// repository's own checkout.
pub fn list(project_dir: &Path) -> Result<Vec<Entry>, String> {
    let repo = main_checkout(project_dir)?;
    git(&repo, &["worktree", "list", "--porcelain"]).map(|text| parse_list(&text))
}

/// What a worktree holds that removing it could lose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// Files git follows that are changed, staged or not.
    pub dirty_files: usize,
    /// Files and folders git does not follow. Ignored ones are not counted.
    pub untracked_files: usize,
    /// Commits on this branch that are on no remote.
    pub unpushed_commits: usize,
    /// The branch follows a remote branch.
    pub has_upstream: bool,
    /// Every commit here is already in the base branch.
    pub merged_into_base: bool,
}

/// Looks at a worktree. The base is the one `create` wrote down for the
/// branch, or else what `base` finds now. A squashed merge is not seen as
/// merged, because its commits differ.
pub fn state(path: &Path) -> Result<State, String> {
    let status = git(path, &["status", "--porcelain"])
        .map_err(|error| format!("{} could not be checked: {error}", path.display()))?;
    let untracked_files = status.lines().filter(|line| line.starts_with("??")).count();
    let dirty_files = status.lines().count() - untracked_files;
    let count = git(path, &["rev-list", "--count", "HEAD", "--not", "--remotes"])?;
    let unpushed_commits = count
        .parse()
        .map_err(|_| format!("git counted `{count}` commits"))?;
    let has_upstream = git(path, &["rev-parse", "--abbrev-ref", "@{upstream}"]).is_ok();
    let noted = git(path, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .and_then(|branch| git(path, &["config", "--get", &base_key(&branch)]));
    let base = match noted {
        Ok(base) => base,
        Err(_) => base(path)?,
    };
    let merged_into_base = git(path, &["merge-base", "--is-ancestor", "HEAD", &base]).is_ok();
    Ok(State {
        dirty_files,
        untracked_files,
        unpushed_commits,
        has_upstream,
        merged_into_base,
    })
}

/// Why a worktree may not be removed. Each one is work that would be lost
/// or left where nobody looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// This many followed files have changes that are not committed.
    Uncommitted(usize),
    /// This many files or folders are not followed by git.
    Untracked(usize),
    /// This many commits are on no remote and not in the base branch.
    Unpushed(usize),
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Uncommitted(count) => write!(
                f,
                "{count} changed file(s) are not committed. Commit or discard them first."
            ),
            Self::Untracked(count) => write!(
                f,
                "{count} new file(s) are not in git. Add and commit them, or delete them first."
            ),
            Self::Unpushed(count) => write!(
                f,
                "{count} commit(s) are on no remote and not merged. Push or merge the branch first."
            ),
        }
    }
}

/// Whether removing a worktree in this state loses nothing. There is no
/// way to overrule a refusal here: the person fixes the cause instead.
pub fn may_remove(state: &State) -> Result<(), Reason> {
    if state.dirty_files > 0 {
        return Err(Reason::Uncommitted(state.dirty_files));
    }
    if state.untracked_files > 0 {
        return Err(Reason::Untracked(state.untracked_files));
    }
    if state.unpushed_commits > 0 && !state.merged_into_base {
        return Err(Reason::Unpushed(state.unpushed_commits));
    }
    Ok(())
}

/// Removes a session's worktree when `may_remove` allows it, and says why
/// when it does not. The branch is kept. Git is asked plainly, so it still
/// refuses a locked worktree or a file that changed a moment ago.
pub fn remove(path: &Path) -> Result<(), String> {
    let repo = main_checkout(path)?;
    let top = git(
        path,
        &["rev-parse", "--path-format=absolute", "--show-toplevel"],
    )?;
    if Path::new(&top) == repo {
        return Err(format!(
            "{top} is the project's own checkout, not a session worktree, so it is not removed"
        ));
    }
    may_remove(&state(Path::new(&top))?)
        .map_err(|reason| format!("{top} was not removed: {reason}"))?;
    git(&repo, &["worktree", "remove", &top])
        .map(|_| ())
        .map_err(|error| format!("{top} was not removed: {error}"))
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
    fn a_session_starts_in_its_own_worktree_or_in_a_plain_folder() {
        let dir = scratch("start");
        let settings = Settings {
            root: Some(dir.join("trees")),
        };
        // A folder that is no repository is used as it is.
        let plain = dir.join("notes");
        std::fs::create_dir_all(&plain).unwrap();
        let place = start(&plain, "DEMO-1", "Tidy up", &settings).unwrap();
        assert_eq!(place, Place::Folder(plain));
        // A repository gets a worktree on a new branch. It has no remote,
        // so the fetch fails, and the session still starts.
        let project = dir.join("api");
        repo(&project);
        let place = start(&project, "DEMO-12", "Keep blank dates", &settings).unwrap();
        let Place::Worktree(plan) = &place else {
            panic!("expected a worktree, got {place:?}");
        };
        assert_eq!(plan.branch, "feat/demo-12-keep-blank-dates");
        assert!(place.path().join("a.txt").exists());
        assert_ne!(place.path(), project);
        // Starting the same issue again never reuses or overwrites it.
        let again = start(&project, "DEMO-12", "Keep blank dates", &settings).unwrap();
        assert_ne!(again.path(), place.path());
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
    fn a_fetch_that_hangs_is_stopped_and_one_that_fails_is_not_waited_for() {
        let dir = scratch("hang");
        let plan = session(&dir);
        let remote = [
            "remote",
            "set-url",
            "origin",
            "ssh://demo@example.invalid/demo",
        ];
        run(&plan.repo, &remote);
        // Run in place of `ssh`, so nothing reaches for a network.
        run(&plan.repo, &["config", "core.sshCommand", "sleep 30; true"]);
        let started = Instant::now();
        assert!(!fetch_within(&plan.repo, Duration::from_millis(400)));
        assert!(started.elapsed() < Duration::from_secs(10));
        run(&plan.repo, &["config", "core.sshCommand", "false"]);
        assert!(fetch_within(&plan.repo, Duration::from_secs(20)));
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

    /// A clone of a one-commit repository, with a session worktree in it.
    fn session(dir: &Path) -> Plan {
        repo(&dir.join("upstream"));
        run(dir, &["clone", "-q", "upstream", "my demo/main"]);
        let plan = plan_from(&dir.join("my demo/main"), "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        plan
    }

    fn commit(dir: &Path, file: &str) {
        std::fs::write(dir.join(file), "more\n").unwrap();
        run(dir, &["add", file]);
        run(dir, &["commit", "-q", "-m", file]);
    }

    #[test]
    fn create_makes_the_worktree_on_its_branch_in_a_path_with_spaces() {
        let dir = scratch("create");
        let plan = session(&dir);
        assert_eq!(plan.path, dir.join("my demo/worktrees/t"));
        assert_eq!(plan.base, "origin/trunk");
        assert!(plan.path.join("a.txt").is_file());
        assert_eq!(run(&plan.path, &["branch", "--show-current"]), "feat/t");
        let entries = list(&plan.path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, plan.repo);
        assert_eq!(entries[1].path, plan.path);
        assert_eq!(entries[1].branch.as_deref(), Some("feat/t"));
        assert_eq!(entries[1].head, run(&plan.repo, &["rev-parse", "HEAD"]));
        // The next plan for the same task does not reuse the name.
        let next = plan_from(&plan.repo, "t", &Settings::default(), None).unwrap();
        assert_eq!(next.branch, "feat/t-2");
    }

    #[test]
    fn create_says_why_git_refused() {
        let dir = scratch("refused");
        let mut plan = session(&dir);
        plan.path = dir.join("my demo/worktrees/other");
        let error = create(&plan).unwrap_err();
        assert!(error.starts_with("no worktree was made at"), "{error}");
        assert!(error.contains("already exists"), "{error}");
        assert!(!plan.path.exists());
    }

    #[test]
    fn the_list_is_read_with_locks_and_missing_folders() {
        let text = "worktree /Users/demo/src/my demo/main\nHEAD 1111\nbranch refs/heads/trunk\n\n\
            worktree /Users/demo/src/my demo/worktrees/a\nHEAD 2222\nbranch refs/heads/feat/a\nlocked agent running\n\n\
            worktree /Users/demo/src/my demo/worktrees/b\nHEAD 3333\ndetached\nprunable gitdir file points to non-existent location\n\n\
            worktree /Users/demo/src/store.git\nbare\n";
        let entries = parse_list(text);
        assert_eq!(entries.len(), 4);
        assert_eq!(
            entries[0].path,
            PathBuf::from("/Users/demo/src/my demo/main")
        );
        assert_eq!(entries[0].branch.as_deref(), Some("trunk"));
        assert!(!entries[0].locked && !entries[0].prunable);
        assert_eq!(entries[1].branch.as_deref(), Some("feat/a"));
        assert!(entries[1].locked && !entries[1].prunable);
        assert_eq!(
            (entries[2].branch.as_deref(), entries[2].head.as_str()),
            (None, "3333")
        );
        assert!(entries[2].prunable && !entries[2].locked);
        assert_eq!(
            (entries[3].branch.as_deref(), entries[3].head.as_str()),
            (None, "")
        );
    }

    #[test]
    fn git_reports_a_lock_and_a_missing_folder() {
        let dir = scratch("locked");
        let plan = session(&dir);
        run(
            &plan.repo,
            &["worktree", "lock", plan.path.to_str().unwrap()],
        );
        assert!(list(&plan.repo).unwrap()[1].locked);
        run(
            &plan.repo,
            &["worktree", "unlock", plan.path.to_str().unwrap()],
        );
        std::fs::remove_dir_all(&plan.path).unwrap();
        let entries = list(&plan.repo).unwrap();
        assert!(entries[1].prunable && !entries[1].locked);
    }

    #[test]
    fn state_counts_changed_untracked_and_unpushed() {
        let dir = scratch("state");
        let plan = session(&dir);
        let clean = State {
            merged_into_base: true,
            ..State::default()
        };
        assert_eq!(state(&plan.path).unwrap(), clean);
        std::fs::write(plan.path.join("a.txt"), "changed\n").unwrap();
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        std::fs::write(plan.path.join("staged.txt"), "new\n").unwrap();
        run(&plan.path, &["add", "staged.txt"]);
        let found = state(&plan.path).unwrap();
        assert_eq!((found.dirty_files, found.untracked_files), (2, 1));
        run(&plan.path, &["commit", "-q", "-a", "-m", "work"]);
        let found = state(&plan.path).unwrap();
        assert_eq!((found.dirty_files, found.unpushed_commits), (0, 1));
        assert!(!found.has_upstream && !found.merged_into_base);
        run(&plan.path, &["push", "-q", "-u", "origin", "feat/t"]);
        let found = state(&plan.path).unwrap();
        assert_eq!(found.unpushed_commits, 0);
        assert!(found.has_upstream && !found.merged_into_base);
    }

    #[test]
    fn state_judges_against_the_base_the_branch_started_from() {
        let dir = scratch("noted");
        let main = dir.join("demo/main");
        repo(&main);
        let plan = plan_from(&main, "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        commit(&plan.path, "b.txt");
        assert!(!state(&plan.path).unwrap().merged_into_base);
        run(&main, &["merge", "-q", "feat/t"]);
        // The first checkout moves to another branch. The base stays trunk.
        run(&main, &["checkout", "-q", "-b", "elsewhere", "HEAD~1"]);
        let found = state(&plan.path).unwrap();
        assert!(found.merged_into_base);
        assert_eq!(found.unpushed_commits, 2);
        assert!(state(&dir).unwrap_err().contains("could not be checked"));
    }

    #[test]
    fn only_a_worktree_with_nothing_to_lose_may_be_removed() {
        let clean = State::default();
        assert_eq!(may_remove(&clean), Ok(()));
        let dirty = State {
            dirty_files: 2,
            untracked_files: 1,
            ..clean.clone()
        };
        assert_eq!(may_remove(&dirty), Err(Reason::Uncommitted(2)));
        let untracked = State {
            untracked_files: 1,
            merged_into_base: true,
            ..clean.clone()
        };
        assert_eq!(may_remove(&untracked), Err(Reason::Untracked(1)));
        let unpushed = State {
            unpushed_commits: 3,
            has_upstream: true,
            ..clean.clone()
        };
        assert_eq!(may_remove(&unpushed), Err(Reason::Unpushed(3)));
        let merged = State {
            unpushed_commits: 3,
            merged_into_base: true,
            ..clean
        };
        assert_eq!(may_remove(&merged), Ok(()));
        assert!(
            Reason::Unpushed(3)
                .to_string()
                .starts_with("3 commit(s) are on no remote")
        );
    }

    #[test]
    fn a_dirty_worktree_is_refused_and_left_alone() {
        let dir = scratch("dirty");
        let plan = session(&dir);
        std::fs::write(plan.path.join("a.txt"), "changed\n").unwrap();
        let error = remove(&plan.path).unwrap_err();
        assert!(
            error.contains("1 changed file(s) are not committed"),
            "{error}"
        );
        run(&plan.path, &["checkout", "-q", "a.txt"]);
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        let error = remove(&plan.path).unwrap_err();
        assert!(error.contains("1 new file(s) are not in git"), "{error}");
        assert_eq!(
            std::fs::read_to_string(plan.path.join("new.txt")).unwrap(),
            "new\n"
        );
    }

    #[test]
    fn an_unpushed_commit_is_refused_and_a_pushed_one_is_not() {
        let dir = scratch("unpushed");
        let plan = session(&dir);
        commit(&plan.path, "b.txt");
        let error = remove(&plan.path).unwrap_err();
        assert!(error.contains("1 commit(s) are on no remote"), "{error}");
        assert!(plan.path.join("b.txt").is_file());
        run(&plan.path, &["push", "-q", "origin", "feat/t"]);
        remove(&plan.path).unwrap();
        assert!(!plan.path.exists());
        assert_eq!(list(&plan.repo).unwrap().len(), 1);
    }

    #[test]
    fn a_merged_clean_worktree_is_removed_and_its_branch_kept() {
        let dir = scratch("merged");
        let main = dir.join("my demo/main");
        repo(&main);
        let plan = plan_from(&main, "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        commit(&plan.path, "b.txt");
        assert!(remove(&plan.path).is_err());
        run(&main, &["merge", "-q", "feat/t"]);
        // Asked from a folder inside it, the whole worktree goes.
        std::fs::create_dir(plan.path.join("sub")).unwrap();
        remove(&plan.path.join("sub")).unwrap();
        assert!(!plan.path.exists());
        assert_eq!(run(&main, &["branch", "--list", "feat/t"]), "feat/t");
    }

    #[test]
    fn the_first_checkout_and_a_locked_worktree_are_never_removed() {
        let dir = scratch("kept");
        let plan = session(&dir);
        let error = remove(&plan.repo).unwrap_err();
        assert!(error.contains("is the project's own checkout"), "{error}");
        assert!(plan.repo.join("a.txt").is_file());
        run(
            &plan.repo,
            &["worktree", "lock", plan.path.to_str().unwrap()],
        );
        let error = remove(&plan.path).unwrap_err();
        assert!(error.contains("locked"), "{error}");
        assert!(plan.path.join("a.txt").is_file());
        assert!(
            remove(&dir)
                .unwrap_err()
                .contains("is not in a git repository")
        );
    }
}
