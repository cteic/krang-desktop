//! The dashboard pane: the daily briefing, what waits on the owner, who has
//! what, and what may start next, across every project. It reads the
//! tracker through the `krang` command and never writes to it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, markdown, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger::{self, Entry};
use crate::shell::projects::{Projects, name_of};
use crate::style::{self, Step, measure, size, space};
use crate::work::briefing::{self, Ask, Clock, Today};
use crate::work::{self, Issue};

pub use crate::work::briefing::{Live, LiveState};

use super::Message;
use super::projects::ProjectMessage;

/// The variable that sets the clock, in seconds since 1970, so a picture
/// of the dashboard shows the same date on every run.
pub const ENV_NOW: &str = "KRANG_NOW";

/// How many rows a list shows before it says how many more there are.
const ROWS: usize = 5;
const PROJECTS: usize = 8;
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

/// One row of a list: what leads it in a column of its own, a title that
/// takes the room left, and what it closes with.
fn line<'a>(
    lead: Element<'a, Message>,
    title: iced::widget::Text<'a>,
    close: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        container(lead).width(measure::PROPERTY_KEY),
        title.width(Length::Fill).wrapping(text::Wrapping::None),
        close,
    ]
    .spacing(space::L)
    .height(measure::ROW)
    .align_y(Alignment::Center)
    .into()
}

