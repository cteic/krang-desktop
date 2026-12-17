//! Taking a local branch to an open pull request, in three steps: commit,
//! push, open. Each step is a page of its own over the queue. The first
//! press on it shows exactly what would happen, and only the page that
//! shows it has the button that does it. No step starts the next one, and
//! no key, agent, `kd` command or timer presses a button here.
//!
//! What each step may do is kept in [`commit`], [`push`] and [`propose`]:
//! this file holds what the person typed and which page is on show.

use std::collections::BTreeSet;
use std::sync::Arc;

use iced::Task;
use iced::widget::text_editor::{Action, Content};

use crate::review::checks::Outcome;
use crate::review::commit::{self, Change, Made};
use crate::review::local::Branch;
use crate::review::post::Failed;
use crate::review::propose;
use crate::review::push;
use crate::review::repo::Repo;
use crate::shell::layout::expand_home;

use super::read::{blocking, gh_program, read_local};
use super::screen::poster;
use super::{Message, ReviewsMessage, ReviewsPane};

/// The most files that are listed to choose from.
pub const MAX_FILES: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Commit,
    Push,
    Open,
}

/// What a step would do, exactly.
#[derive(Debug, Clone)]
pub enum Shown {
    Commit(commit::Preview),
    Push(push::Preview),
    Open(propose::Preview),
}

/// What a step did.
#[derive(Debug, Clone)]
pub enum Done {
    Commit(Made),
    /// The branch, its repository, and how many commits went.
    Push(String, String, usize),
    /// The address of the new pull request.
    Open(String),
}

/// Why a step did nothing, or may have done it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stopped {
    pub why: String,
    /// What git, a hook or the remote printed.
    pub printed: Option<String>,
}

impl From<String> for Stopped {
    fn from(why: String) -> Self {
        Self { why, printed: None }
    }
}

#[derive(Debug, Clone)]
pub enum ShipMessage {
    /// The paths with work that is not committed.
    Files(Arc<Result<Vec<Change>, String>>),
    Tick(String, bool),
    Typed(Action),
    Title(String),
    Base(String),
    Draft(bool),
    /// The first press: show what would happen.
    Look,
    Looked(Arc<Result<Shown, String>>),
    /// The second press: do what is shown.
    Send,
    Sent(Arc<Result<Done, Stopped>>),
    /// Back to what was typed.
    Edit,
    Close,
}

#[derive(Default)]
pub enum Stage {
    #[default]
    Writing,
    /// Git or GitHub is asked how things stand. Nothing is written.
    Looking,
    Shown(Box<Shown>),
    Sending,
    Done(Done),
}

/// One step on one branch, over the queue.
pub struct Ship {
    /// Told apart from every other page this pane has shown.
    pub serial: u64,
    pub step: Step,
    pub project: String,
    pub branch: Branch,
    pub repo: Option<Repo>,
    /// The checks before a pull request, as the open row has them.
    pub checks: Vec<Outcome>,
    /// None until git has said which paths are not committed.
    pub files: Option<Vec<Change>>,
    /// Paths past [`MAX_FILES`], which are neither listed nor committed.
    pub hidden: usize,
    pub ticked: BTreeSet<String>,
    /// The commit's message, or the pull request's text.
    pub words: Content,
    pub title: String,
    pub base: String,
    pub draft: bool,
    pub stage: Stage,
    pub stopped: Option<Stopped>,
}

/// Why the step is not offered for a branch, when it is not.
pub fn barred(step: Step, branch: &Branch, repo: Option<&Repo>) -> Option<String> {
    let outside = || !repo.is_some_and(Repo::allowed);
    match step {
        Step::Commit if branch.worktree.is_none() => Some(String::from(
            "To commit, check the branch out in a worktree.",
        )),
        Step::Commit if branch.dirty == Some(0) => {
            Some(String::from("To commit: nothing here is unsaved."))
        }
        Step::Commit => None,
        _ if outside() => Some(String::from(
            "The repository is outside your two namespaces, so nothing is pushed or opened.",
        )),
        Step::Push => push::protected(&branch.name, None),
        Step::Open if branch.ahead == 0 => Some(String::from(
            "To open a pull request, commit something first.",
        )),
        Step::Open => None,
    }
}

