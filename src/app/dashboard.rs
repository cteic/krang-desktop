//! The dashboard pane: the open issues of every project, what needs the
//! owner first, with the open chats, the daily briefing and the projects
//! beside them. It reads the tracker through the `krang` command, and
//! writes to it only when the person ticks an issue off: see `desk`.
//!
//! `tasks` draws the list of issues and `aside` what stands beside it. In
//! a narrow pane one of the two is shown at a time.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, markdown, responsive, row, text};
use iced::{Alignment, Element, Length, Padding, Size, Task};

use crate::chat::state::State;
use crate::shell::ledger::{self, Entry};
use crate::shell::prefs::{self, Prefs};
use crate::shell::projects::Projects;
use crate::style::{self, measure, size, space};
use crate::work::briefing::{self, Clock, Today};
use crate::work::triage::{self, Filter, Group, Scope};
use crate::work::{self, Issue};

use super::Message;
use super::sessions::Board;

mod aside;
mod desk;
#[cfg(test)]
mod desk_tests;
mod scene;
mod tasks;
#[cfg(test)]
mod tests;

use desk::{Desk, DeskMessage, Job};
pub use scene::scene;

/// The variable that sets the clock, in seconds since 1970, so a picture
/// of the dashboard shows the same date on every run.
pub const ENV_NOW: &str = "KRANG_NOW";

/// The dashboard reads again on a tick only when what it holds is this old.
const STALE: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub enum DashboardMessage {
    Refresh,
    /// From the window: a chat turn ended, so issues and usage may have
    /// changed.
    TurnEnded,
    /// From the window, at most once a minute: move the clock on, and read
    /// again when what is shown is old.
    Tick,
    Briefing(Arc<Result<String, String>>),
    /// The issues, with the number of answers the desk had when they were
    /// asked for.
    Issues(u64, Arc<Result<Vec<Issue>, String>>),
    /// The person ticked something off, or undid it.
    Desk(DeskMessage),
    Ledger(Arc<Vec<Entry>>),
    /// Show the titles of sensitive issues, or hide them.
    Sensitive(bool),
    /// Which issues the list shows, and of which project.
    Filter(Filter),
    Scope(Scope),
    /// Show every issue of a group, not only the first few.
    More(Group),
    /// In a narrow pane: show what stands beside the list, or the list.
    Aside(bool),
    /// Put a command on the clipboard for the owner to run.
    Copy(String),
    Link(markdown::Uri),
    /// For the window: show this project's work pane. `folder` is the
    /// project's folder when the app knows the project, and `project` is
    /// the tracker's own name for it.
    OpenWork {
        folder: Option<String>,
        project: Option<String>,
    },
    /// For the window: show the Usage tab.
    OpenUsage,
}

/// One part of the dashboard that loads on its own.
struct Part<T> {
    value: Option<T>,
    error: Option<String>,
    loading: bool,
}

impl<T: Clone> Part<T> {
    fn loading() -> Self {
        Self {
            value: None,
            error: None,
            loading: true,
        }
    }

    /// A failure keeps what was read before, so a refresh that fails does
    /// not empty the screen.
    fn settle(&mut self, result: &Result<T, String>) {
        self.loading = false;
        match result {
            Ok(value) => {
                self.value = Some(value.clone());
                self.error = None;
            }
            Err(error) => self.error = Some(error.clone()),
        }
    }
}

pub struct DashboardPane {
    briefing: Part<String>,
    /// The briefing as it is shown now, with sensitive titles cut or not.
    rendered: Option<markdown::Content>,
    issues: Part<Vec<Issue>>,
    desk: Desk,
    today: Option<Today>,
    /// Show sensitive titles. Off until the person asks, then kept in
    /// their preferences.
    reveal: bool,
    /// Why that choice could not be kept, if it could not.
    unkept: Option<String>,
    filter: Filter,
    scope: Scope,
    /// The groups that show every issue they have.
    full: BTreeSet<Group>,
    /// What a narrow pane shows: what stands beside the list, or the list.
    aside: bool,
    state_dir: Option<PathBuf>,
    now: u64,
    offset: i64,
    loaded: Instant,
}

