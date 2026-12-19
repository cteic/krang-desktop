//! Clearing a worktree's build output: cargo's `target` folder, which is
//! most of what a worktree takes and can be built again. It helps when the
//! worktree itself has to stay. Nothing else is ever cleared.

use std::path::{Path, PathBuf};

use super::programs::{self, Program};
use super::removal::{Reason, Size, measure};
use super::{git, list};

/// The one folder that may be cleared, at the top of a worktree.
const TARGET: &str = "target";

/// The file cargo marks a build folder with.
const TAG: &str = "CACHEDIR.TAG";

/// How every such file begins, whichever tool wrote it.
const SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";

/// Whether `target` in this folder is one that cargo made: a real folder,
/// not a link to one, with cargo's mark in it. Says why when it is not.
pub fn made_by_cargo(worktree: &Path) -> Result<PathBuf, Reason> {
    let target = worktree.join(TARGET);
    let real = |path: &Path| std::fs::symlink_metadata(path).map(|meta| meta.file_type());
    match real(&target) {
        Err(_) => return Err(Reason::NoBuild("There is no target folder to clear.")),
        Ok(kind) if kind.is_symlink() => {
            let why = "Its target is a link to another folder, so it is not cleared.";
            return Err(Reason::NoBuild(why));
        }
        Ok(kind) if !kind.is_dir() => {
            return Err(Reason::NoBuild("Its target is not a folder."));
        }
        Ok(_) => {}
    }
    let tag = target.join(TAG);
    let marked = real(&tag).is_ok_and(|kind| kind.is_file())
        && std::fs::read_to_string(&tag)
            .is_ok_and(|text| text.starts_with(SIGNATURE) && text.contains("cargo"));
    match marked {
        true => Ok(target),
        false => Err(Reason::NoBuild(
            "Its target folder has no mark from cargo, so it may not be build output.",
        )),
    }
}

/// What clearing would delete, shown before it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub worktree: PathBuf,
    pub target: PathBuf,
    pub size: Size,
}

type Probe<'a> = &'a dyn Fn(&Path) -> Result<Option<Program>, String>;

/// Looks at one worktree's build output, or says why it may not go.
pub fn look(project_dir: &Path, worktree: &Path) -> Result<Output, Reason> {
    let target = may_clear(project_dir, worktree, &programs::inside)?;
    Ok(Output {
        worktree: worktree.to_path_buf(),
        size: measure(&target),
        target,
    })
}

fn may_clear(project_dir: &Path, worktree: &Path, programs: Probe) -> Result<PathBuf, Reason> {
    let entries = list(project_dir).map_err(Reason::Git)?;
    if !entries.iter().any(|entry| entry.path == worktree) {
        return Err(Reason::NotListed);
    }
    let target = made_by_cargo(worktree)?;
    if let Some(held) = entries.iter().find(|entry| entry.path.starts_with(&target)) {
        return Err(Reason::Holds(held.path.clone()));
    }
    // A Mac's disk takes `Target` for the same folder.
    let tracked = git(worktree, &["ls-files", "-z", "--", ":(top,icase)target"]);
    let tracked = tracked.map_err(Reason::Git)?;
    let count = tracked.split('\0').filter(|name| !name.is_empty()).count();
    if count > 0 {
        return Err(Reason::TrackedBuild(count));
    }
    match programs(worktree) {
        Ok(None) => Ok(target),
        Ok(Some(program)) => Err(Reason::Running(program)),
        Err(error) => Err(Reason::Unchecked(error)),
    }
}

/// Deletes the build output the person was shown, after the same checks
/// again. The mark goes last, so a clearing that stops halfway can be
/// carried on.
pub fn clear(project_dir: &Path, shown: &Output) -> Result<(), Reason> {
    clear_when(project_dir, shown, &programs::inside)
}