/// The self-test reads and draws the real window. It may show every page,
/// and it never commits or pushes.
fn staged() -> bool {
    std::env::var_os("KRANG_SELFTEST").is_some_and(|value| !value.is_empty())
}

impl Ship {
    fn folder(&self) -> std::path::PathBuf {
        expand_home(self.branch.folder(&self.project))
    }

    fn commit(&self) -> commit::Draft {
        commit::Draft {
            folder: self.folder(),
            branch: self.branch.name.clone(),
            message: self.words.text(),
            paths: self.ticked.iter().cloned().collect(),
        }
    }

    fn push(&self) -> Option<push::Draft> {
        Some(push::Draft {
            folder: self.folder(),
            repo: self.repo.clone()?,
            branch: self.branch.name.clone(),
        })
    }

    fn open(&self) -> Option<propose::Draft> {
        Some(propose::Draft {
            folder: self.folder(),
            repo: self.repo.clone()?,
            branch: self.branch.name.clone(),
            base: self.base.clone(),
            title: self.title.clone(),
            body: self.words.text(),
            draft: self.draft,
        })
    }

    /// Takes the files git listed. A path that was ticked stays ticked and
    /// one that was not stays so; the first time, each says for itself.
    fn list(&mut self, mut found: Vec<Change>) {
        self.hidden = found.len().saturating_sub(MAX_FILES);
        found.truncate(MAX_FILES);
        let before = self.files.take();
        let ticked = found.iter().filter(|change| match &before {
            Some(_) => change.barred.is_none() && self.ticked.contains(&change.path),
            None => change.ticked(),
        });
        self.ticked = ticked.map(|change| change.path.clone()).collect();
        self.files = Some(found);
    }

    /// The task that shows what the step would do.
    fn look(&self) -> Task<Result<Shown, String>> {
        let (_, path) = gh_program();
        match self.step {
            Step::Commit => {
                let draft = self.commit();
                let look = move || commit::look(draft).map(Shown::Commit);
                Task::future(blocking(look, Err))
            }
            Step::Push => {
                let draft = self.push();
                Task::future(async move {
                    let draft = draft.ok_or("the project has no repository on GitHub")?;
                    push::look(&path, draft).await.map(Shown::Push)
                })
            }
            Step::Open => {
                let draft = self.open();
                Task::future(async move {
                    let draft = draft.ok_or("the project has no repository on GitHub")?;
                    let (program, path) = poster()?;
                    propose::look(&program, &path, draft).await.map(Shown::Open)
                })
            }
        }
    }
}

/// Does what was shown, once.
async fn send(shown: Shown) -> Result<Done, Stopped> {
    let printed = |why: &str, printed| Stopped {
        why: String::from(why),
        printed: Some(printed),
    };
    let (_, path) = gh_program();
    match shown {
        Shown::Commit(_) | Shown::Push(_) if staged() => {
            Err(String::from("A self-test never commits or pushes.").into())
        }
        Shown::Commit(preview) => match commit::send(&path, &preview).await {
            Ok(made) => Ok(Done::Commit(made)),
            Err(commit::Failed::Refused(why)) => Err(format!("Not committed. {why}").into()),
            Err(commit::Failed::Said(said)) => Err(printed(
                "Not committed. Your message is kept. This is what git and its hooks printed:",
                said,
            )),
        },
        Shown::Push(preview) => match push::send(&path, &preview).await {
            Ok(()) => Ok(Done::Push(
                preview.branch().to_string(),
                preview.repo().slug(),
                preview.commits().len(),
            )),
            Err(push::Failed::Refused(why)) => Err(format!("Not pushed. {why}").into()),
            Err(push::Failed::Said(said)) => Err(printed(
                "The push failed. This is what git, its hooks and origin printed:",
                said,
            )),
        },
        Shown::Open(preview) => {
            let (program, path) = poster()?;
            match propose::send(&program, &path, &preview).await {
                Ok(url) => Ok(Done::Open(url)),
                Err(Failed::Not(why)) => Err(format!("Not opened. {why}").into()),
                Err(Failed::Unknown(why)) => Err(format!(
                    "It may have been opened: {why}. Look at the repository on GitHub before you press again."
                )
                .into()),
            }
        }
    }
}

