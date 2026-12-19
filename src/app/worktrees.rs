//! The worktrees of one project: what each holds, what it takes on disk, and
//! the two things that can be done about it, removing one and clearing its
//! build output. The first click only looks. The second does it, after the
//! same checks again. Nothing here acts on a timer or at a start.
//! `crate::shell::worktree::removal` has the rules.

pub(super) mod scene;
mod view;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;

use crate::shell::layout::{PaneKind, PaneSpec, TabSpec, Tree};
use crate::shell::projects::name_of;
use crate::shell::worktree::build::{self, Output};
use crate::shell::worktree::removal::{self, InUse, Parts, Preview, Reason, Row, space_words};
use crate::shell::{ledger, worktree};

use super::{App, Body, Message};

#[derive(Debug, Clone)]
pub enum WorktreesMessage {
    Refresh,
    /// What git says, for the reading with this number.
    Loaded(u64, Arc<Result<Vec<Row>, String>>),
    Measured(u64, PathBuf, Parts),
    /// Look at what removing this worktree would take with it.
    AskRemove(PathBuf),
    /// Look at what clearing this worktree's build output would delete.
    AskClear(PathBuf),
    Looked(Arc<Look>),
    /// Yes to what is on show for this worktree.
    Confirm(PathBuf),
    Cancel,
    Done(Arc<(Plan, Result<(), Reason>)>),
    DeleteBranch(String),
    KeepBranch,
    BranchDone(Arc<(String, Result<(), String>)>),
}

/// What a second click would do, as the person is shown it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Remove(Preview, Parts),
    Clear(Output),
}

impl Plan {
    fn path(&self) -> &Path {
        match self {
            Plan::Remove(preview, _) => &preview.path,
            Plan::Clear(output) => &output.worktree,
        }
    }

    fn freed(&self) -> u64 {
        match self {
            Plan::Remove(_, parts) => parts.whole().freed,
            Plan::Clear(output) => output.size.freed,
        }
    }
}

/// What a look at one worktree found.
#[derive(Debug, Clone)]
pub struct Look {
    path: PathBuf,
    found: Result<Plan, Reason>,
}

/// Where the one thing being done is.
#[derive(Debug, Clone, Default)]
enum Stage {
    #[default]
    Nothing,
    Looking(PathBuf),
    Asking(Plan),
    Refused(PathBuf, String),
    Working(Plan),
}

/// How the last thing went, over the list until something else is done.
#[derive(Debug, Clone, Default)]
struct Outcome {
    words: String,
    failed: bool,
    /// The branch of a removed worktree, which is still there to delete.
    branch: Option<String>,
}

pub struct WorktreesPane {
    /// The repository's first checkout.
    pub folder: PathBuf,
    rows: Vec<Row>,
    error: Option<String>,
    loading: bool,
    /// The number of the reading on show or under way.
    turn: u64,
    sizes: HashMap<PathBuf, Parts>,
    stage: Stage,
    outcome: Option<Outcome>,
}

/// The time now. `KRANG_NOW` fixes it for a picture.
fn now() -> u64 {
    let set = std::env::var(super::dashboard::ENV_NOW).ok();
    set.and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(ledger::now_seconds)
}

/// Does slow work off the window's thread. None when it stopped halfway.
fn away<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    then: impl Fn(Option<T>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move { tokio::task::spawn_blocking(work).await.ok() },
        then,
    )
}

const STOPPED: &str = "The work stopped before it was done.";

impl WorktreesPane {
    pub fn new(id: u64, folder: PathBuf) -> (Self, Task<Message>) {
        let mut pane = Self {
            folder,
            rows: Vec::new(),
            error: None,
            loading: false,
            turn: 0,
            sizes: HashMap::new(),
            stage: Stage::Nothing,
            outcome: None,
        };
        let load = pane.load(id);
        (pane, load)
    }

    fn load(&mut self, id: u64) -> Task<Message> {
        self.loading = true;
        self.turn += 1;
        let (turn, folder) = (self.turn, self.folder.clone());
        away(
            move || removal::rows(&folder),
            move |rows| {
                let rows = rows.unwrap_or_else(|| Err(String::from(STOPPED)));
                Message::Worktrees(id, WorktreesMessage::Loaded(turn, Arc::new(rows)))
            },
        )
    }

    /// Measures the worktree after `last`, one at a time, so that a list of
    /// big folders does not read the disk from every side at once.
    fn measure_after(&self, id: u64, last: Option<&Path>) -> Task<Message> {
        let at = last.and_then(|last| self.rows.iter().position(|row| row.entry.path == last));
        let rest = self.rows.iter().skip(at.map_or(0, |at| at + 1));
        let mut there = rest.filter(|row| !row.entry.prunable);
        let Some(next) = there.next().map(|row| row.entry.path.clone()) else {
            return Task::none();
        };
        let (turn, path) = (self.turn, next.clone());
        away(
            move || removal::measure_parts(&path),
            move |parts| {
                let parts = parts.unwrap_or_default();
                let measured = WorktreesMessage::Measured(turn, next.clone(), parts);
                Message::Worktrees(id, measured)
            },
        )
    }

