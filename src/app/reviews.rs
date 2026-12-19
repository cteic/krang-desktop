//! The reviews pane: local work that has no pull request yet, then each
//! project's open pull requests. It reads git and `gh`. What it can write
//! is a review that the person posts from `screen/posting.rs`, and the
//! commit, the push and the new pull request of `ship.rs`. Each is shown
//! first and done on a click: nothing replies, resolves or merges.

use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::review::checks::Outcome;
use crate::review::gh::Listing;
use crate::review::local::{Branch, Commit};
use crate::review::marks::{Record, Subject};
use crate::review::rabbit::{self, Stored};
use crate::review::repo::{Repo, Source};
use crate::review::rules::{self, Filter};
use crate::shell::projects::name_of;
use crate::style::{self, size, space};

use super::Message;

pub(super) mod feedback;
mod github;
mod local_view;
mod queue;
mod read;
pub(super) mod screen;
pub(super) mod selftest;
mod ship;
mod ship_view;
mod update;
mod window;

#[cfg(test)]
mod ship_tests;
#[cfg(test)]
pub(super) mod tests;

use queue::Progress;
use read::{read_local, read_marks};
use screen::Screen;
use ship::{Ship, ShipMessage, Step};

/// The row whose details are open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selected {
    /// A pull request, by its repository and number.
    Pull(String, u32),
    /// A local branch, by its project folder and name.
    Branch(String, String),
}

/// What local git said about one project.
#[derive(Debug, Clone)]
pub struct LocalRead {
    pub folder: String,
    pub source: Source,
    pub branches: Result<Vec<Branch>, String>,
}

/// What opening a branch read: its commits and the checks on them.
#[derive(Debug, Clone, Default)]
pub struct Detail {
    pub commits: Vec<Commit>,
    pub checks: Vec<Outcome>,
    /// The last local review of this branch, when one was kept.
    pub stored: Option<Stored>,
}

#[derive(Debug, Clone)]
pub enum ReviewsMessage {
    Refresh,
    Local(Arc<Vec<LocalRead>>),
    Github(Arc<Vec<(String, Result<Listing, String>)>>),
    Filter(Filter),
    /// Open a row's details, or close them when they are open.
    Select(Selected),
    Detail(Selected, Arc<Result<Detail, String>>),
    /// Show what the open branch changed in one file, or hide it.
    ShowDiff(String),
    Diff(String, Arc<Result<String, String>>),
    /// For the window: open an address in the browser.
    Open(String),
    /// For the window: put text on the clipboard.
    Copy(String),
    /// For the window: open a chat beside, with a draft about the open row.
    Start(Agent),
    /// Ask to review the open branch. The first time in a project this
    /// only shows what will be sent.
    Review,
    /// The person read what will be sent and said yes.
    ConfirmReview,
    Stop,
    Reviewed(Selected, String, Arc<Result<Vec<rabbit::Finding>, String>>),
    Usage(Arc<Result<String, String>>),
    /// Read a row's diff on a screen of its own.
    Read(Selected),
    /// Read the next review that is not read, from the base of its stack.
    ReadNext,
    /// For the window: ask an agent about the part of the diff on show.
    Ask(Agent),
    /// For the screen with this number, while it is the one on show.
    Screen(u64, screen::ScreenMessage),
    /// How far each review was read, from the state folder.
    Marks(Arc<Vec<Record>>),
    /// Open the page of one step for the open branch: it writes nothing.
    Begin(Step),
    /// For the step's page with this number, while it is the one on show.
    Ship(u64, ShipMessage),
    /// For the PR feedback tab.
    Feedback(feedback::FeedbackMessage),
}

/// One project in the pane.
#[derive(Debug, Clone)]
pub struct Project {
    pub folder: String,
    pub source: Source,
    pub branches: Result<Vec<Branch>, String>,
    /// None until `gh` has answered.
    pub pulls: Option<Result<Listing, String>>,
}

