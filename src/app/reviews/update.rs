//! What each message does to a reviews pane, and starting a review.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;

use crate::review::local::{self, Branch};
use crate::review::rabbit::{self, Finding, Stored};
use crate::shell::layout::expand_home;

use super::queue::Progress;
use super::read::{read_detail, read_diff, read_github, read_local, read_usage};
use super::screen::{self, Screen, ScreenMessage, Then};
use super::{Detail, Message, Project, ReviewsMessage, ReviewsPane, Selected, clock};

/// Keeps what a review found. It needs no pane: a review is paid for, so
/// its findings are kept when the pane was closed before it finished.
pub(super) fn keep(
    state: Option<&Path>,
    of: &Selected,
    head: String,
    findings: &[Finding],
) -> Stored {
    let stored = Stored {
        head,
        at: clock(),
        findings: findings.to_vec(),
    };
    if let Selected::Branch(folder, name) = of {
        rabbit::keep(state, folder, name, &stored);
    }
    stored
}

/// Reviews a branch, when its folder still has that branch at that commit.
pub(super) async fn run(
    program: Option<PathBuf>,
    folder: PathBuf,
    branch: Branch,
) -> Result<Vec<Finding>, String> {
    let program = program.ok_or("the coderabbit command was not found")?;
    let (there, base) = (folder.clone(), branch.base.clone());
    let check = move || local::unmoved(&there, &branch.name, &branch.head);
    let checked = tokio::task::spawn_blocking(check).await;
    checked.map_err(|error| error.to_string())??;
    rabbit::review(&program, &folder, &base).await
}

impl ReviewsPane {
    pub fn update(
        &mut self,
        id: u64,
        message: ReviewsMessage,
        folders: Vec<String>,
    ) -> Task<Message> {
        match message {
            ReviewsMessage::Refresh => {
                self.loading = true;
                let outcomes = match self.board.shown {
                    true => self.feedback(id, super::feedback::FeedbackMessage::Refresh),
                    false => Task::none(),
                };
                return Task::batch([read_local(id, folders), outcomes]);
            }
            ReviewsMessage::Local(read) => {
                let open = self.branch().map(|(_, branch)| branch.clone());
                let before = std::mem::take(&mut self.projects);
                let pulls_of = |folder: &str| {
                    before
                        .iter()
                        .find(|old| old.folder == folder)?
                        .pulls
                        .clone()
                };
                self.projects = read
                    .iter()
                    .map(|read| Project {
                        pulls: pulls_of(&read.folder),
                        folder: read.folder.clone(),
                        source: read.source.clone(),
                        branches: read.branches.clone(),
                    })
                    .collect();
                let repos = self
                    .projects
                    .iter()
                    .filter_map(|project| Some((project.folder.clone(), project.repo()?.clone())));
                let pulls = read_github(id, repos.collect());
                return Task::batch([pulls, self.reread(id, open)]);
            }
            ReviewsMessage::Github(read) => {
                self.loading = false;
                self.read = Some(clock());
                for (folder, listing) in read.iter() {
                    if let Some(project) = self
                        .projects
                        .iter_mut()
                        .find(|project| project.folder == *folder)
                    {
                        project.pulls = Some(listing.clone());
                    }
                }
            }
            ReviewsMessage::Filter(filter) => {
                self.filter = filter;
                self.board.shown = false;
            }
            ReviewsMessage::Feedback(message) => return self.feedback(id, message),
            ReviewsMessage::Select(selected) => {
                let open = self.selected.as_ref() == Some(&selected);
                self.selected = (!open).then_some(selected);
                (self.detail, self.diff, self.confirming) = (None, None, false);
                (self.review_error, self.refused) = (None, None);
                if let Some((project, branch)) = self.branch() {
                    let (project, branch) = (project.folder.clone(), branch.clone());
                    return Task::batch([
                        read_detail(id, self.state.clone(), project.clone(), branch.clone()),
                        read_usage(id, &project, &branch),
                    ]);
                }
            }
            ReviewsMessage::Detail(of, detail) => {
                if self.selected.as_ref() == Some(&of) {
                    // A review that finished while git was read is kept.
                    let reviewed = self.stored().cloned();
                    let mut detail = (*detail).clone();
                    if let Ok(detail) = &mut detail {
                        detail.stored = reviewed.or(detail.stored.take());
                    }
                    self.detail = Some(detail);
                }
            }
            ReviewsMessage::ShowDiff(path) => {
                let open = self.diff.as_ref().is_some_and(|(shown, _)| *shown == path);
                self.diff = None;
                if let (false, Some((project, branch))) = (open, self.branch()) {
                    let task = read_diff(id, &project.folder, branch, &path);
                    self.diff = Some((path, None));
                    return task;
                }
            }
            ReviewsMessage::Diff(path, diff) => {
                if let Some((shown, slot)) = &mut self.diff
                    && *shown == path
                {
                    *slot = Some((*diff).clone());
                }
            }
            ReviewsMessage::Review => {
                let folder = self.branch().map(|(project, _)| project.folder.clone());
                match folder {
                    Some(folder) if self.agreed.contains(&folder) => return self.review(id),
                    Some(_) => self.confirming = true,
                    None => {}
                }
            }
            ReviewsMessage::ConfirmReview => {
                self.confirming = false;
                if let Some(folder) = self.branch().map(|(project, _)| project.folder.clone()) {
                    self.agreed.push(folder);
                    rabbit::keep_agreed(self.state.as_deref(), &self.agreed);
                    return self.review(id);
                }
            }
            ReviewsMessage::Stop => {
                if let Some((_, handle)) = self.reviewing.take() {
                    handle.abort();
                    self.review_error = Some(String::from(
                        "Stopped. CodeRabbit discards a review that is stopped.",
                    ));
                }
            }
            ReviewsMessage::Reviewed(of, head, findings) => {
                self.reviewing = None;
                let kept = match &*findings {
                    Ok(findings) => Ok(keep(self.state.as_deref(), &of, head, findings)),
                    Err(error) => Err(error.clone()),
                };
                if self.selected.as_ref() == Some(&of) {
                    match (kept, &mut self.detail) {
                        (Ok(stored), Some(Ok(detail))) => detail.stored = Some(stored),
                        (Ok(stored), None) => {
                            self.detail = Some(Ok(Detail {
                                stored: Some(stored),
                                ..Detail::default()
                            }));
                        }
                        (Err(error), _) => self.review_error = Some(error),
                        _ => {}
                    }
                    if let Some((project, branch)) = self.branch() {
                        return read_usage(id, &project.folder, branch);
                    }
                }
            }
            ReviewsMessage::Usage(usage) => self.usage = Some(((*usage).clone(), clock())),
            ReviewsMessage::Read(row) => return self.read_row(id, row),
            ReviewsMessage::ReadNext => {
                if let Some(next) = self.unread(None, 1) {
                    return self.read_row(id, next);
                }
            }
            ReviewsMessage::Marks(records) => {
                let begun = records
                    .iter()
                    .map(|record| (record.subject.clone(), Progress::of(record)));
                self.marks.extend(begun);
            }
            ReviewsMessage::Screen(serial, message) => return self.pass_on(id, serial, message),
            ReviewsMessage::Begin(step) => return self.begin(id, step),
            ReviewsMessage::Ship(serial, message) => {
                return self.ship(id, serial, message, folders);
            }
            // The window does these, see `App::reviews`.
            ReviewsMessage::Open(_)
            | ReviewsMessage::Copy(_)
            | ReviewsMessage::Start(_)
            | ReviewsMessage::Ask(_) => {}
        }
        Task::none()
    }

