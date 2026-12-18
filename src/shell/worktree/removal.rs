//! Removing a worktree: what would go, why it may not, and the removal.
//!
//! Every check is made when the person asks and again when they confirm,
//! because another session may have worked in the folder in between. Git is
//! never told to force anything, so what it refuses stays refused.

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::programs::{self, Program};
use super::{Entry, State, base, git, list, main_checkout, only_on, state};

/// Why a worktree may not be removed. Each one is work that would be lost
/// or left where nobody looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// It is the repository's first checkout.
    MainCheckout,
    /// Git does not list it as a worktree of this project.
    NotListed,
    /// Its folder is not there any more.
    FolderGone,
    /// It is locked, with what whoever locked it wrote.
    Locked(String),
    /// Something in the window works in it, such as `chat`.
    InUse(&'static str),
    /// A program on this Mac uses a file or a folder in it.
    Running(Program),
    /// It could not be told which programs use it, and why.
    Unchecked(String),
    /// Another worktree of the repository is inside it.
    Holds(PathBuf),
    /// This many followed files have changes that are not committed.
    Uncommitted(usize),
    /// This many files are not followed by git.
    Untracked(usize),
    /// This many commits are on no other branch and no remote.
    OnlyHere(usize),
    /// There is no build output that may be cleared, and why.
    NoBuild(&'static str),
    /// This many files in the build folder are followed by git.
    TrackedBuild(usize),
    /// It is not as it was when the person was shown what would go.
    Changed,
    /// Git could not say, or refused.
    Git(String),
}

fn many(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {more}"),
    }
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MainCheckout => {
                write!(f, "This is the project folder itself, not a worktree.")
            }
            Self::NotListed => write!(f, "Git does not list this folder as a worktree."),
            Self::FolderGone => write!(
                f,
                "Its folder is gone already. Run `git worktree prune` in the project to forget it."
            ),
            Self::Locked(why) if why.is_empty() => {
                write!(
                    f,
                    "It is locked. Unlock it with `git worktree unlock` first."
                )
            }
            Self::Locked(why) => write!(
                f,
                "It is locked: {why}. Unlock it with `git worktree unlock` first."
            ),
            Self::InUse(what) => write!(f, "A {what} is open in it. Close the {what} first."),
            Self::Running(program) => write!(f, "{program}. Quit it first."),
            Self::Unchecked(why) => {
                write!(f, "It could not be checked for running programs: {why}.")
            }
            Self::NoBuild(why) => write!(f, "{why}"),
            Self::TrackedBuild(count) => write!(
                f,
                "{} in git, so the target folder is not only build output.",
                many(*count, "file in it is", "files in it are")
            ),
            Self::Holds(path) => write!(
                f,
                "Another worktree is inside it, at {}. Remove that one first.",
                path.display()
            ),
            Self::Uncommitted(count) => write!(
                f,
                "{} not committed. Commit or discard the changes first.",
                many(*count, "changed file is", "changed files are")
            ),
            Self::Untracked(count) => write!(
                f,
                "{} not in git. Commit or delete them first.",
                many(*count, "new file is", "new files are")
            ),
            Self::OnlyHere(count) => write!(
                f,
                "{} on no other branch and no remote. Push or merge the branch first.",
                many(*count, "commit is", "commits are")
            ),
            Self::Changed => write!(f, "It changed since you looked. Look again first."),
            Self::Git(said) => write!(f, "{said}"),
        }
    }
}

/// A folder something in the window works in, and what that is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub folder: PathBuf,
    pub what: &'static str,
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
    if state.only_here > 0 {
        return Err(Reason::OnlyHere(state.only_here));
    }
    Ok(())
}

/// Folders and files that tools make again when asked. Anything else that
/// git ignores may be the person's own, and is named before it goes.
const BUILD_OUTPUT: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    "coverage",
    "DerivedData",
    "Pods",
    "__pycache__",
    "venv",
    ".venv",
    ".build",
    ".cache",
    ".dart_tool",
    ".expo",
    ".gradle",
    ".mypy_cache",
    ".next",
    ".nuxt",
    ".output",
    ".parcel-cache",
    ".pnpm-store",
    ".pytest_cache",
    ".ruff_cache",
    ".svelte-kit",
    ".turbo",
    ".vite",
    ".wrangler",
    ".DS_Store",
    "next-env.d.ts",
];