impl Project {
    pub fn repo(&self) -> Option<&Repo> {
        match &self.source {
            Source::Read(repo) => Some(repo),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct ReviewsPane {
    pub filter: Filter,
    pub(super) projects: Vec<Project>,
    loading: bool,
    /// The time of day of the last read, as `09:00`.
    read: Option<String>,
    pub(super) selected: Option<Selected>,
    detail: Option<Result<Detail, String>>,
    diff: Option<(String, Option<Result<String, String>>)>,
    /// What `coderabbit usage` said, and when.
    usage: Option<(Result<String, String>, String)>,
    /// The branch under review now, and how to stop it.
    reviewing: Option<(Selected, iced::task::Handle)>,
    review_error: Option<String>,
    /// The project whose first review waits for a yes.
    confirming: bool,
    /// Projects in which a review was already agreed to.
    pub(super) agreed: Vec<String>,
    /// Why the window refused to start a review, when it did.
    pub(super) refused: Option<String>,
    /// The review that is being read, over the queue.
    pub(super) screen: Option<Box<Screen>>,
    /// The step towards a pull request that is on show, over the queue.
    ship: Option<Box<Ship>>,
    /// Why the open branch's work must stay on this Mac, when it must.
    pub(super) kept_here: Option<String>,
    /// How many screens were opened, which numbers the next one.
    screens: u64,
    /// Whether the last review was read side by side. The next one opens
    /// the same way.
    pub(super) split: Option<bool>,
    /// How far each review that was begun is read.
    marks: std::collections::HashMap<Subject, Progress>,
    /// Where reviews are kept between runs. None keeps nothing.
    state: Option<std::path::PathBuf>,
    /// The PR feedback tab.
    board: feedback::Board,
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn quiet<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

fn press<'a>(
    words: &'a str,
    id: u64,
    message: ReviewsMessage,
) -> iced::widget::Button<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XS, space::XL]))
        .style(style::secondary)
        .on_press(Message::Reviews(id, message))
}

/// The time of day now, as `09:00`. `KRANG_NOW` sets the time, for
/// pictures that must not change from run to run.
fn clock() -> String {
    let set = std::env::var(super::dashboard::ENV_NOW).ok();
    let now = set
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(crate::shell::ledger::now_seconds);
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    let seconds = libc::time_t::try_from(now).unwrap_or_default();
    // SAFETY: both pointers are to values that live through the call.
    let read = unsafe { !libc::localtime_r(&seconds, &mut parts).is_null() };
    let offset = if read { parts.tm_gmtoff } else { 0 };
    let local = now.saturating_add_signed(offset) % 86_400;
    format!("{:02}:{:02}", local / 3600, local % 3600 / 60)
}

impl ReviewsPane {
    pub fn new(id: u64, folders: Vec<String>) -> (Self, Task<Message>) {
        let state = crate::shell::store::state_dir();
        let pane = Self {
            loading: true,
            agreed: rabbit::agreed(state.as_deref()),
            state,
            ..Self::default()
        };
        let marks = read_marks(id, pane.state.clone());
        (pane, Task::batch([read_local(id, folders), marks]))
    }

    pub fn project(&self, folder: &str) -> Option<&Project> {
        self.projects
            .iter()
            .find(|project| project.folder == folder)
    }

    /// The open branch, with its project.
    pub fn branch(&self) -> Option<(&Project, &Branch)> {
        let Some(Selected::Branch(folder, name)) = &self.selected else {
            return None;
        };
        let project = self.project(folder)?;
        let branches = project.branches.as_ref().ok()?;
        Some((
            project,
            branches.iter().find(|branch| branch.name == *name)?,
        ))
    }

    /// The open pull request, with its project.
    pub fn pull(&self) -> Option<(&Project, &crate::review::Pull)> {
        let Some(Selected::Pull(slug, number)) = &self.selected else {
            return None;
        };
        let owns = |project: &&Project| project.repo().is_some_and(|repo| repo.slug() == *slug);
        let project = self.projects.iter().find(owns)?;
        let listing = project.pulls.as_ref()?.as_ref().ok()?;
        Some((
            project,
            listing.pulls.iter().find(|pull| pull.number == *number)?,
        ))
    }

    pub fn stored(&self) -> Option<&Stored> {
        self.detail.as_ref()?.as_ref().ok()?.stored.as_ref()
    }

    /// The first row of a kind, for the self-test: a local branch, or a
    /// pull request with a failed check. None until it has loaded.
    pub fn first(&self, local: bool) -> Option<Selected> {
        self.projects.iter().find_map(|project| match local {
            true => {
                let branch = project.branches.as_ref().ok()?.first()?;
                Some(Selected::Branch(
                    project.folder.clone(),
                    branch.name.clone(),
                ))
            }
            false => {
                let listing = project.pulls.as_ref()?.as_ref().ok()?;
                let failed =
                    |pull: &&crate::review::Pull| matches!(rules::ci(pull), rules::Ci::Failed(_));
                let pull = listing.pulls.iter().find(failed)?;
                Some(Selected::Pull(project.repo()?.slug(), pull.number))
            }
        })
    }