    /// Opens a row's diff over the queue. The row is the open one when the
    /// person comes back.
    pub(super) fn read_row(&mut self, id: u64, row: Selected) -> Task<Message> {
        let Some(target) = self.target(&row) else {
            return Task::none();
        };
        let selected = match self.selected.as_ref() == Some(&row) {
            true => Task::none(),
            false => self.update(id, ReviewsMessage::Select(row), Vec::new()),
        };
        self.screens += 1;
        let mut screen = Box::new(Screen::new(self.screens, target, self.state.clone()));
        screen.split = self.split;
        let read = screen::read(id, &screen);
        self.screen = Some(screen);
        Task::batch([selected, read])
    }

    /// Passes a message on, unless another review is on show by now.
    fn pass_on(&mut self, id: u64, serial: u64, message: ScreenMessage) -> Task<Message> {
        let screen = self.screen.as_mut().filter(|it| it.serial == serial);
        let Some(screen) = screen else {
            return Task::none();
        };
        let (task, then) = screen.update(id, message);
        self.split = screen.split;
        if matches!(screen.loaded, screen::Loaded::Ready) {
            let progress = Progress::of(&screen.record);
            self.marks.insert(screen.target.subject.clone(), progress);
        }
        match then {
            Then::Stay => task,
            Then::Leave => {
                self.screen = None;
                task
            }
            Then::Move(by) => match self.unread(self.reading().as_ref(), by) {
                Some(row) => self.read_row(id, row),
                None => {
                    if let Some(screen) = &mut self.screen {
                        screen.said = Some(String::from(match by > 0 {
                            true => "Nothing after this one is left to read.",
                            false => "Nothing before this one is left to read.",
                        }));
                    }
                    task
                }
            },
        }
    }

    /// Starts CodeRabbit on the open branch. The window has already
    /// checked that it may, see `App::reviews`.
    fn review(&mut self, id: u64) -> Task<Message> {
        let (Some(of), Some((project, branch))) = (self.selected.clone(), self.branch()) else {
            return Task::none();
        };
        if project.repo().is_none() || self.reviewing.is_some() || branch.worktree.is_none() {
            return Task::none();
        }
        let folder = expand_home(branch.folder(&project.folder));
        let (branch, head) = (branch.clone(), branch.head.clone());
        self.review_error = None;
        let (task, handle) = Task::perform(
            async move { run(rabbit::found(), folder, branch).await },
            move |findings| {
                Message::Reviews(
                    id,
                    ReviewsMessage::Reviewed(of.clone(), head.clone(), Arc::new(findings)),
                )
            },
        )
        .abortable();
        if let Some(of) = self.selected.clone() {
            self.reviewing = Some((of, handle));
        }
        task
    }
}