/// The time now, and how far local time is ahead of UTC.
fn wall_clock() -> (u64, i64) {
    let set = std::env::var(ENV_NOW).ok();
    let now = set
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(ledger::now_seconds);
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    let seconds = libc::time_t::try_from(now).unwrap_or_default();
    // SAFETY: both pointers are to values that live through the call.
    let read = unsafe { !libc::localtime_r(&seconds, &mut local).is_null() };
    (now, if read { local.tm_gmtoff } else { 0 })
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn quiet<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

/// A section's heading, with a count when the section is a list.
fn heading<'a>(name: &'a str, count: Option<usize>) -> Element<'a, Message> {
    let mut line = row![text(name).size(size::HEADING).font(style::ui_strong())]
        .spacing(space::L)
        .align_y(Alignment::End);
    if let Some(count) = count.filter(|count| *count > 0) {
        line = line.push(quiet(count.to_string()));
    }
    line.into()
}

/// What the person last chose about sensitive titles.
fn shows_sensitive(state_dir: Option<&Path>) -> bool {
    state_dir.is_some_and(|dir| Prefs::load(dir).show_sensitive)
}

impl DashboardPane {
    pub fn new(id: u64, state_dir: Option<PathBuf>) -> (Self, Task<Message>) {
        let pane = Self::empty(state_dir);
        let load = load(id, pane.state_dir.clone(), 0);
        (pane, load)
    }

    /// A pane that has read nothing yet.
    fn empty(state_dir: Option<PathBuf>) -> Self {
        let (now, offset) = wall_clock();
        Self {
            briefing: Part::loading(),
            rendered: None,
            issues: Part::loading(),
            desk: Desk::default(),
            today: None,
            reveal: shows_sensitive(state_dir.as_deref()),
            unkept: None,
            filter: Filter::default(),
            scope: Scope::default(),
            full: BTreeSet::new(),
            aside: false,
            state_dir,
            now,
            offset,
            loaded: Instant::now(),
        }
    }

    fn reload(&mut self, id: u64) -> Task<Message> {
        (self.now, self.offset) = wall_clock();
        self.loaded = Instant::now();
        // Another dashboard, or the settings, may have changed it.
        if self.state_dir.is_some() && self.unkept.is_none() {
            self.reveal = shows_sensitive(self.state_dir.as_deref());
            self.render();
        }
        self.briefing.loading = true;
        self.issues.loading = true;
        load(id, self.state_dir.clone(), self.desk.version)
    }

    /// Whether the briefing may be shown: with sensitive titles hidden, it
    /// needs the issue list to know which lines to cut.
    fn briefing_safe(&self) -> bool {
        self.reveal || self.issues.value.is_some()
    }

    fn render(&mut self) {
        // An issue closed here left the list, and the briefing that was read
        // before may still name it.
        let mut issues = self.issues.value.clone().unwrap_or_default();
        issues.extend_from_slice(self.desk.closed());
        self.rendered = self
            .briefing
            .value
            .as_deref()
            .filter(|_| self.briefing_safe())
            .map(|said| match self.reveal {
                true => briefing::prepare(said),
                false => briefing::prepare(&briefing::redact(said, &issues)),
            })
            .map(|prepared| markdown::Content::parse(&prepared));
    }