const BUILD_ENDINGS: &[&str] = &[".log", ".pyc", ".tsbuildinfo"];

fn is_settings(path: &str) -> bool {
    let name = path.trim_end_matches('/').rsplit('/').next();
    name.is_some_and(|name| name.starts_with(".env"))
}

fn is_build_output(path: &str) -> bool {
    !is_settings(path)
        && (path.split('/').any(|part| BUILD_OUTPUT.contains(&part))
            || BUILD_ENDINGS.iter().any(|ending| path.ends_with(ending)))
}

/// The files git ignores in a worktree. Git removes them with the folder
/// and does not say so. Only names are read, never what is in a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ignored {
    /// What looks like the person's own, `.env` files first.
    pub own: Vec<String>,
    /// What a build or an install makes again.
    pub build: Vec<String>,
}

pub fn ignored(path: &Path) -> Result<Ignored, String> {
    let names = git(
        path,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )?;
    let names = names.split('\0').filter(|name| !name.is_empty());
    let (build, mut own): (Vec<String>, Vec<String>) = names
        .map(String::from)
        .partition(|name| is_build_output(name));
    own.sort_by_key(|name| (!is_settings(name), name.clone()));
    Ok(Ignored { own, build })
}

/// How much disk a folder uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    /// What its files take up, each counted once.
    pub used: u64,
    /// What comes back when it goes. A file that is also linked from
    /// outside the folder, such as in a package store, gives nothing back.
    pub freed: u64,
    /// Some of it could not be read, so there is more than this.
    pub partial: bool,
}

impl Size {
    /// The two together.
    pub fn plus(self, other: Size) -> Size {
        Size {
            used: self.used + other.used,
            freed: self.freed + other.freed,
            partial: self.partial || other.partial,
        }
    }
}

/// What a worktree takes: its build output, when it has any that may be
/// cleared, and everything else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    pub build: Option<Size>,
    pub rest: Size,
}

impl Parts {
    pub fn whole(self) -> Size {
        self.rest.plus(self.build.unwrap_or_default())
    }
}

/// Measures a worktree in its two parts, as slowly as [`measure`] does.
pub fn measure_parts(worktree: &Path) -> Parts {
    let target = super::build::made_by_cargo(worktree).ok();
    Parts {
        build: target.as_deref().map(measure),
        rest: measure_but(worktree, target.as_deref()),
    }
}

/// Measures a folder. It reads every entry, so a big one takes a while:
/// never call it on the window's thread. Links are not followed.
pub fn measure(folder: &Path) -> Size {
    measure_but(folder, None)
}

/// Measures a folder without one of the folders in it.
fn measure_but(folder: &Path, skip: Option<&Path>) -> Size {
    let mut size = Size::default();
    // For a file with several names: how many are in here, and its blocks.
    let mut linked: HashMap<(u64, u64), (u64, u64, u64)> = HashMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            size.partial = true;
            continue;
        };
        for entry in entries {
            let Ok((entry, meta)) = entry.and_then(|entry| Ok((entry.path(), entry.metadata()?)))
            else {
                size.partial = true;
                continue;
            };
            if skip == Some(entry.as_path()) {
                continue;
            }
            let space = meta.blocks() * 512;
            if meta.is_dir() {
                folders.push(entry);
            } else if meta.nlink() > 1 {
                let names = linked.entry((meta.dev(), meta.ino()));
                names.or_insert((0, meta.nlink(), space)).0 += 1;
                continue;
            }
            size.used += space;
            size.freed += space;
        }
    }
    for (here, everywhere, space) in linked.into_values() {
        size.used += space;
        if here >= everywhere {
            size.freed += space;
        }
    }
    size
}

