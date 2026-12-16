//! The dashboard pane: the daily briefing, what waits on the owner, who has
//! what, and what may start next, across every project. It reads the
//! tracker through the `krang` command and never writes to it.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, markdown, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger::{self, Entry};
use crate::shell::projects::Projects;
use crate::style::{self, size, space};
use crate::work::briefing::{self, Clock, Today};
use crate::work::triage::{self, Filter, Group};
use crate::work::{self, Issue};

use super::Message;
use super::sessions::{self, Board};

mod aside;
mod tasks;

/// The variable that sets the clock, in seconds since 1970, so a picture
/// of the dashboard shows the same date on every run.
pub const ENV_NOW: &str = "KRANG_NOW";

/// The widest the page is set, so a line stays readable in a wide pane.
const PAGE: f32 = 860.0;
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
    Issues(Arc<Result<Vec<Issue>, String>>),
    Ledger(Arc<Vec<Entry>>),
    /// Show the titles of sensitive issues, or hide them.
    Sensitive(bool),
    /// Show every issue of a group, not only the first few.
    More(Group),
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
    today: Option<Today>,
    /// Show sensitive titles. Off at start, and not saved.
    reveal: bool,
    /// The groups that show every issue they have.
    full: BTreeSet<Group>,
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

impl DashboardPane {
    pub fn new(id: u64) -> (Self, Task<Message>) {
        let (now, offset) = wall_clock();
        let pane = Self {
            briefing: Part::loading(),
            rendered: None,
            issues: Part::loading(),
            today: None,
            reveal: false,
            full: BTreeSet::new(),
            now,
            offset,
            loaded: Instant::now(),
        };
        (pane, load(id))
    }

    fn reload(&mut self, id: u64) -> Task<Message> {
        (self.now, self.offset) = wall_clock();
        self.loaded = Instant::now();
        self.briefing.loading = true;
        self.issues.loading = true;
        load(id)
    }

    /// Whether the briefing may be shown: with sensitive titles hidden, it
    /// needs the issue list to know which lines to cut.
    fn briefing_safe(&self) -> bool {
        self.reveal || self.issues.value.is_some()
    }

    fn render(&mut self) {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        self.rendered = self
            .briefing
            .value
            .as_deref()
            .filter(|_| self.briefing_safe())
            .map(|said| match self.reveal {
                true => briefing::prepare(said),
                false => briefing::prepare(&briefing::redact(said, issues)),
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
            DashboardMessage::Issues(result) => {
                self.issues.settle(&result);
                self.render();
            }
            DashboardMessage::Ledger(entries) => {
                self.today = Some(briefing::today(&entries, self.now, self.offset));
            }
            DashboardMessage::Sensitive(reveal) => {
                self.reveal = reveal;
                self.render();
            }
            DashboardMessage::More(group) => {
                self.full.insert(group);
            }
            // The window acts on these, see `App::dashboard`.
            DashboardMessage::Copy(_)
            | DashboardMessage::Link(_)
            | DashboardMessage::OpenWork { .. }
            | DashboardMessage::OpenUsage => {}
        }
        Task::none()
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
        row![
            column![
                text(clock.greeting())
                    .size(size::TITLE)
                    .font(style::ui_strong()),
                label(clock.date()).style(style::muted),
            ]
            .spacing(space::XS),
            Space::new().width(Length::Fill),
            sensitive.style(style::toggle(self.reveal)),
            act("Refresh", DashboardMessage::Refresh).style(style::quiet),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
    }

    /// What every list that reads the tracker says while it has no issues.
    fn unread<'a>(&'a self) -> Option<Element<'a, Message>> {
        if self.issues.value.is_some() {
            return None;
        }
        Some(match &self.issues.error {
            Some(error) => container(label(format!("Krang Work did not answer: {error}")))
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(style::well_bad)
                .into(),
            None => label("Reading the issues...").style(style::muted).into(),
        })
    }

    /// Every open issue, under a heading for what it waits for.
    fn issues<'a>(&'a self, id: u64, projects: &'a Projects) -> Element<'a, Message> {
        if let Some(unread) = self.unread() {
            return unread;
        }
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let mut body = column![].spacing(space::M);
        for group in triage::rows(issues, self.day()).chunk_by(|a, b| a.group == b.group) {
            body = body.push(self.group(id, group, projects));
        }
        body.into()
    }

    fn today(&self, id: u64) -> Element<'_, Message> {
        let line = match &self.today {
            Some(today) => today.line(),
            None => String::from("Counting today's turns..."),
        };
        let usage = button(label("Usage").style(style::inherit))
            .padding(Padding::from([space::XXS, space::M]))
            .style(style::link)
            .on_press(Message::Dashboard(id, DashboardMessage::OpenUsage));
        column![
            heading("Today", None),
            row![label(line), usage]
                .spacing(space::M)
                .align_y(Alignment::Center),
        ]
        .spacing(space::XS)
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
        let clock = briefing::clock(self.now, self.offset);
        let page = column![
            column![
                self.top(id, clock),
                sessions::view(live),
                self.briefing(mode, focused)
            ]
            .spacing(space::XXL),
            style::hline(),
            self.issues(id, projects),
            self.today(id),
            self.projects(projects),
        ]
        .spacing(space::HUGE)
        .max_width(PAGE);
        scrollable(
            container(page)
                .center_x(Length::Fill)
                .padding(Padding::from([space::HUGE, space::HUGE])),
        )
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }
}

/// Asks `krang` for the briefing and the issues and reads the ledger, each
/// off the window's thread and each answering on its own.
fn load(id: u64) -> Task<Message> {
    fn krang() -> Result<std::path::PathBuf, String> {
        let path = crate::chat::runner::agent_path(
            dirs::home_dir().as_deref(),
            std::env::var("PATH").ok().as_deref(),
        );
        let named = std::env::var_os(work::ENV_BIN).filter(|value| !value.is_empty());
        work::program(named.map(Into::into), &path)
            .ok_or_else(|| String::from("the krang command was not found"))
    }
    async fn off<T: Send + 'static>(
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let asked = tokio::task::spawn_blocking(job);
        asked.await.unwrap_or_else(|error| Err(error.to_string()))
    }
    let said = move |message: DashboardMessage| Message::Dashboard(id, message);
    Task::batch([
        Task::perform(off(|| briefing::fetch(&krang()?)), move |result| {
            said(DashboardMessage::Briefing(Arc::new(result)))
        }),
        Task::perform(off(|| work::fetch(&krang()?)), move |result| {
            said(DashboardMessage::Issues(Arc::new(result)))
        }),
        Task::perform(
            off(|| {
                let dir = crate::shell::store::state_dir();
                Ok(dir.map(|dir| ledger::read(&dir)).unwrap_or_default())
            }),
            move |entries| {
                said(DashboardMessage::Ledger(Arc::new(
                    entries.unwrap_or_default(),
                )))
            },
        ),
    ])
}