/// What to say about a step that ended after its pane was closed.
pub fn late(message: &ShipMessage) -> Option<String> {
    let ShipMessage::Sent(sent) = message else {
        return None;
    };
    Some(match &**sent {
        Ok(Done::Commit(made)) => format!("Committed: {}", made.subject),
        Ok(Done::Push(branch, to, _)) => format!("Pushed {branch} to {to}"),
        Ok(Done::Open(url)) => format!("Opened {url}"),
        Err(stopped) => stopped.why.clone(),
    })
}

impl ReviewsPane {
    /// Opens a step's page for the open branch. The push has nothing to
    /// type, so its page asks at once what would go.
    pub(super) fn begin(&mut self, id: u64, step: Step) -> Task<Message> {
        let Some((project, branch)) = self.branch() else {
            return Task::none();
        };
        if barred(step, branch, project.repo()).is_some() {
            return Task::none();
        }
        let detail = self.detail.as_ref().and_then(|detail| detail.as_ref().ok());
        let subjects: Vec<&str> = detail
            .map(|detail| detail.commits.iter().rev())
            .into_iter()
            .flatten()
            .map(|commit| commit.subject.as_str())
            .collect();
        let base = branch.base.strip_prefix("origin/").unwrap_or(&branch.base);
        let opens = step == Step::Open;
        // The title and the text start from the commits: the first one's
        // subject, and all of them when there are more.
        let list: Vec<String> = subjects.iter().map(|it| format!("- {it}")).collect();
        let words = match opens && subjects.len() > 1 {
            true => Content::with_text(&list.join("\n")),
            false => Content::new(),
        };
        let mut ship = Ship {
            serial: self.screens + 1,
            step,
            project: project.folder.clone(),
            branch: branch.clone(),
            repo: project.repo().cloned(),
            checks: detail.map_or_else(Vec::new, |detail| detail.checks.clone()),
            files: None,
            hidden: 0,
            ticked: BTreeSet::new(),
            words,
            title: subjects
                .first()
                .filter(|_| opens)
                .map_or_else(String::new, |it| it.to_string()),
            base: if base == branch.name {
                String::new()
            } else {
                base.to_string()
            },
            draft: true,
            stage: Stage::Writing,
            stopped: None,
        };
        self.screens += 1;
        let task = match step {
            Step::Commit => self.files(id, &ship),
            Step::Push => self.look(id, &mut ship),
            Step::Open => Task::none(),
        };
        self.ship = Some(Box::new(ship));
        task
    }

    fn files(&self, id: u64, ship: &Ship) -> Task<Message> {
        let (serial, folder) = (ship.serial, ship.folder());
        let read = move || commit::changes(&folder);
        Task::perform(blocking(read, Err), move |files| {
            wrap(id, serial, ShipMessage::Files(Arc::new(files)))
        })
    }

    fn look(&self, id: u64, ship: &mut Ship) -> Task<Message> {
        ship.stopped = None;
        if let (Some(kept), true) = (&self.kept_here, ship.step != Step::Commit) {
            ship.stopped = Some(kept.clone().into());
            ship.stage = Stage::Writing;
            return Task::none();
        }
        ship.stage = Stage::Looking;
        let serial = ship.serial;
        ship.look()
            .map(move |shown| wrap(id, serial, ShipMessage::Looked(Arc::new(shown))))
    }