    fn lists(&self, path: &Path) -> bool {
        self.rows.iter().any(|row| row.entry.path == path)
    }

    fn busy(&self) -> bool {
        matches!(self.stage, Stage::Looking(_) | Stage::Working(_))
    }

    fn look(
        &mut self,
        id: u64,
        path: PathBuf,
        look: impl FnOnce(&Path) -> Result<Plan, Reason> + Send + 'static,
    ) -> Task<Message> {
        if self.busy() || !self.lists(&path) {
            return Task::none();
        }
        self.outcome = None;
        self.stage = Stage::Looking(path.clone());
        let at = path.clone();
        away(
            move || look(&at),
            move |found| {
                let found = found.unwrap_or_else(|| Err(Reason::Git(String::from(STOPPED))));
                let path = path.clone();
                let looked = WorktreesMessage::Looked(Arc::new(Look { path, found }));
                Message::Worktrees(id, looked)
            },
        )
    }

    /// `in_use` is the folders that panes of this window work in now.
    pub fn update(
        &mut self,
        id: u64,
        message: WorktreesMessage,
        in_use: Vec<InUse>,
    ) -> Task<Message> {
        let folder = self.folder.clone();
        match message {
            WorktreesMessage::Refresh if !self.busy() => {
                self.stage = Stage::Nothing;
                self.outcome = None;
                self.sizes.clear();
                return self.load(id);
            }
            WorktreesMessage::Loaded(turn, rows) if turn == self.turn => {
                self.loading = false;
                match &*rows {
                    Ok(rows) => {
                        self.rows = rows.clone();
                        self.error = None;
                        return self.measure_after(id, None);
                    }
                    Err(error) => self.error = Some(error.clone()),
                }
            }
            WorktreesMessage::Measured(turn, path, parts) if turn == self.turn => {
                let next = self.measure_after(id, Some(&path));
                self.sizes.insert(path, parts);
                return next;
            }
            WorktreesMessage::AskRemove(path) => {
                let known = self.sizes.get(&path).copied();
                return self.look(id, path, move |path| {
                    let preview = removal::preview(&folder, path, &in_use)?;
                    let parts = known.unwrap_or_else(|| removal::measure_parts(path));
                    Ok(Plan::Remove(preview, parts))
                });
            }
            WorktreesMessage::AskClear(path) => {
                return self.look(id, path, move |path| {
                    build::look(&folder, path).map(Plan::Clear)
                });
            }
            WorktreesMessage::Looked(look) => {
                // Only the look that is waited for may put a question up.
                if !matches!(&self.stage, Stage::Looking(path) if *path == look.path) {
                    return Task::none();
                }
                self.stage = match &look.found {
                    Ok(plan) => Stage::Asking(plan.clone()),
                    Err(why) => Stage::Refused(look.path.clone(), untouched(why)),
                };
            }
            WorktreesMessage::Confirm(path) => {
                let Stage::Asking(plan) = &self.stage else {
                    return Task::none();
                };
                if plan.path() != path {
                    return Task::none();
                }
                let plan = plan.clone();
                self.stage = Stage::Working(plan.clone());
                let act = plan.clone();
                return away(
                    move || match &act {
                        Plan::Remove(preview, _) => removal::remove(&folder, preview, &in_use),
                        Plan::Clear(output) => build::clear(&folder, output),
                    },
                    move |done| {
                        let done = done.unwrap_or_else(|| Err(Reason::Git(String::from(STOPPED))));
                        let done = WorktreesMessage::Done(Arc::new((plan.clone(), done)));
                        Message::Worktrees(id, done)
                    },
                );
            }
            WorktreesMessage::Cancel if !self.busy() => self.stage = Stage::Nothing,
            WorktreesMessage::Done(done) => {
                let (plan, result) = &*done;
                self.sizes.remove(plan.path());
                self.stage = match result {
                    Ok(()) => Stage::Nothing,
                    // Git or the disk stopped it on the way.
                    Err(Reason::Git(said)) => {
                        Stage::Refused(plan.path().to_path_buf(), said.clone())
                    }
                    Err(why) => Stage::Refused(plan.path().to_path_buf(), untouched(why)),
                };
                if result.is_ok() {
                    self.outcome = Some(told(&self.folder, plan));
                }
                return self.load(id);
            }
            WorktreesMessage::KeepBranch => self.outcome = None,
            WorktreesMessage::DeleteBranch(branch) => {
                // Only the one on offer, and only once.
                let offered = self.outcome.as_mut().and_then(|said| said.branch.take());
                if offered.as_ref() != Some(&branch) {
                    return Task::none();
                }
                let name = branch.clone();
                return away(
                    move || worktree::removal::delete_branch(&folder, &name),
                    move |done| {
                        let done = done.unwrap_or_else(|| Err(String::from(STOPPED)));
                        let done = WorktreesMessage::BranchDone(Arc::new((branch.clone(), done)));
                        Message::Worktrees(id, done)
                    },
                );
            }
            WorktreesMessage::BranchDone(done) => {
                let (branch, result) = &*done;
                self.outcome = Some(match result {
                    Ok(()) => Outcome {
                        words: format!("Deleted the branch {branch}."),
                        ..Outcome::default()
                    },
                    Err(why) => Outcome {
                        words: why.clone(),
                        failed: true,
                        branch: None,
                    },
                });
            }
            _ => {}
        }
        Task::none()
    }

