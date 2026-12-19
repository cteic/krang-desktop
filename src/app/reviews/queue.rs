//! The order reviews are read in, and how far each one is read.

use crate::review::marks::{Record, Subject, Tally};
use crate::review::rules;
use crate::style::Tone;

use super::screen::{Target, Work};
use super::{ReviewsPane, Selected};

/// How far one review was read when it was last open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub tally: Tally,
    /// The commit that was read.
    pub head: String,
    pub notes: usize,
}

impl Progress {
    pub fn of(record: &Record) -> Self {
        Self {
            tally: record.tally.clone(),
            head: record.head.clone(),
            notes: record.notes.len(),
        }
    }

    /// Whether nothing is left to read at a commit.
    fn done(&self, head: &str) -> bool {
        self.tally.done() && self.head == head
    }

    /// What a row says about it.
    fn words(&self, head: &str) -> (String, Tone) {
        let Tally { files, viewed, .. } = self.tally;
        let mut words = match (self.done(head), self.head == head) {
            (true, _) => String::from("all read"),
            (_, true) => format!("{viewed} of {files} files read"),
            (_, false) => String::from("new commits since you read it"),
        };
        match self.notes {
            0 => {}
            1 => words.push_str(", 1 note"),
            notes => words.push_str(&format!(", {notes} notes")),
        }
        let tone = match (self.done(head), self.head == head) {
            (true, _) => Tone::Muted,
            (_, true) => Tone::Accent,
            (_, false) => Tone::Wait,
        };
        (words, tone)
    }
}

impl ReviewsPane {
    /// What is known about a review's progress, by its subject.
    pub(super) fn progress(&self, subject: &Subject, head: &str) -> Option<(String, Tone)> {
        Some(self.marks.get(subject)?.words(head))
    }

    /// Every review, in the order it should be read: local branches with no
    /// pull request, then each project's pull requests, where a stack goes
    /// from its base up. The filter hides rows and changes nothing here: a
    /// hidden base is still read before what is on it.
    fn order(&self) -> Vec<(Selected, Subject, &str)> {
        let mut order = Vec::new();
        for project in &self.projects {
            let listing = project.pulls.as_ref().and_then(|pulls| pulls.as_ref().ok());
            let heads = || listing.iter().flat_map(|listing| &listing.pulls);
            for branch in project.branches.iter().flatten() {
                if heads().any(|pull| pull.head == branch.name) {
                    continue;
                }
                let (folder, name) = (project.folder.clone(), branch.name.clone());
                order.push((
                    Selected::Branch(folder.clone(), name.clone()),
                    Subject::Branch(folder, name),
                    branch.head.as_str(),
                ));
            }
        }
        for project in &self.projects {
            let (Some(repo), Some(Ok(listing))) = (project.repo(), &project.pulls) else {
                continue;
            };
            let placed = rules::stacked(&listing.pulls).into_iter();
            for pull in placed.map(|placed| placed.pull) {
                order.push((
                    Selected::Pull(repo.slug(), pull.number),
                    Subject::Pull(repo.slug(), pull.number),
                    pull.head_commit.as_str(),
                ));
            }
        }
        order
    }

    /// The next review that is not read, going down the queue from one
    /// (or from the top), or up it.
    pub(super) fn unread(&self, from: Option<&Selected>, by: i32) -> Option<Selected> {
        let mut order = self.order();
        if by < 0 {
            order.reverse();
        }
        let at = from.and_then(|from| order.iter().position(|(row, _, _)| row == from));
        let left = order.into_iter().skip(at.map_or(0, |at| at + 1));
        let mut left = left.filter(|(_, subject, head)| {
            let progress = self.marks.get(subject);
            !progress.is_some_and(|progress| progress.done(head))
        });
        left.next().map(|(row, _, _)| row)
    }

    /// How many reviews are left to read.
    pub(super) fn left(&self) -> usize {
        let order = self.order();
        let read = order.iter().filter(|(_, subject, head)| {
            let progress = self.marks.get(subject);
            progress.is_some_and(|progress| progress.done(head))
        });
        order.len() - read.count()
    }

    /// The row that is being read.
    pub(super) fn reading(&self) -> Option<Selected> {
        let target = &self.screen.as_ref()?.target;
        Some(match &target.subject {
            Subject::Pull(slug, number) => Selected::Pull(slug.clone(), *number),
            Subject::Branch(folder, name) => Selected::Branch(folder.clone(), name.clone()),
        })
    }

    /// All that the review screen needs to know about a row.
    pub(super) fn target(&self, row: &Selected) -> Option<Target> {
        let branch = |folder: &str, name: &str| {
            let branches = self.project(folder)?.branches.as_ref().ok()?;
            branches.iter().find(|branch| branch.name == name)
        };
        match row {
            Selected::Branch(folder, name) => Some(Target {
                subject: Subject::Branch(folder.clone(), name.clone()),
                folder: folder.clone(),
                repo: self.project(folder)?.repo().cloned(),
                change: Work::Branch(Box::new(branch(folder, name)?.clone())),
                viewer: String::new(),
                place: None,
                read: self.read.clone(),
                worktree: None,
            }),
            Selected::Pull(slug, number) => {
                let owns = |project: &&super::Project| {
                    project.repo().is_some_and(|repo| repo.slug() == *slug)
                };
                let project = self.projects.iter().find(owns)?;
                let listing = project.pulls.as_ref()?.as_ref().ok()?;
                let pull = listing.pulls.iter().find(|pull| pull.number == *number)?;
                let stack = rules::stack_of(&listing.pulls, *number);
                let at = stack.iter().position(|one| one == number);
                Some(Target {
                    subject: Subject::Pull(slug.clone(), *number),
                    folder: project.folder.clone(),
                    repo: project.repo().cloned(),
                    worktree: branch(&project.folder, &pull.head)
                        .and_then(|branch| branch.worktree.clone()),
                    change: Work::Pull(Box::new(pull.clone())),
                    viewer: listing.viewer.clone(),
                    read: self.read.clone(),
                    place: at
                        .filter(|_| stack.len() > 1)
                        .map(|at| (at + 1, stack.len())),
                })
            }
        }
    }
}