    /// Passes a message on to the page, unless another one is on show.
    pub(super) fn ship(
        &mut self,
        id: u64,
        serial: u64,
        message: ShipMessage,
        folders: Vec<String>,
    ) -> Task<Message> {
        let Some(mut ship) = self.ship.take_if(|ship| ship.serial == serial) else {
            return Task::none();
        };
        let mut task = Task::none();
        match (message, &mut ship.stage) {
            (ShipMessage::Files(files), _) => match &*files {
                Ok(files) => ship.list(files.clone()),
                Err(error) => {
                    ship.stopped = Some(format!("git did not answer: {error}").into());
                }
            },
            (ShipMessage::Tick(path, true), Stage::Writing) => {
                ship.ticked.insert(path);
            }
            (ShipMessage::Tick(path, false), Stage::Writing) => {
                ship.ticked.remove(&path);
            }
            (ShipMessage::Typed(action), Stage::Writing) => ship.words.perform(action),
            (ShipMessage::Title(title), Stage::Writing) => ship.title = title,
            (ShipMessage::Base(base), Stage::Writing) => ship.base = base,
            (ShipMessage::Draft(draft), Stage::Writing) => ship.draft = draft,
            (ShipMessage::Look, Stage::Writing) => task = self.look(id, &mut ship),
            (ShipMessage::Looked(looked), Stage::Looking) => match &*looked {
                Ok(shown) => ship.stage = Stage::Shown(Box::new(shown.clone())),
                Err(error) => {
                    ship.stopped = Some(error.clone().into());
                    ship.stage = Stage::Writing;
                    if ship.step == Step::Commit {
                        task = self.files(id, &ship);
                    }
                }
            },
            (ShipMessage::Send, Stage::Shown(shown)) => {
                let shown = (**shown).clone();
                match &self.kept_here {
                    Some(kept) if ship.step != Step::Commit => {
                        ship.stopped = Some(kept.clone().into());
                        ship.stage = Stage::Writing;
                    }
                    _ => {
                        // The page has no button from here on, so what was
                        // shown is done once.
                        ship.stage = Stage::Sending;
                        task = Task::perform(send(shown), move |sent| {
                            wrap(id, serial, ShipMessage::Sent(Arc::new(sent)))
                        });
                    }
                }
            }
            (ShipMessage::Sent(sent), Stage::Sending) => match &*sent {
                Ok(done) => {
                    ship.stage = Stage::Done(done.clone());
                    // The queue behind the page is out of date now.
                    self.loading = true;
                    task = read_local(id, folders);
                }
                Err(stopped) => {
                    ship.stopped = Some(stopped.clone());
                    ship.stage = Stage::Writing;
                    // A hook may have changed files before it failed.
                    if ship.step == Step::Commit {
                        task = self.files(id, &ship);
                    }
                }
            },
            (ShipMessage::Edit, Stage::Shown(_)) => ship.stage = Stage::Writing,
            // What is on its way is waited for.
            (ShipMessage::Close, stage) if !matches!(stage, Stage::Sending) => return task,
            _ => {}
        }
        self.ship = Some(ship);
        task
    }

    /// The folder of the branch whose step is on show, or of the open one.
    pub(super) fn ship_folder(&self) -> Option<std::path::PathBuf> {
        match &self.ship {
            Some(ship) => Some(ship.folder()),
            None => self
                .branch()
                .map(|(project, branch)| expand_home(branch.folder(&project.folder))),
        }
    }

    /// Reads an open branch again when it is not what it was.
    pub(super) fn reread(&self, id: u64, before: Option<Branch>) -> Task<Message> {
        match self.branch() {
            Some((project, branch)) if before.is_some_and(|before| before != *branch) => {
                super::read::read_detail(
                    id,
                    self.state.clone(),
                    project.folder.clone(),
                    branch.clone(),
                )
            }
            _ => Task::none(),
        }
    }
}

pub(super) fn wrap(id: u64, serial: u64, message: ShipMessage) -> Message {
    Message::Reviews(id, ReviewsMessage::Ship(serial, message))
}
