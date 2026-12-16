//! The calendar pane: a day with the events of the calendars,
//! the hours worked and the blocks planned.
//!
//! It reads the same files as the worklog pane, through the same code, and
//! plans blocks in the same worklog. Nothing is written to a calendar.

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger;
use crate::shell::worklog::totals::Names;
use crate::shell::worklog::zone::{Zone, day_label};
use crate::shell::worklog::{Log, Record};
use crate::style::{self, size, space};

use super::Message;
use super::worklog::calendars::{Ask, Calendars, Fetched, OnDay};
use super::worklog::timeline::{self, Act, minute};
use super::worklog::{self, label, meta};

#[derive(Debug, Clone)]
pub enum CalendarMessage {
    /// Time passed, or another pane changed the worklog or the calendars.
    Tick,
    /// Go to a day.
    Go(i64),
    /// Start at midnight, or at the morning.
    WholeDay(bool),
    /// A click on a day of the timeline.
    Act(i64, Act),
    /// Read the settings again and fetch every calendar.
    Refresh,
    /// The calendars were read, and fetched when that was asked.
    Fetched(Arc<Fetched>),
}

/// What is drawn of one day.
#[derive(Default)]
pub struct OneDay {
    day: i64,
    calendar: OnDay,
    /// The person's own entries and planned blocks.
    mine: Vec<timeline::Item>,
}

