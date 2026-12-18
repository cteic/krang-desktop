//! A git worktree for each agent session, so two sessions never edit the
//! same files and no work is thrown away without the person knowing.
//!
//! A worktree is a second working folder of one repository, on its own
//! branch. `docs/worktree-layout.md` says why they go where they go.
//! Nothing here can force a removal, on purpose: `removal` has the rules.

pub mod build;
pub mod programs;
pub mod removal;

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
/// Git takes no lock it can do without, because another session may be
/// working in the folder that is only being looked at.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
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
    /// Why it was locked, when whoever locked it said.
    pub lock_reason: String,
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
            "locked" => {
                entry.locked = true;
                entry.lock_reason = rest.to_string();
            }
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
    /// Files git does not follow. Ignored ones are not counted.
    pub untracked_files: usize,
    /// Commits on this branch that are on no remote.
    pub unpushed_commits: usize,
    /// Commits here that are on no remote and on no other branch.
    pub only_here: usize,
    /// The branch it is judged against. None when there is none to find.
    pub base: Option<String>,
    /// Commits here that the base does not have.
    pub unmerged: Option<usize>,
    /// When a commit, a checkout or an unsaved file last changed it, in
    /// seconds since 1970.
    pub changed: Option<u64>,
}

impl State {
    /// How many files a commit does not have yet.
    pub fn unsaved(&self) -> usize {
        self.dirty_files + self.untracked_files
    }
}

/// When a file was last written, in seconds since 1970.
fn written_at(path: &Path) -> Option<u64> {
    let written = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_secs())
}

/// Commits that `tip` has and no remote and no other branch has. `branch`
/// is the one `tip` is on, which does not count as another.
fn only_on(dir: &Path, tip: &str, branch: Option<&str>) -> Result<usize, String> {
    let own = branch.map(|branch| format!("--exclude={branch}"));
    let mut args = vec!["rev-list", "--count", tip, "--not"];
    args.extend(own.as_deref());
    args.extend(["--branches", "--remotes"]);
    counted(&git(dir, &args)?)
}

fn counted(count: &str) -> Result<usize, String> {
    count
        .parse()
        .map_err(|_| format!("git counted `{count}` commits"))
}

/// Looks at a worktree. The base is the one `create` wrote down for the
/// branch, or else what `base` finds now. A squashed merge is not seen as
/// merged, because its commits differ. The person's own git settings cannot
/// hide a new file or a changed submodule from it.
pub fn state(path: &Path) -> Result<State, String> {
    let status = git(
        path,
        &[
            "status",
            "--porcelain",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )
    .map_err(|error| format!("{} could not be checked: {error}", path.display()))?;
    let files: Vec<&str> = status.split('\0').filter(|line| !line.is_empty()).collect();
    let untracked_files = files.iter().filter(|line| line.starts_with("??")).count();
    let branch = git(path, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let unpushed = git(path, &["rev-list", "--count", "HEAD", "--not", "--remotes"])?;
    let noted = branch
        .as_deref()
        .and_then(|branch| git(path, &["config", "--get", &base_key(branch)]).ok());
    let base = noted.or_else(|| base(path).ok());
    let unmerged = base.as_deref().and_then(|base| {
        let count = git(path, &["rev-list", "--count", "HEAD", "--not", base, "--"]).ok()?;
        counted(&count).ok()
    });
    // Git writes this log at each commit and checkout.
    let log = git(
        path,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "logs/HEAD",
        ],
    )?;
    let touched = files.iter().filter_map(|line| line.get(3..));
    let changed = touched
        .filter_map(|file| written_at(&path.join(file)))
        .chain(written_at(Path::new(&log)))
        .max();
    Ok(State {
        dirty_files: files.len() - untracked_files,
        untracked_files,
        unpushed_commits: counted(&unpushed)?,
        only_here: only_on(path, "HEAD", branch.as_deref())?,
        base,
        unmerged,
        changed,
    })
}

/// The checkout a folder is in, read from git's own files, so that asking
/// costs the window's thread no more than three small reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    /// The folder at its top.
    pub top: PathBuf,
    /// The branch it is on. None between branches, such as in a rebase.
    pub branch: Option<String>,
    /// It is a worktree, not the repository's first checkout.
    pub linked: bool,
}