    pub fn context(&self) -> String {
        name_of(&self.folder.to_string_lossy())
    }

    pub fn status_note(&self) -> String {
        match (&self.error, self.loading) {
            (_, true) => String::from("Reading"),
            (Some(_), _) => String::from("Failed"),
            _ => match self.rows.len().saturating_sub(1) {
                1 => String::from("1 worktree"),
                count => format!("{count} worktrees"),
            },
        }
    }

    /// The list is read, with or without the sizes.
    #[cfg(test)]
    pub fn loaded(&self) -> bool {
        !self.loading && !self.rows.is_empty()
    }

    /// Everything that is read and measured is on show.
    pub fn settled(&self) -> bool {
        let measured = |row: &Row| self.sizes.contains_key(&row.entry.path) || row.entry.prunable;
        !self.loading && !self.rows.is_empty() && !self.busy() && self.rows.iter().all(measured)
    }
}

fn untouched(why: &Reason) -> String {
    format!("Nothing was removed. {why}")
}

/// What is said after a removal or a clearing that went through.
fn told(folder: &Path, plan: &Plan) -> Outcome {
    let back = space_words(plan.freed());
    let path = crate::style::tilde(plan.path());
    match plan {
        Plan::Clear(_) => Outcome {
            words: format!("Cleared the build output in {path}. About {back} came back."),
            ..Outcome::default()
        },
        Plan::Remove(preview, _) => {
            let kept = match &preview.branch {
                Some(branch) => format!(" The branch {branch} is still there."),
                None => String::new(),
            };
            let offer = |branch: &String| removal::may_offer_branch(folder, branch);
            Outcome {
                words: format!("Removed {path}. About {back} came back.{kept}"),
                failed: false,
                branch: preview.branch.clone().filter(offer),
            }
        }
    }
}

impl App {
    /// The folders that panes of this window work in. A files pane only
    /// looks, so it does not count.
    pub(super) fn in_use(&self) -> Vec<InUse> {
        let used = |(id, pane): (&u64, &super::Pane)| {
            let what = match &pane.body {
                Body::Chat(_) => "chat",
                Body::Terminal(_) => "terminal",
                Body::Editor(_) => "editor",
                Body::Preview(_) => "preview",
                _ => return None,
            };
            let folder = self.pane_directory(*id)?;
            // Git lists a worktree by its real path.
            let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
            Some(InUse { folder, what })
        };
        let mut found: Vec<InUse> = self.panes.iter().filter_map(used).collect();
        found.sort_by_key(|used| used.what);
        found
    }

    pub(super) fn worktrees(&mut self, id: u64, message: WorktreesMessage) -> iced::Task<Message> {
        let in_use = self.in_use();
        match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Worktrees(pane)) => pane.update(id, message, in_use),
            _ => Task::none(),
        }
    }

    /// Shows the worktrees of the project a pane works in, or of the project
    /// on show: the pane that lists them already, or a tab of its own.
    pub(super) fn show_worktrees(&mut self, from: Option<u64>) -> Task<Message> {
        let tab = self.tab().project.as_deref().map(PathBuf::from);
        let folder = match from {
            Some(id) => self.pane_directory(id),
            None => tab.or_else(|| self.pane_directory(self.focused_id()?)),
        };
        let Some(folder) = folder else {
            return self.say(String::from("Open a project first to see its worktrees"));
        };
        let Some(repo) = worktree::checkout(&folder)
            .and_then(|checkout| worktree::main_checkout(&checkout.top).ok())
        else {
            return self.say(format!(
                "{} is not in a git repository, so it has no worktrees",
                crate::style::tilde(&folder)
            ));
        };
        let open = self.panes.iter().find_map(|(id, pane)| match &pane.body {
            Body::Worktrees(pane) if pane.folder == repo => Some(*id),
            _ => None,
        });
        if let Some(id) = open {
            let read = self.worktrees(id, WorktreesMessage::Refresh);
            return Task::batch([read, self.jump_to(id)]);
        }
        let project = self.tab().project.clone();
        self.open_tab(TabSpec {
            title: String::from("Worktrees"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Worktrees {
                    directory: Some(repo.to_string_lossy().into_owned()),
                },
            }),
            focus: Some(0),
            maximized: false,
            project,
        })
    }
}