/// Text that closes a row, set in from the edge as far as a button's words
/// are, so the rows of every list end on one line.
fn end<'a>(words: iced::widget::Text<'a>) -> Element<'a, Message> {
    container(words)
        .padding(Padding::from([space::NONE, space::M]))
        .into()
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
            // The window acts on these, see `App::dashboard`.
            DashboardMessage::Copy(_)
            | DashboardMessage::Link(_)
            | DashboardMessage::OpenWork { .. }
            | DashboardMessage::OpenUsage => {}
        }
        Task::none()
    }

    pub fn status_note(&self) -> String {
        let waiting = self.issues.value.as_deref().map(briefing::needs_you);
        match (waiting, self.issues.loading, &self.issues.error) {
            (Some(needs), _, None) => format!("{} need you", needs.len()),
            (_, true, _) => String::from("Loading"),
            _ => String::from("Failed"),
        }
    }

    pub fn context(&self) -> String {
        briefing::clock(self.now, self.offset).date()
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

    fn briefing(&self, mode: style::Mode, focused: bool) -> Element<'_, Message> {
        let mut body = column![].spacing(space::M);
        if let Some(error) = &self.briefing.error {
            body = body.push(label(format!(
                "No briefing: krang briefing did not answer ({error}). The rest of the dashboard does not need it."
            )).style(style::muted));
        }
        match (&self.rendered, self.briefing.value.is_some()) {
            (Some(content), _) => {
                // The briefing's own headings sit under the greeting, so
                // they are set a step smaller than in a chat.
                let settings = markdown::Settings {
                    h1_size: size::SUBTITLE.into(),
                    h2_size: size::HEADING.into(),
                    h3_size: size::BODY.into(),
                    ..style::prose(mode, focused, size::BODY)
                };
                body = body.push(markdown::view_with(content.items(), settings, &Prose));
            }
            (None, true) if !self.issues.loading => {
                body = body.push(label(
                    "The briefing is held back: the issue list did not load, so sensitive titles in it cannot be hidden. Show sensitive titles to read it."
                ).style(style::muted));
            }
            (None, _) if self.briefing.loading || self.issues.loading => {
                body = body.push(label("Reading the briefing...").style(style::muted));
            }
            (None, _) => {}
        }
        body.into()
    }

    /// One issue on one line: its id, its title unless that is hidden, and
    /// where it belongs. `end` is what the line closes with.
    fn issue_line<'a>(
        &'a self,
        issue: &'a Issue,
        end: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let mut notes = row![].spacing(space::L).align_y(Alignment::Center);
        if issue.sensitive {
            notes = notes.push(text("sensitive").size(size::META).style(style::wait));
        }
        if let Some(project) = &issue.project {
            notes = notes.push(quiet(project.as_str()));
        }
        let title = label(briefing::title(issue, self.reveal));
        let id = text(issue.id.as_str())
            .size(size::MONO)
            .font(style::mono())
            .style(style::muted);
        line(
            id.into(),
            if issue.sensitive && !self.reveal {
                title.style(style::muted)
            } else {
                title
            },
            notes.push(end).into(),
        )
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

    fn needs_you(&self, id: u64) -> Element<'_, Message> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let needs = briefing::needs_you(issues);
        let mut body = column![heading("Needs you", Some(needs.len()))].spacing(space::XS);
        if let Some(unread) = self.unread() {
            return body.push(unread).spacing(space::M).into();
        }
        if needs.is_empty() {
            body = body.push(label("Nothing waits on you.").style(style::muted));
        }
        for (place, name) in Ask::HEADINGS.into_iter().enumerate() {
            let group: Vec<_> = needs
                .iter()
                .filter(|need| need.ask.heading() == place)
                .collect();
            if group.is_empty() {
                continue;
            }
            body = body.push(container(quiet(name)).padding(Padding::default().top(space::M)));
            for need in group.iter().take(ROWS) {
                let note = need.ask.note(&need.issue.id);
                let end: Element<'_, Message> = if need.ask.is_command() {
                    let copy = DashboardMessage::Copy(note.clone());
                    button(
                        text(note)
                            .size(size::MONO)
                            .font(style::mono())
                            .style(style::inherit),
                    )
                    .padding(Padding::from([space::XXS, space::M]))
                    .style(style::quiet)
                    .on_press(Message::Dashboard(id, copy))
                    .into()
                } else {
                    end(quiet(note))
                };
                body = body.push(self.issue_line(need.issue, end));
            }
            if group.len() > ROWS {
                body = body.push(quiet(format!(
                    "and {} more, in the work pane",
                    group.len() - ROWS
                )));
            }
        }
        body.into()
    }

    fn in_progress<'a>(&'a self, live: &'a [Live]) -> Element<'a, Message> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let claimed = briefing::in_progress(issues);
        let mut body =
            column![heading("In progress", Some(claimed.len() + live.len()))].spacing(space::XS);
        for chat in live {
            let (step, state) = match chat.state {
                LiveState::Running => (Step::Running, "running"),
                LiveState::Failed => (Step::Failed, "failed"),
                LiveState::Waiting => (Step::Quiet, "waiting"),
            };
            let lead = row![style::dot(step), quiet(state)]
                .spacing(space::M)
                .align_y(Alignment::Center);
            let mut notes = row![].spacing(space::L).align_y(Alignment::Center);
            if let Some(project) = &chat.project {
                notes = notes.push(quiet(name_of(project)));
            }
            let agent = chat.agent.label();
            body = body.push(line(
                lead.into(),
                label(chat.title.as_str()),
                notes.push(end(label(agent))).into(),
            ));
        }
        if let Some(unread) = self.unread() {
            return body.push(unread).spacing(space::M).into();
        }
        if claimed.is_empty() && live.is_empty() {
            body = body
                .push(label("No agent has an issue, and no chat is running.").style(style::muted));
        }
        for (worker, issue) in claimed.iter().take(PROJECTS) {
            body = body.push(self.issue_line(issue, end(label(worker.clone()))));
        }
        if claimed.len() > PROJECTS {
            body = body.push(quiet(format!("and {} more", claimed.len() - PROJECTS)));
        }
        body.into()
    }

    fn ready<'a>(&'a self, id: u64, projects: &'a Projects) -> Element<'a, Message> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let ready = briefing::ready(issues, ROWS);
        let mut body = column![heading("Ready to start", None)].spacing(space::XS);
        if let Some(unread) = self.unread() {
            return body.push(unread).spacing(space::M).into();
        }
        if ready.is_empty() {
            body = body.push(label("Nothing is approved and free to start.").style(style::muted));
        }
        for issue in ready {
            let slug = issue.project.clone();
            let folder = slug
                .as_deref()
                .and_then(|slug| briefing::folder_of(slug, projects));
            let open = DashboardMessage::OpenWork {
                folder: folder.map(String::from),
                project: slug,
            };
            let mut end = row![].spacing(space::L).align_y(Alignment::Center);
            if !issue.priority.label().is_empty() {
                end = end.push(quiet(issue.priority.label()));
            }
            end = end.push(
                button(label("Open work").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::M]))
                    .style(style::link)
                    .on_press(Message::Dashboard(id, open)),
            );
            body = body.push(self.issue_line(issue, end.into()));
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

    fn projects<'a>(&'a self, projects: &'a Projects) -> Element<'a, Message> {
        let rows = briefing::project_rows(projects, self.issues.value.as_deref(), PROJECTS);
        let mut body = column![heading("Projects", None)].spacing(space::XS);
        if rows.is_empty() {
            body =
                body.push(label("No projects yet. Open one from the palette.").style(style::muted));
        }
        for line in rows {
            let open = match line.open {
                Some(0) => String::from("no open issues"),
                Some(1) => String::from("1 open issue"),
                Some(open) => format!("{open} open issues"),
                None => String::new(),
            };
            let path = style::tilde(std::path::Path::new(&line.project.path));
            let content = row![
                text(if line.project.favourite { "★" } else { " " })
                    .size(size::LABEL)
                    .style(style::muted)
                    .width(measure::ICON_WIDTH),
                label(line.project.name())
                    .font(style::ui_strong())
                    .style(style::inherit),
                quiet(style::clip_start(&path, measure::PROJECT_PATH_CHARS))
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::None),
                quiet(open),
            ]
            .spacing(space::L)
            .align_y(Alignment::Center);
            let go = ProjectMessage::Open(line.project.path.clone());
            body = body.push(
                button(content)
                    .width(Length::Fill)
                    .padding(Padding::from([space::S, space::M]))
                    .style(style::list_row(false))
                    .on_press(Message::Project(go)),
            );
        }
        body.into()
    }

    /// `live` is the chats running, failed or waiting in the window now,
    /// which the window collects because a pane cannot see the others.
    pub fn view<'a>(
        &'a self,
        id: u64,
        mode: style::Mode,
        focused: bool,
        projects: &'a Projects,
        live: &'a [Live],
    ) -> Element<'a, Message> {
        let clock = briefing::clock(self.now, self.offset);
        let page = column![
            column![self.top(id, clock), self.briefing(mode, focused)].spacing(space::XXL),
            style::hline(),
            self.needs_you(id),
            self.in_progress(live),
            self.ready(id, projects),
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

/// Draws the briefing's Markdown as the chat draws a reply.
struct Prose;

impl<'a> markdown::Viewer<'a, Message> for Prose {
    fn on_link_click(url: markdown::Uri) -> Message {
        // The pane's id is not known here, and the window needs none.
        Message::Dashboard(0, DashboardMessage::Link(url))
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
    ) -> Element<'a, Message> {
        style::paragraph(settings, text, Self::on_link_click)
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Message> {
        style::heading(settings, level, text, index, Self::on_link_click)
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let copy = Message::Dashboard(0, DashboardMessage::Copy(code.trim_end().to_string()));
        let link = |url| Message::Dashboard(0, DashboardMessage::Link(url));
        style::code_card(language, lines, settings, copy, link)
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