/// The checkout `dir` is in, or none when it is in no git repository.
pub fn checkout(dir: &Path) -> Option<Checkout> {
    let top = dir.ancestors().find(|at| at.join(".git").exists())?;
    let mark = top.join(".git");
    let inside = match mark.is_dir() {
        true => mark,
        false => {
            let pointer = std::fs::read_to_string(&mark).ok()?;
            top.join(pointer.strip_prefix("gitdir:")?.trim())
        }
    };
    let head = std::fs::read_to_string(inside.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/");
    Some(Checkout {
        top: top.to_path_buf(),
        // A repository with its branches in a table writes this name here.
        branch: branch.filter(|name| *name != ".invalid").map(String::from),
        linked: inside.join("commondir").is_file(),
    })
}

/// The branch a new worktree for this task gets, when the name is free.
pub fn branch_for(title: &str) -> String {
    format!("{BRANCH_KIND}/{}", slug(None, title))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Runs git for a test with a made-up author and no settings of the
    /// person's own.
    pub(crate) fn run(dir: &Path, args: &[&str]) -> String {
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
    pub(crate) fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("krang-worktree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// A repository with one commit on `trunk`, in a new folder.
    pub(crate) fn repo(dir: &Path) {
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
    pub(crate) fn session(dir: &Path) -> Plan {
        repo(&dir.join("upstream"));
        run(dir, &["clone", "-q", "upstream", "my demo/main"]);
        let plan = plan_from(&dir.join("my demo/main"), "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        plan
    }

    pub(crate) fn commit(dir: &Path, file: &str) {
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
        assert_eq!(entries[1].lock_reason, "agent running");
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
        let found = state(&plan.path).unwrap();
        assert!(found.changed.is_some());
        let clean = State {
            base: Some(String::from("origin/trunk")),
            unmerged: Some(0),
            changed: found.changed,
            ..State::default()
        };
        assert_eq!(found, clean);
        std::fs::write(plan.path.join("a.txt"), "changed\n").unwrap();
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        std::fs::write(plan.path.join("staged.txt"), "new\n").unwrap();
        run(&plan.path, &["add", "staged.txt"]);
        let found = state(&plan.path).unwrap();
        assert_eq!((found.dirty_files, found.untracked_files), (2, 1));
        run(&plan.path, &["commit", "-q", "-a", "-m", "work"]);
        let found = state(&plan.path).unwrap();
        assert_eq!((found.dirty_files, found.unpushed_commits), (0, 1));
        assert_eq!((found.only_here, found.unmerged), (1, Some(1)));
        run(&plan.path, &["push", "-q", "-u", "origin", "feat/t"]);
        let found = state(&plan.path).unwrap();
        assert_eq!((found.unpushed_commits, found.only_here), (0, 0));
        assert_eq!(found.unmerged, Some(1));
    }

    #[test]
    fn state_judges_against_the_base_the_branch_started_from() {
        let dir = scratch("noted");
        let main = dir.join("demo/main");
        repo(&main);
        let plan = plan_from(&main, "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        commit(&plan.path, "b.txt");
        assert_eq!(state(&plan.path).unwrap().unmerged, Some(1));
        run(&main, &["merge", "-q", "feat/t"]);
        // The first checkout moves to another branch. The base stays trunk.
        run(&main, &["checkout", "-q", "-b", "elsewhere", "HEAD~1"]);
        let found = state(&plan.path).unwrap();
        assert_eq!(found.unmerged, Some(0));
        assert_eq!((found.unpushed_commits, found.only_here), (2, 0));
        assert!(state(&dir).unwrap_err().contains("could not be checked"));
    }

    #[test]
    fn a_setting_that_hides_new_files_does_not_hide_them_from_the_check() {
        let dir = scratch("hidden");
        let plan = session(&dir);
        run(&plan.repo, &["config", "status.showUntrackedFiles", "no"]);
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        assert_eq!(state(&plan.path).unwrap().untracked_files, 1);
    }

    #[test]
    fn a_folder_s_branch_is_read_without_running_git() {
        let dir = scratch("checkout");
        let plan = session(&dir);
        std::fs::create_dir(plan.path.join("sub")).unwrap();
        let found = checkout(&plan.path.join("sub")).unwrap();
        assert_eq!(found.top, plan.path);
        assert_eq!(found.branch.as_deref(), Some("feat/t"));
        assert!(found.linked);
        let found = checkout(&plan.repo).unwrap();
        assert_eq!(found.branch.as_deref(), Some("trunk"));
        assert!(!found.linked);
        run(&plan.path, &["checkout", "-q", "--detach"]);
        assert_eq!(checkout(&plan.path).unwrap().branch, None);
        assert_eq!(checkout(&dir), None);
    }
}
