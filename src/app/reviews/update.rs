//! What each message does to a reviews pane, and starting a review.

use std::sync::Arc;

use iced::Task;

use crate::review::rabbit::{self, Stored};
use crate::shell::layout::expand_home;

use super::read::{read_detail, read_diff, read_github, read_local, read_usage};
use super::{Detail, Message, Project, ReviewsMessage, ReviewsPane, Selected, clock};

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
                return read_local(id, folders);
            }
            ReviewsMessage::Local(read) => {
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
                return read_github(id, repos.collect());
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
            ReviewsMessage::Filter(filter) => self.filter = filter,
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
                let Selected::Branch(folder, name) = &of else {
                    return Task::none();
                };
                let kept = match &*findings {
                    Ok(findings) => {
                        let stored = Stored {
                            head,
                            at: clock(),
                            findings: findings.clone(),
                        };
                        rabbit::keep(self.state.as_deref(), folder, name, &stored);
                        Ok(stored)
                    }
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
            // The window does these, see `App::reviews`.
            ReviewsMessage::Open(_) | ReviewsMessage::Copy(_) | ReviewsMessage::Start(_) => {}
        }
        Task::none()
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
        let (base, head) = (branch.base.clone(), branch.head.clone());
        self.review_error = None;
        let (task, handle) = Task::perform(
            async move {
                let Some(program) = rabbit::found() else {
                    return Err(String::from("the coderabbit command was not found"));
                };
                rabbit::review(&program, &folder, &base).await
            },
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