/// An amount of disk as the Finder writes it, such as `1.2 GB`.
pub fn space_words(bytes: u64) -> String {
    let units = [(1_000_000_000, "GB"), (1_000_000, "MB"), (1_000, "KB")];
    for (unit, name) in units {
        if bytes >= unit {
            let tenths = bytes / (unit / 10);
            return match tenths {
                tenths if tenths >= 100 || tenths % 10 == 0 => format!("{} {name}", tenths / 10),
                tenths => format!("{}.{} {name}", tenths / 10, tenths % 10),
            };
        }
    }
    format!("{bytes} bytes")
}

/// One working folder of a project, with what is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub entry: Entry,
    /// The repository's first checkout, which is never removed.
    pub main: bool,
    /// What it holds, or why git could not say.
    pub state: Result<State, String>,
}

/// Every working folder of the project's repository, the first checkout
/// first. It runs git several times for each, so not on the window's thread.
pub fn rows(project_dir: &Path) -> Result<Vec<Row>, String> {
    let entries = list(project_dir)?;
    let row = |(index, entry): (usize, Entry)| Row {
        main: index == 0,
        state: match entry.path.is_dir() {
            true => state(&entry.path),
            false => Err(Reason::FolderGone.to_string()),
        },
        entry,
    };
    Ok(entries.into_iter().enumerate().map(row).collect())
}

/// What removing a worktree would take with it, shown before it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub path: PathBuf,
    pub branch: Option<String>,
    /// The commit it is on, so a later look can tell that it moved.
    pub head: String,
    pub ignored: Ignored,
}

/// Looks at one worktree and says what would go with it, or why it may not
/// go. `path` has to be one that git lists, spelled as git lists it.
pub fn preview(project_dir: &Path, path: &Path, in_use: &[InUse]) -> Result<Preview, Reason> {
    preview_when(project_dir, path, in_use, &programs::inside)
}

/// Asks which program uses a folder. A test gives an answer of its own.
type Probe<'a> = &'a dyn Fn(&Path) -> Result<Option<Program>, String>;

fn preview_when(
    project_dir: &Path,
    path: &Path,
    in_use: &[InUse],
    programs: Probe,
) -> Result<Preview, Reason> {
    let entries = list(project_dir).map_err(Reason::Git)?;
    let at = entries.iter().position(|entry| entry.path == path);
    let at = at.ok_or(Reason::NotListed)?;
    let entry = &entries[at];
    if at == 0 || main_checkout(project_dir).as_deref() == Ok(path) {
        return Err(Reason::MainCheckout);
    }
    if entry.locked {
        return Err(Reason::Locked(entry.lock_reason.clone()));
    }
    if !path.is_dir() {
        return Err(Reason::FolderGone);
    }
    if let Some(user) = in_use.iter().find(|user| user.folder.starts_with(path)) {
        return Err(Reason::InUse(user.what));
    }
    let inside = |other: &&Entry| other.path != path && other.path.starts_with(path);
    if let Some(other) = entries.iter().find(inside) {
        return Err(Reason::Holds(other.path.clone()));
    }
    may_remove(&state(path).map_err(Reason::Git)?)?;
    let ignored = ignored(path).map_err(Reason::Git)?;
    // Last, because it takes the longest.
    match programs(path) {
        Ok(None) => {}
        Ok(Some(program)) => return Err(Reason::Running(program)),
        Err(error) => return Err(Reason::Unchecked(error)),
    }
    Ok(Preview {
        path: path.to_path_buf(),
        branch: entry.branch.clone(),
        head: entry.head.clone(),
        ignored,
    })
}

/// Removes the worktree the person was shown. It looks again first, and
/// refuses when anything in the preview is no longer so. The branch stays.
/// Git is asked plainly, so it still refuses a file that changed a moment
/// ago, whatever the person's settings say about showing new files.
pub fn remove(project_dir: &Path, shown: &Preview, in_use: &[InUse]) -> Result<(), Reason> {
    remove_when(project_dir, shown, in_use, &programs::inside)
}