fn clear_when(project_dir: &Path, shown: &Output, programs: Probe) -> Result<(), Reason> {
    let target = may_clear(project_dir, &shown.worktree, programs)?;
    let emptied = || -> std::io::Result<()> {
        for entry in std::fs::read_dir(&target)? {
            let entry = entry?;
            // Not through a link: a link in it goes, what it names stays.
            match entry.file_type()?.is_dir() {
                true => std::fs::remove_dir_all(entry.path())?,
                false if entry.file_name() == TAG => {}
                false => std::fs::remove_file(entry.path())?,
            }
        }
        std::fs::remove_dir_all(&target)
    };
    emptied().map_err(|error| {
        Reason::Git(format!(
            "{} was not fully cleared: {error}",
            target.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::super::programs::tests::running_from;
    use super::super::tests::{run, scratch, session};
    use super::super::{Plan, programs::Use};
    use super::*;

    fn quiet(_: &Path) -> Result<Option<Program>, String> {
        Ok(None)
    }

    /// A `target` as cargo leaves one, with a file of some size in it.
    fn built(worktree: &Path) -> PathBuf {
        let target = worktree.join(TARGET);
        std::fs::create_dir_all(target.join("debug")).unwrap();
        let tag = format!("{SIGNATURE}\n# This file is a cache directory tag created by cargo.\n");
        std::fs::write(target.join(TAG), tag).unwrap();
        std::fs::write(target.join("debug/app"), vec![1; 200_000]).unwrap();
        target
    }

    fn refused(plan: &Plan) -> Reason {
        may_clear(&plan.repo, &plan.path, &quiet).unwrap_err()
    }

    #[test]
    fn build_output_is_cleared_and_everything_else_is_left() {
        let dir = scratch("clear");
        let plan = session(&dir);
        let target = built(&plan.path);
        let keep = plan.path.join("node_modules/x.js");
        std::fs::create_dir_all(keep.parent().unwrap()).unwrap();
        std::fs::write(&keep, "x\n").unwrap();
        std::fs::write(plan.path.join("a.txt"), "unsaved\n").unwrap();
        // A link inside goes. What it names stays.
        std::os::unix::fs::symlink(plan.path.join("node_modules"), target.join("deps")).unwrap();
        let shown = look(&plan.repo, &plan.path).unwrap();
        assert!(shown.size.freed >= 200_000);
        assert_eq!(clear(&plan.repo, &shown), Ok(()));
        assert!(!target.exists());
        assert!(keep.is_file());
        let unsaved = std::fs::read_to_string(plan.path.join("a.txt"));
        assert_eq!(unsaved.unwrap(), "unsaved\n");
    }

    #[test]
    fn a_linked_target_is_refused() {
        let dir = scratch("clear-link");
        let plan = session(&dir);
        let other = dir.join("shared");
        std::fs::create_dir_all(&other).unwrap();
        let real = built(&other);
        std::os::unix::fs::symlink(&real, plan.path.join(TARGET)).unwrap();
        assert!(refused(&plan).to_string().contains("is a link"));
        assert!(real.join("debug/app").is_file());
    }

    #[test]
    fn a_target_without_cargo_s_mark_is_refused() {
        let dir = scratch("clear-tag");
        let plan = session(&dir);
        assert!(refused(&plan).to_string().contains("no target folder"));
        let target = built(&plan.path);
        std::fs::remove_file(target.join(TAG)).unwrap();
        assert!(refused(&plan).to_string().contains("no mark from cargo"));
        std::fs::write(target.join(TAG), "Signature: my own list\n").unwrap();
        assert!(refused(&plan).to_string().contains("no mark from cargo"));
        std::fs::write(target.join(TAG), format!("{SIGNATURE}\n# another tool\n")).unwrap();
        assert!(refused(&plan).to_string().contains("no mark from cargo"));
        assert!(target.join("debug/app").is_file());
    }

    #[test]
    fn a_target_with_tracked_files_is_refused() {
        let dir = scratch("clear-tracked");
        let plan = session(&dir);
        built(&plan.path);
        run(&plan.path, &["add", "-f", "target/debug/app"]);
        assert_eq!(refused(&plan), Reason::TrackedBuild(1));
    }

    #[test]
    fn a_running_program_or_a_failed_check_stops_the_clearing() {
        let dir = scratch("clear-running");
        let plan = session(&dir);
        let target = built(&plan.path);
        let shown = look(&plan.repo, &plan.path).unwrap();
        // It started after the person looked, and works in another folder.
        let running = running_from(&target.join("release/Demo App"));
        match clear(&plan.repo, &shown) {
            Err(Reason::Running(program)) => {
                assert_eq!((program.pid, program.how), (running.id(), Use::RunsFrom));
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        drop(running);
        let fails = |_: &Path| Err(String::from("lsof could not be run"));
        let unchecked = clear_when(&plan.repo, &shown, &fails).unwrap_err();
        assert!(unchecked.to_string().contains("could not be checked"));
        assert!(target.join("debug/app").is_file());
        let stranger = may_clear(&plan.repo, &dir.join("upstream"), &quiet);
        assert_eq!(stranger, Err(Reason::NotListed));
    }
}