    pub fn update(&mut self, id: u64, message: DashboardMessage) -> Task<Message> {
        match message {
            DashboardMessage::Refresh | DashboardMessage::TurnEnded => return self.reload(id),
            DashboardMessage::Tick => {
                if self.loaded.elapsed() >= STALE {
                    return self.reload(id);
                }
                (self.now, self.offset) = wall_clock();
            }
            DashboardMessage::Briefing(result) => {
                self.briefing.settle(&result);
                self.render();
            }
            DashboardMessage::Issues(version, result) => {
                // Read before the tracker last answered a write: ask again.
                if version != self.desk.version && result.is_ok() {
                    return load_issues(id, self.desk.version);
                }
                self.issues.settle(&result);
                if let Ok(issues) = &*result {
                    self.desk.reread(issues);
                }
                self.render();
            }
            DashboardMessage::Desk(message) => return self.desk(id, message),
            DashboardMessage::Ledger(entries) => {
                self.today = Some(briefing::today(&entries, self.now, self.offset));
            }
            DashboardMessage::Sensitive(reveal) => {
                self.reveal = reveal;
                let keep = |dir| prefs::change(dir, |prefs| prefs.show_sensitive = reveal);
                let kept = self.state_dir.as_deref().map(keep);
                self.unkept = kept.and_then(Result::err).map(|error| error.to_string());
                self.render();
            }
            DashboardMessage::Filter(filter) => {
                self.filter = filter;
                self.desk.leave();
            }
            DashboardMessage::Scope(scope) => {
                self.scope = scope;
                self.desk.leave();
            }
            DashboardMessage::More(group) => {
                self.full.insert(group);
            }
            DashboardMessage::Aside(aside) => self.aside = aside,
            // The window acts on these, see `App::dashboard`.
            DashboardMessage::Copy(_)
            | DashboardMessage::Link(_)
            | DashboardMessage::OpenWork { .. }
            | DashboardMessage::OpenUsage => {}
        }
        Task::none()
    }

    /// Hands a press to the desk and writes what it gives back.
    fn desk(&mut self, id: u64, message: DeskMessage) -> Task<Message> {
        let reread = matches!(&message, DeskMessage::Written(written) if written.needs_reading());
        match self.take(message) {
            Some(job) => write(id, job),
            None if reread => load_issues(id, self.desk.version),
            None => Task::none(),
        }
    }

    /// The desk's part of [`Self::desk`]: gives what to write, if anything.
    fn take(&mut self, message: DeskMessage) -> Option<Job> {
        let answered = matches!(message, DeskMessage::Written(_));
        let job = self.desk.update(message, self.issues.value.as_mut()?);
        if answered {
            self.render();
        }
        job
    }

    pub fn status_note(&self) -> String {
        let waiting = self.issues.value.as_deref().map(|issues| {
            let rows = triage::rows(issues, self.day());
            rows.iter()
                .filter(|row| Filter::NeedsYou.keeps(row))
                .count()
        });
        match (waiting, self.issues.loading, &self.issues.error) {
            (Some(needs), _, None) => format!("{needs} need you"),
            (_, true, _) => String::from("Loading"),
            _ => String::from("Failed"),
        }
    }

    pub fn context(&self) -> String {
        briefing::clock(self.now, self.offset).date()
    }

    /// Today's local date as a count of days since 1970.
    fn day(&self) -> i64 {
        let local = self.now.saturating_add_signed(self.offset);
        i64::try_from(local / 86_400).unwrap_or_default()
    }