pub struct CalendarPane {
    dir: Option<PathBuf>,
    zone: Zone,
    /// A clock that stands still, for tests.
    fixed: Option<u64>,
    now: u64,
    log: Log,
    names: Names,
    /// The folders of the known projects, favourites first.
    projects: Vec<String>,
    /// The project a block is planned on. Empty is no project.
    project: String,
    calendars: Calendars,
    shown: OneDay,
    whole: bool,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl CalendarPane {
    /// The pane on the person's own state folder. The task reads the
    /// calendars, and fetches them when their copies are old.
    pub fn new(id: u64) -> (Self, Task<Message>) {
        let mut pane = Self::open(crate::shell::store::state_dir(), Zone::system(), None);
        let read = pane.read(id, Ask::Read);
        (pane, read)
    }

    pub fn open(dir: Option<PathBuf>, zone: Zone, fixed: Option<u64>) -> Self {
        let mut pane = Self {
            dir,
            zone,
            fixed,
            now: 0,
            log: Log::default(),
            names: Names::default(),
            projects: Vec::new(),
            project: String::new(),
            calendars: Calendars::default(),
            shown: OneDay::default(),
            whole: false,
            problem: None,
        };
        pane.refresh();
        pane.go(pane.today());
        pane
    }

    /// Reads the worklog, the projects and the clock again. Another pane
    /// may have written to the worklog since.
    fn refresh(&mut self) {
        let dir = self.dir.as_deref();
        self.now = worklog::now(self.fixed);
        self.log = dir.map(Log::read).unwrap_or_default();
        self.projects = worklog::known_projects(dir);
        let turns = dir.map(ledger::read).unwrap_or_default();
        self.names = Names::all(&self.log, &turns, &self.projects);
        if !self.projects.contains(&self.project) {
            self.project = self.projects.first().cloned().unwrap_or_default();
        }
    }

    fn today(&self) -> i64 {
        self.zone.day(self.now as i64)
    }

    /// Shows a day, and works out what it has.
    fn go(&mut self, day: i64) {
        self.shown.day = day;
        self.shown.calendar = self.calendars.on_day(&self.zone, day);
        self.draw_mine();
    }

    /// Draws the entries and planned blocks of the shown day again.
    fn draw_mine(&mut self) {
        let day = self.shown.day;
        self.shown.mine = timeline::mine(&self.log, &self.names, &self.zone, day, self.now);
    }

    fn read(&mut self, id: u64, ask: Ask) -> Task<Message> {
        let done = move |read| Message::Calendar(id, CalendarMessage::Fetched(Arc::new(read)));
        self.calendars
            .read(self.dir.as_deref(), &self.zone, self.now, ask, done)
    }

    /// Reads the calendars again when that is due.
    fn read_if_due(&mut self, id: u64) -> Task<Message> {
        match self.calendars.due(self.dir.as_deref(), self.now) {
            Some(ask) => self.read(id, ask),
            None => Task::none(),
        }
    }

    /// Takes in what was read. The first reading may show that the copies
    /// are old, and then they are fetched.
    fn take(&mut self, id: u64, read: Fetched) -> Task<Message> {
        let only_read = read.failures.is_none();
        self.calendars.take(read);
        self.go(self.shown.day);
        if only_read {
            return self.read_if_due(id);
        }
        Task::none()
    }

    fn keep(&mut self, made: Result<Record, String>) {
        self.problem = worklog::keep(&mut self.log, self.dir.as_deref(), made).err();
    }

    fn act(&mut self, day: i64, act: Act) {
        match act {
            Act::Plan(minutes) => self.keep(timeline::planned(
                &self.log,
                &self.project,
                &self.zone,
                day,
                minutes,
                self.now,
            )),
            Act::Done(id) => self.keep(self.log.done(id, self.now)),
            Act::Remove(id) => self.keep(self.log.delete(id, self.now)),
            Act::Open => self.go(day),
        }
    }

    pub fn update(&mut self, id: u64, message: CalendarMessage) -> Task<Message> {
        let before = self.today();
        self.refresh();
        // A worklog pane that is open reads what was changed here.
        let changes = matches!(
            message,
            CalendarMessage::Act(..) | CalendarMessage::Fetched(_)
        );
        let task = match message {
            CalendarMessage::Tick => {
                // Midnight passed with today on show: it shows the new day.
                if self.shown.day == before && self.today() != before {
                    self.go(self.today());
                }
                self.read_if_due(id)
            }
            CalendarMessage::Fetched(read) => self.take(id, Arc::unwrap_or_clone(read)),
            CalendarMessage::Refresh if !self.calendars.fetching => self.read(id, Ask::All),
            message => {
                self.problem = None;
                match message {
                    CalendarMessage::Go(day) => self.go(day),
                    CalendarMessage::WholeDay(whole) => self.whole = whole,
                    CalendarMessage::Act(day, act) => self.act(day, act),
                    CalendarMessage::Tick
                    | CalendarMessage::Refresh
                    | CalendarMessage::Fetched(_) => {}
                }
                Task::none()
            }
        };
        self.draw_mine();
        if changes {
            return Task::batch([task, Task::done(Message::WorklogTick)]);
        }
        task
    }

    pub fn status_note(&self) -> String {
        match self.calendars.feeds.len() {
            0 => String::from("no calendar set"),
            1 => String::from("1 calendar"),
            count => format!("{count} calendars"),
        }
    }

    /// The shown day, and the buttons that move it.
    fn head(&self, id: u64) -> Element<'_, Message> {
        let chip = |name: &'static str, chosen: bool, message: Option<CalendarMessage>| {
            button(label(name).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(chosen))
                .on_press_maybe(message.map(|message| Message::Calendar(id, message)))
        };
        let (day, today) = (self.shown.day, self.today());
        let go = |day: i64| Some(CalendarMessage::Go(day));
        let refresh = (!self.calendars.fetching).then_some(CalendarMessage::Refresh);
        let whole = CalendarMessage::WholeDay(!self.whole);
        let title = text(day_label(day));
        row![
            title.size(size::SUBTITLE).font(style::ui_strong()),
            Space::new().width(Length::Fill),
            chip("From midnight", self.whole, Some(whole)),
            chip("Refresh calendars", false, refresh),
            chip("Earlier", false, go(day - 1)),
            chip("Today", day == today, go(today)),
            chip("Later", false, go(day + 1)),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let shown = &self.shown;
        let now = minute(&self.zone, shown.day, self.now as i64);
        let day = timeline::Day {
            day: shown.day,
            events: &shown.calendar.events,
            all_day: &shown.calendar.all_day,
            mine: &shown.mine,
            now: (shown.day == self.today()).then_some(now),
            whole: self.whole,
        };
        let send = move |act| Message::Calendar(id, CalendarMessage::Act(shown.day, act));
        let mut pane = column![self.head(id)].spacing(space::L);
        if let Some(problem) = &self.problem {
            pane = pane.push(
                container(label(problem.as_str()))
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::well_bad),
            );
        }
        let project = self.names.name(&self.project);
        let how = format!(
            "Click a free time to plan an hour of {project}. Nothing is written to a calendar."
        );
        let crowded = &shown.calendar.crowded;
        let notes = &self.calendars;
        let notes = notes.notes(&self.zone, self.now, crowded, "This day");
        let body = container(timeline::view(id, &day, send)).height(Length::Fill);
        let pane = pane.push(body).push(meta(how)).push(notes);
        container(pane)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([space::L, space::XL]))
            .into()
    }
}