    /// Every pull request that was read.
    fn pulls(&self) -> impl Iterator<Item = &crate::review::Pull> {
        let listings = self
            .projects
            .iter()
            .filter_map(|project| project.pulls.as_ref()?.as_ref().ok());
        listings.flat_map(|listing| listing.pulls.iter())
    }

    /// How many pull requests need the person. None while they load.
    pub fn needs_me(&self) -> Option<usize> {
        (!self.loading).then(|| self.pulls().filter(|pull| rules::needs_me(pull)).count())
    }

    pub fn status_note(&self) -> String {
        match self.needs_me() {
            Some(needs) => format!("{needs} need you"),
            None => String::from("Loading"),
        }
    }

    pub fn view(&self, id: u64, available: &[Agent], mode: style::Mode) -> Element<'_, Message> {
        if let Some(screen) = &self.screen {
            return screen.view(id, available, mode);
        }
        if let Some(ship) = &self.ship {
            return ship.view(id);
        }
        let mut head = row![].spacing(space::M).align_y(iced::Alignment::Center);
        for filter in Filter::ALL {
            let count = self.pulls().filter(|pull| filter.keeps(pull)).count();
            head = head.push(
                button(label(format!("{} {count}", filter.label())).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(!self.board.shown && self.filter == filter))
                    .on_press(Message::Reviews(id, ReviewsMessage::Filter(filter))),
            );
        }
        let show = ReviewsMessage::Feedback(feedback::FeedbackMessage::Show);
        head = head.push(
            button(label("PR feedback").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.board.shown))
                .on_press(Message::Reviews(id, show)),
        );
        if let Some(next) = self.unread(None, 1) {
            let left = self.left();
            let words = match next {
                Selected::Pull(_, number) => format!("Read #{number}, {left} left"),
                Selected::Branch(_, name) => format!("Read {name}, {left} left"),
            };
            head = head.push(
                button(label(words).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::primary)
                    .on_press(Message::Reviews(id, ReviewsMessage::ReadNext)),
            );
        }
        let read = match (&self.read, self.loading) {
            (_, true) => String::from("Reading..."),
            (Some(at), false) => format!("Read at {at}"),
            (None, false) => String::new(),
        };
        head = head
            .push(Space::new().width(Length::Fill))
            .push(quiet(read))
            .push(
                button(label("Refresh").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::quiet)
                    .on_press(Message::Reviews(id, ReviewsMessage::Refresh)),
            );
        let mut body = column![head].spacing(space::XS);
        if self.projects.is_empty() && !self.loading && !self.board.shown {
            body = body.push(
                label("No project is open. Open a project and its work shows here.")
                    .style(style::muted),
            );
        }
        if self.board.shown {
            body = feedback::section(self, id, body);
        } else {
            body = local_view::section(self, id, available, body);
            body = github::section(self, id, available, body);
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }
}

/// The button at a row's end that opens its diff.
fn read_button<'a>(id: u64, row: Selected) -> Element<'a, Message> {
    button(label("Read").style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::secondary)
        .on_press(Message::Reviews(id, ReviewsMessage::Read(row)))
        .into()
}

/// A section's heading.
fn heading<'a>(name: &'a str, note: String) -> Element<'a, Message> {
    let line = row![
        text(name).size(size::HEADING).font(style::ui_strong()),
        quiet(note)
    ]
    .spacing(space::L)
    .align_y(iced::Alignment::End);
    container(line)
        .padding(Padding::default().top(space::XL))
        .into()
}

/// A project's name over its rows, with what it is.
fn project_line<'a>(project: &'a Project, note: String) -> Element<'a, Message> {
    let slug = project.repo().map(Repo::slug).unwrap_or_default();
    let line = row![
        quiet(name_of(&project.folder)),
        quiet(slug).font(style::mono()),
        quiet(note)
    ]
    .spacing(space::L);
    container(line)
        .padding(Padding::default().top(space::M))
        .into()
}

/// A well under an open row.
fn well<'a>(body: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
    container(body)
        .padding(Padding::from([space::M, space::XL]).bottom(space::XL))
        .width(Length::Fill)
        .style(style::well(false))
        .into()
}

/// A button per agent that opens a chat with a draft about the open row.
fn starts<'a>(id: u64, available: &[Agent], note: &'a str) -> Element<'a, Message> {
    let mut starts = row![].spacing(space::M);
    for agent in available {
        starts = starts.push(
            button(label(format!("Start with {}", agent.label())).style(style::inherit))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press(Message::Reviews(id, ReviewsMessage::Start(*agent))),
        );
    }
    let note = if available.is_empty() {
        "No agent is installed."
    } else {
        note
    };
    column![starts.wrap(), quiet(note)].spacing(space::M).into()
}