    /// The greeting, today's turns and the two controls for the whole pane.
    /// The date is in the pane's status line.
    fn top(&self, id: u64, clock: Clock) -> Element<'_, Message> {
        let act = |words: &'static str, message: DashboardMessage| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .on_press(Message::Dashboard(id, message))
        };
        let sensitive = act(
            "Show sensitive titles",
            DashboardMessage::Sensitive(!self.reveal),
        );
        let today = match &self.today {
            Some(today) => today.line(),
            None => String::from("Counting today's turns..."),
        };
        let usage = button(quiet("Usage").style(style::inherit))
            .padding(Padding::from([space::NONE, space::S]))
            .style(style::link)
            .on_press(Message::Dashboard(id, DashboardMessage::OpenUsage));
        row![
            column![
                text(clock.greeting())
                    .size(size::TITLE)
                    .font(style::ui_strong()),
                row![quiet(today), usage]
                    .spacing(space::XS)
                    .align_y(Alignment::Center),
            ]
            .spacing(space::XS)
            .width(Length::Fill),
            sensitive.style(style::toggle(self.reveal)),
            act("Refresh", DashboardMessage::Refresh).style(style::quiet),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
    }

    /// `live` is every chat open in the window now, which the window
    /// collects because a pane cannot see the others.
    pub fn view<'a>(
        &'a self,
        id: u64,
        mode: style::Mode,
        focused: bool,
        projects: &'a Projects,
        live: &'a Board,
    ) -> Element<'a, Message> {
        let page = responsive(move |pane: Size| {
            if pane.width >= measure::TWO_COLUMNS {
                let tasks = container(self.tasks(id, projects, false))
                    .max_width(measure::LIST)
                    .padding(Padding::default().right(space::HUGE));
                return row![
                    container(tasks).width(Length::Fill),
                    style::vline(),
                    container(self.aside(mode, focused, projects, live))
                        .width(measure::ASIDE)
                        .padding(Padding::default().left(space::HUGE)),
                ]
                .into();
            }
            let part = match self.aside {
                true => self.aside(mode, focused, projects, live),
                false => self.tasks(id, projects, pane.width < measure::TIGHT),
            };
            column![self.parts(id, live), part].spacing(space::L).into()
        });
        let top = self.top(id, briefing::clock(self.now, self.offset));
        container(column![top, page].spacing(space::XL))
            .padding(Padding::from([space::XXL, space::HUGE]).bottom(space::NONE))
            .into()
    }

    /// The two parts of a narrow pane. The second says when a chat in it
    /// has something to report.
    fn parts(&self, id: u64, live: &Board) -> Element<'_, Message> {
        let part = |words: String, aside: bool| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.aside == aside))
                .on_press(Message::Dashboard(id, DashboardMessage::Aside(aside)))
        };
        let beside = match live.headline() {
            Some((State::Running, _)) | None => String::from("Chats and briefing"),
            Some((state, count)) => format!(
                "Chats and briefing · {count} {}",
                state.label().to_lowercase()
            ),
        };
        row![part(String::from("Issues"), false), part(beside, true)]
            .spacing(space::XS)
            .into()
    }
}

/// The tracker's program, as the window's own path finds it.
fn krang() -> Result<PathBuf, String> {
    let path = crate::chat::runner::agent_path(
        dirs::home_dir().as_deref(),
        std::env::var("PATH").ok().as_deref(),
    );
    let named = std::env::var_os(work::ENV_BIN).filter(|value| !value.is_empty());
    work::program(named.map(Into::into), &path)
        .ok_or_else(|| String::from("the krang command was not found"))
}

/// Runs a job that blocks off the window's thread.
async fn off<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let asked = tokio::task::spawn_blocking(job);
    asked.await.unwrap_or_else(|error| Err(error.to_string()))
}

/// Has the tracker change the issues the person ticked off.
fn write(id: u64, job: Job) -> Task<Message> {
    let kept = job.clone();
    let run = off(move || Ok(job.run(&krang())));
    Task::perform(run, move |written| {
        let written = written.unwrap_or_else(|error| kept.clone().failed(&error));
        let message = DeskMessage::Written(Arc::new(written));
        Message::Dashboard(id, DashboardMessage::Desk(message))
    })
}

fn load_issues(id: u64, version: u64) -> Task<Message> {
    Task::perform(off(|| work::fetch(&krang()?)), move |result| {
        Message::Dashboard(id, DashboardMessage::Issues(version, Arc::new(result)))
    })
}

/// Asks `krang` for the briefing and the issues and reads the ledger, each
/// off the window's thread and each answering on its own.
fn load(id: u64, state_dir: Option<PathBuf>, version: u64) -> Task<Message> {
    let said = move |message: DashboardMessage| Message::Dashboard(id, message);
    Task::batch([
        Task::perform(off(|| briefing::fetch(&krang()?)), move |result| {
            said(DashboardMessage::Briefing(Arc::new(result)))
        }),
        load_issues(id, version),
        Task::perform(
            off(move || {
                let entries = state_dir.map(|dir| ledger::read(&dir));
                Ok(entries.unwrap_or_default())
            }),
            move |entries| {
                said(DashboardMessage::Ledger(Arc::new(
                    entries.unwrap_or_default(),
                )))
            },
        ),
    ])
}