fn remove_when(
    project_dir: &Path,
    shown: &Preview,
    in_use: &[InUse],
    programs: Probe,
) -> Result<(), Reason> {
    let now = preview_when(project_dir, &shown.path, in_use, programs)?;
    let told: HashSet<&String> = shown.ignored.own.iter().collect();
    let moved = (&now.branch, &now.head) != (&shown.branch, &shown.head);
    if moved || now.ignored.own.iter().any(|name| !told.contains(name)) {
        return Err(Reason::Changed);
    }
    let repo = main_checkout(project_dir).map_err(Reason::Git)?;
    let path = super::text_of(&shown.path).map_err(Reason::Git)?;
    git(
        &repo,
        &[
            "-c",
            "status.showUntrackedFiles=all",
            "worktree",
            "remove",
            path,
        ],
    )
    .map(|_| ())
    .map_err(|error| Reason::Git(format!("Git did not remove {path}: {error}")))
}

/// Whether a branch is one the app may offer to delete: not the branch the
/// project's work is merged into.
pub fn may_offer_branch(project_dir: &Path, branch: &str) -> bool {
    base(project_dir).is_ok_and(|base| {
        base != branch && base.split_once('/').map(|(_, name)| name) != Some(branch)
    })
}

/// Deletes a branch whose worktree was removed, the careful way: `git
/// branch -d`, which keeps one that is not merged. It is refused here first
/// when it holds a commit that nothing else has.
pub fn delete_branch(project_dir: &Path, branch: &str) -> Result<(), String> {
    let repo = main_checkout(project_dir)?;
    if !may_offer_branch(&repo, branch) {
        return Err(format!(
            "{branch} was kept: the project's work is merged into it"
        ));
    }
    let only = only_on(&repo, &format!("refs/heads/{branch}"), Some(branch))?;
    if only > 0 {
        return Err(format!("{branch} was kept: {}", Reason::OnlyHere(only)));
    }
    git(&repo, &["branch", "-d", branch])
        .map(|_| ())
        .map_err(|error| match error.contains("not fully merged") {
            // Git's own words go on to say how to force it.
            true => format!(
                "{branch} was kept: git says it is not merged into the branch the project folder is on."
            ),
            false => format!("{branch} was kept: {error}"),
        })
}

#[cfg(test)]
mod tests {
    use super::super::programs::tests::running_from;
    use super::super::tests::{commit, repo, run, scratch, session};
    use super::super::{Plan, Settings, create, plan_from};
    use super::*;

    /// No program uses the folder. Asking for real takes seconds.
    fn quiet(_: &Path) -> Result<Option<Program>, String> {
        Ok(None)
    }

    fn preview(project: &Path, path: &Path, in_use: &[InUse]) -> Result<Preview, Reason> {
        preview_when(project, path, in_use, &quiet)
    }

    fn remove(project: &Path, shown: &Preview, in_use: &[InUse]) -> Result<(), Reason> {
        remove_when(project, shown, in_use, &quiet)
    }

    /// Looks and removes at once, with nothing open in the window.
    fn take(plan: &Plan) -> Result<(), Reason> {
        remove(&plan.repo, &preview(&plan.repo, &plan.path, &[])?, &[])
    }

