//! The dashboard pane: the daily briefing, what waits on the owner, who has
//! what, and what may start next, across every project. It reads the
//! tracker through the `krang` command and never writes to it.

use std::sync::Arc;

use iced::widget::{Space, button, column, container, markdown, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger::{self, Entry};
use crate::style::{self, size, space};
use crate::work::Issue;
use crate::work::briefing::{self, Clock};

use super::Message;

/// The variable that sets the clock, in seconds since 1970, so a picture
/// of the dashboard shows the same date on every run.
pub const ENV_NOW: &str = "KRANG_NOW";

/// The widest the page is set, so a line stays readable in a wide pane.
const PAGE: f32 = 860.0;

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
pub struct DashboardPane {
    /// Show sensitive titles. Off at start, and not saved.
    reveal: bool,
    now: u64,
    offset: i64,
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
impl DashboardPane {
    pub fn new() -> Self {
        let (now, offset) = wall_clock();
        Self {
            reveal: false,
            now,
            offset,
        }
    }

    pub fn update(&mut self, message: DashboardMessage) -> Task<Message> {
        match message {
            DashboardMessage::Refresh | DashboardMessage::TurnEnded | DashboardMessage::Tick => {
                (self.now, self.offset) = wall_clock();
            }
            DashboardMessage::Sensitive(reveal) => self.reveal = reveal,
            // Nothing is read yet, and the window acts on the rest, see
            // `App::dashboard`.
            DashboardMessage::Briefing(_)
            | DashboardMessage::Issues(_)
            | DashboardMessage::Ledger(_)
            | DashboardMessage::Copy(_)
            | DashboardMessage::Link(_)
            | DashboardMessage::OpenWork { .. }
            | DashboardMessage::OpenUsage => {}
        }
        Task::none()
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
    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let clock = briefing::clock(self.now, self.offset);
        let page = column![self.top(id, clock)]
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