    fn branches(plan: &Plan) -> String {
        run(&plan.repo, &["branch", "--format=%(refname:short)"])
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
            ..clean.clone()
        };
        assert_eq!(may_remove(&untracked), Err(Reason::Untracked(1)));
        let only = State {
            unpushed_commits: 3,
            only_here: 3,
            ..clean.clone()
        };
        assert_eq!(may_remove(&only), Err(Reason::OnlyHere(3)));
        let elsewhere = State {
            unpushed_commits: 3,
            unmerged: Some(3),
            ..clean
        };
        assert_eq!(may_remove(&elsewhere), Ok(()));
    }

    #[test]
    fn a_changed_or_new_file_is_refused_and_left_alone() {
        let dir = scratch("dirty");
        let plan = session(&dir);
        std::fs::write(plan.path.join("a.txt"), "changed\n").unwrap();
        assert_eq!(take(&plan), Err(Reason::Uncommitted(1)));
        run(&plan.path, &["checkout", "-q", "a.txt"]);
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        assert_eq!(take(&plan), Err(Reason::Untracked(1)));
        // Nor does a setting that hides new files from git's own check.
        run(&plan.repo, &["config", "status.showUntrackedFiles", "no"]);
        assert_eq!(take(&plan), Err(Reason::Untracked(1)));
        let kept = std::fs::read_to_string(plan.path.join("new.txt"));
        assert_eq!(kept.unwrap(), "new\n");
    }

    #[test]
    fn a_commit_found_nowhere_else_is_refused_until_it_is_somewhere() {
        let dir = scratch("unpushed");
        let plan = session(&dir);
        commit(&plan.path, "b.txt");
        assert_eq!(take(&plan), Err(Reason::OnlyHere(1)));
        assert!(plan.path.join("b.txt").is_file());
        // With no branch either, the commit would be lost for good.
        run(&plan.path, &["checkout", "-q", "--detach"]);
        commit(&plan.path, "c.txt");
        assert_eq!(take(&plan), Err(Reason::OnlyHere(1)));
        run(&plan.path, &["checkout", "-q", "feat/t"]);
        run(&plan.path, &["push", "-q", "origin", "feat/t"]);
        assert_eq!(take(&plan), Ok(()));
        assert!(!plan.path.exists());
        assert_eq!(list(&plan.repo).unwrap().len(), 1);
    }

    #[test]
    fn a_commit_on_another_branch_is_not_lost_and_the_branch_is_kept() {
        let dir = scratch("merged");
        let main = dir.join("my demo/main");
        repo(&main);
        let plan = plan_from(&main, "t", &Settings::default(), None).unwrap();
        create(&plan).unwrap();
        commit(&plan.path, "b.txt");
        assert!(take(&plan).is_err());
        run(&main, &["merge", "-q", "feat/t"]);
        assert_eq!(take(&plan), Ok(()));
        assert!(!plan.path.exists());
        assert_eq!(branches(&plan), "feat/t\ntrunk");
    }

    #[test]
    fn the_project_folder_a_locked_worktree_and_a_stranger_are_never_removed() {
        let dir = scratch("kept");
        let plan = session(&dir);
        let look = |path: &Path| preview(&plan.repo, path, &[]).unwrap_err();
        assert_eq!(look(&plan.repo), Reason::MainCheckout);
        // Asked from inside the worktree, the first checkout is the same.
        let from_inside = preview(&plan.path, &plan.repo, &[]).unwrap_err();
        assert_eq!(from_inside, Reason::MainCheckout);
        assert_eq!(look(&dir.join("upstream")), Reason::NotListed);
        assert_eq!(look(&plan.path.join("sub")), Reason::NotListed);
        let path = plan.path.to_str().unwrap();
        run(
            &plan.repo,
            &["worktree", "lock", "--reason", "agent running", path],
        );
        assert_eq!(look(&plan.path), Reason::Locked("agent running".into()));
        assert!(plan.path.join("a.txt").is_file());
        run(&plan.repo, &["worktree", "unlock", path]);
        std::fs::remove_dir_all(&plan.path).unwrap();
        assert_eq!(look(&plan.path), Reason::FolderGone);
    }

    #[test]
    fn a_worktree_something_works_in_is_refused() {
        let dir = scratch("in-use");
        let plan = session(&dir);
        let chat = |folder: PathBuf| InUse {
            folder,
            what: "chat",
        };
        let elsewhere = chat(dir.join("my demo/worktrees/t-2"));
        assert!(preview(&plan.repo, &plan.path, &[elsewhere]).is_ok());
        let inside = [chat(plan.path.join("src"))];
        let refused = preview(&plan.repo, &plan.path, &inside).unwrap_err();
        assert_eq!(refused, Reason::InUse("chat"));
        assert!(refused.to_string().contains("Close the chat first"));
        // A chat opened in it after the person looked stops the removal.
        let shown = preview(&plan.repo, &plan.path, &[]).unwrap();
        assert_eq!(
            remove(&plan.repo, &shown, &inside),
            Err(Reason::InUse("chat"))
        );
        assert!(plan.path.join("a.txt").is_file());
    }

    #[test]
    fn a_worktree_a_program_runs_from_is_refused_and_so_is_a_check_that_fails() {
        let dir = scratch("running");
        let plan = session(&dir);
        std::fs::write(plan.repo.join(".git/info/exclude"), "target/\n").unwrap();
        let shown = super::preview(&plan.repo, &plan.path, &[]).unwrap();
        // The program works in another folder. Only its file is in here.
        let running = running_from(&plan.path.join("target/release/Demo App"));
        match super::remove(&plan.repo, &shown, &[]) {
            Err(Reason::Running(program)) => {
                assert_eq!(program.pid, running.id());
                assert!(program.name.contains("Demo App"), "{program}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        drop(running);
        let fails = |_: &Path| Err(String::from("lsof could not be run"));
        let refused = remove_when(&plan.repo, &shown, &[], &fails).unwrap_err();
        assert!(refused.to_string().contains("could not be checked"));
        assert!(plan.path.join("a.txt").is_file());
    }

    #[test]
    fn build_output_is_measured_apart_from_the_rest() {
        let dir = scratch("parts");
        let target = dir.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("app"), vec![1; 400_000]).unwrap();
        std::fs::write(dir.join("notes"), vec![1; 100_000]).unwrap();
        // Without cargo's mark it is part of the rest.
        let parts = measure_parts(&dir);
        assert!(parts.build.is_none() && parts.rest.used >= 500_000);
        let tag = "Signature: 8a477f597d28d172789f06886806bc55\n# created by cargo\n";
        std::fs::write(target.join("CACHEDIR.TAG"), tag).unwrap();
        let parts = measure_parts(&dir);
        assert!(parts.build.is_some_and(|build| build.used >= 400_000));
        assert!((100_000..400_000).contains(&parts.rest.used));
        assert_eq!(parts.whole().used, measure(&dir).used);
    }

    #[test]
    fn a_worktree_that_holds_another_is_refused() {
        let dir = scratch("nested-trees");
        let plan = session(&dir);
        std::fs::write(plan.repo.join(".git/info/exclude"), "inner\n").unwrap();
        let inner = plan.path.join("inner");
        run(
            &plan.repo,
            &["worktree", "add", "-q", "-b", "in", inner.to_str().unwrap()],
        );
        std::fs::write(inner.join("unsaved.txt"), "mine\n").unwrap();
        assert_eq!(take(&plan), Err(Reason::Holds(inner.clone())));
        assert!(inner.join("unsaved.txt").is_file());
    }

    #[test]
    fn ignored_files_that_look_like_the_person_s_are_named_before_they_go() {
        let dir = scratch("ignored");
        let plan = session(&dir);
        let rules = ".env*\ntarget/\nnode_modules/\nnotes/\n*.log\n";
        std::fs::write(plan.repo.join(".git/info/exclude"), rules).unwrap();
        for file in [
            ".env",
            "web/.env.local",
            "web/node_modules/x/.env",
            "target/debug/app",
            "notes/plan.md",
            "run.log",
        ] {
            let file = plan.path.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x\n").unwrap();
        }
        std::fs::write(plan.path.join("web/page.txt"), "page\n").unwrap();
        run(&plan.path, &["add", "web/page.txt"]);
        run(&plan.path, &["commit", "-q", "-m", "page"]);
        run(&plan.path, &["push", "-q", "origin", "feat/t"]);
        let mut shown = preview(&plan.repo, &plan.path, &[]).unwrap();
        assert_eq!(shown.ignored.own, [".env", "web/.env.local", "notes/"]);
        assert_eq!(
            shown.ignored.build,
            ["run.log", "target/", "web/node_modules/"]
        );
        // One that came after the person looked has not been named yet.
        shown.ignored.own.retain(|name| name != ".env");
        assert_eq!(remove(&plan.repo, &shown, &[]), Err(Reason::Changed));
        assert!(plan.path.join(".env").is_file());
        assert_eq!(take(&plan), Ok(()));
    }

    #[test]
    fn a_worktree_that_moved_on_since_the_look_is_left_alone() {
        let dir = scratch("moved-on");
        let plan = session(&dir);
        let shown = preview(&plan.repo, &plan.path, &[]).unwrap();
        commit(&plan.path, "b.txt");
        run(&plan.path, &["push", "-q", "origin", "feat/t"]);
        assert_eq!(remove(&plan.repo, &shown, &[]), Err(Reason::Changed));
        assert!(plan.path.join("b.txt").is_file());
    }

    #[test]
    fn a_branch_is_deleted_only_when_git_agrees_and_never_the_project_s_own() {
        let dir = scratch("branch");
        let plan = session(&dir);
        commit(&plan.path, "b.txt");
        // Still checked out, and its commit is nowhere else.
        let kept = delete_branch(&plan.repo, "feat/t").unwrap_err();
        assert!(kept.contains("on no other branch and no remote"), "{kept}");
        // Pushed, but not merged: `-d` refuses, and so does the app.
        run(&plan.path, &["push", "-q", "origin", "feat/t"]);
        take(&plan).unwrap();
        let kept = delete_branch(&plan.repo, "feat/t").unwrap_err();
        assert!(kept.contains("not merged"), "{kept}");
        assert!(!kept.contains("-D"), "{kept}");
        assert_eq!(branches(&plan), "feat/t\ntrunk");
        run(&plan.repo, &["merge", "-q", "feat/t"]);
        delete_branch(&plan.repo, "feat/t").unwrap();
        assert_eq!(branches(&plan), "trunk");
        assert!(!may_offer_branch(&plan.repo, "trunk"));
        assert!(delete_branch(&plan.repo, "trunk").is_err());
    }

    #[test]
    fn the_list_says_what_each_folder_holds() {
        let dir = scratch("rows");
        let plan = session(&dir);
        commit(&plan.path, "b.txt");
        std::fs::write(plan.path.join("new.txt"), "new\n").unwrap();
        let found = rows(&plan.path).unwrap();
        assert!(found[0].main && !found[1].main);
        let state = found[1].state.as_ref().unwrap();
        assert_eq!((state.unsaved(), state.unmerged), (1, Some(1)));
        assert_eq!(state.base.as_deref(), Some("origin/trunk"));
        assert!(state.changed.is_some());
        std::fs::remove_dir_all(&plan.path).unwrap();
        let found = rows(&plan.repo).unwrap();
        assert!(found[1].state.as_ref().unwrap_err().contains("is gone"));
    }

    #[test]
    fn a_folder_is_measured_with_each_file_counted_once() {
        let dir = scratch("size");
        let folder = dir.join("tree");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        let outside = measure(&folder).used;
        std::fs::write(folder.join("sub/one"), vec![1; 200_000]).unwrap();
        let one = measure(&folder);
        assert!(one.used >= outside + 200_000 && one.freed == one.used);
        // A second name for the same file takes no more room.
        std::fs::hard_link(folder.join("sub/one"), folder.join("two")).unwrap();
        assert_eq!(measure(&folder).used, one.used);
        assert_eq!(measure(&folder).freed, one.freed);
        // A file that is also outside gives nothing back.
        std::fs::hard_link(folder.join("two"), dir.join("store")).unwrap();
        let shared = measure(&folder);
        assert_eq!(shared.used, one.used);
        assert!(shared.freed + 200_000 <= one.freed);
        assert!(measure(&dir.join("none")).partial);
    }

    #[test]
    fn an_amount_of_disk_is_written_as_the_finder_writes_it() {
        assert_eq!(space_words(0), "0 bytes");
        assert_eq!(space_words(4_096), "4 KB");
        assert_eq!(space_words(1_250_000), "1.2 MB");
        assert_eq!(space_words(4_100_000_000), "4.1 GB");
        assert_eq!(space_words(23_400_000_000), "23 GB");
    }
}
