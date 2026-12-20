//! The calendar pane: a week or a day with the events of the calendars,
//! the hours worked and the blocks planned.
//!
//! It reads the same files as the worklog pane, through the same code, and
//! plans blocks in the same worklog. Nothing is written to a calendar.

mod links;
#[cfg(test)]
mod tests;
mod week;

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::{Space, button, column, container, responsive, row, text};
use iced::{Alignment, Element, Length, Padding, Size, Task};

use crate::shell::ledger;
use crate::shell::worklog::feeds::Secret;
use crate::shell::worklog::looks::{Change, Hue};
use crate::shell::worklog::totals::Names;
use crate::shell::worklog::zone::{Zone, day_label, week_label, week_start};
use crate::shell::worklog::{Log, Record};
use crate::style::{self, measure, size, space};

use super::Message;
use super::worklog::calendars::{Ask, Calendars, Fetched, OnDay};
use super::worklog::timeline::{self, Act, Item, minute};
use super::worklog::{self, label, meta};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Week,
    Day,
    /// The list of calendars, and the form that adds one.
    Calendars,
}

#[derive(Debug, Clone)]
pub enum CalendarMessage {
    /// Time passed, or another pane changed the worklog or the calendars.
    Tick,
    Show(View),
    /// Go to a day, and to its week.
    Go(i64),
    /// Start at midnight, or at the morning.
    WholeDay(bool),
    /// A click on a day of the timeline.
    Act(i64, Act),
    /// List the projects to plan on, or put the list away.
    Choosing(bool),
    /// In a short pane: show what the day leaves out, or put it away.
    Notes(bool),
    /// Choose the project that blocks are planned on.
    Project(String),
    /// Read the settings again and fetch every calendar.
    Refresh,
    /// The name and the private link of a calendar to add.
    Name(String),
    Link(Secret),
    Add,
    /// Take away a calendar that was added in the app.
    Remove(String),
    /// Show a calendar's events, or hide them.
    Shown(String, bool),
    /// Open the colours of a calendar, or put them away.
    Colours(Option<String>),
    /// Draw a calendar in a colour.
    Hue(String, Hue),
    /// The calendars were read, and fetched when that was asked.
    Fetched(Arc<Fetched>),
}

/// One day of the shown week.
pub struct OneDay {
    day: i64,
    calendar: OnDay,
    /// The person's own entries and planned blocks.
    mine: Vec<Item>,
    /// The events with a time and the person's own, for one track.
    items: Vec<Item>,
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
    choosing: bool,
    /// The notes under a short pane's day are open.
    noted: bool,
    calendars: Calendars,
    /// What to read when the reading that is under way ends.
    again: Option<Ask>,
    /// What is typed to add a calendar.
    form: links::Form,
    /// A calendar was added and its first fetch has not ended.
    added: bool,
    /// The calendar whose colours are open to choose from.
    colours: Option<String>,
    /// What the person chose to see. None is the week, or the way to add a
    /// calendar when there is none.
    view: Option<View>,
    /// The shown day. The week on show is the one it is in.
    day: i64,
    days: Vec<OneDay>,
    whole: bool,
    /// Why the last change was not made.
    problem: Option<String>,
}

/// The message that shows the list of calendars, for the self-test.
pub fn show_calendars() -> CalendarMessage {
    CalendarMessage::Show(View::Calendars)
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
            choosing: false,
            noted: false,
            calendars: Calendars::default(),
            again: None,
            form: links::Form::default(),
            added: false,
            colours: None,
            view: None,
            day: 0,
            days: Vec::new(),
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

    /// Shows a day, and works out what its week has.
    fn go(&mut self, day: i64) {
        self.day = day;
        let monday = week_start(day);
        let one = |day| OneDay {
            day,
            calendar: self.calendars.on_day(&self.zone, day),
            mine: Vec::new(),
            items: Vec::new(),
        };
        self.days = (monday..monday + 7).map(one).collect();
        self.draw_mine();
    }

    /// Draws the entries and planned blocks of the shown week again.
    fn draw_mine(&mut self) {
        for one in &mut self.days {
            one.mine = timeline::mine(&self.log, &self.names, &self.zone, one.day, self.now);
            one.items = one
                .calendar
                .events
                .iter()
                .chain(&one.mine)
                .cloned()
                .collect();
        }
    }

    fn read(&mut self, id: u64, ask: Ask) -> Task<Message> {
        let done = move |read| Message::Calendar(id, CalendarMessage::Fetched(Arc::new(read)));
        self.calendars
            .read(self.dir.as_deref(), &self.zone, self.now, ask, done)
    }

    /// Reads the calendars now, or once more when a reading is under way:
    /// that one began before the change.
    fn read_again(&mut self, id: u64, ask: Ask) -> Task<Message> {
        if self.calendars.fetching {
            self.again = Some(ask);
            return Task::none();
        }
        self.read(id, ask)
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
        self.go(self.day);
        if let Some(ask) = self.again.take() {
            return self.read(id, ask);
        }
        // A new calendar that was fetched is shown at once. One that
        // failed leaves the list on show, where it can be removed.
        if std::mem::take(&mut self.added) && self.calendars.failures.is_empty() {
            self.view = Some(View::Week);
        }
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
            Act::Open => {
                self.view = Some(View::Day);
                self.go(day);
            }
        }
    }

    /// What is on show in a wide pane.
    fn shown(&self) -> View {
        let none = self.calendars.known.is_empty() && !self.calendars.fetching;
        self.view.unwrap_or(match none {
            true => View::Calendars,
            false => View::Week,
        })
    }

    pub fn update(&mut self, id: u64, message: CalendarMessage) -> Task<Message> {
        // Typing changes only the form: no file is read again for a key.
        let message = match message {
            CalendarMessage::Name(name) => {
                self.form.name = name;
                return Task::none();
            }
            CalendarMessage::Link(link) => {
                self.form.link = link;
                return Task::none();
            }
            message => message,
        };
        let before = self.today();
        self.refresh();
        // A worklog pane that is open reads what was changed here.
        let changes = matches!(
            message,
            CalendarMessage::Act(..)
                | CalendarMessage::Fetched(_)
                | CalendarMessage::Shown(..)
                | CalendarMessage::Hue(..)
        );
        let task = match message {
            CalendarMessage::Tick => {
                // Midnight passed with today on show: it shows the new day.
                if self.day == before && self.today() != before {
                    self.go(self.today());
                }
                self.read_if_due(id)
            }
            CalendarMessage::Fetched(read) => self.take(id, Arc::unwrap_or_clone(read)),
            CalendarMessage::Refresh if !self.calendars.fetching => self.read(id, Ask::All),
            message => {
                self.problem = None;
                let mut task = Task::none();
                match message {
                    CalendarMessage::Add => task = self.add(id),
                    CalendarMessage::Remove(name) => task = self.remove(id, &name),
                    CalendarMessage::Shown(name, shown) => {
                        self.change_look(&name, Change::Shown(shown));
                    }
                    CalendarMessage::Colours(name) => self.colours = name,
                    CalendarMessage::Hue(name, hue) => {
                        self.change_look(&name, Change::Hue(hue));
                        self.colours = None;
                    }
                    CalendarMessage::Show(view) => self.view = Some(view),
                    CalendarMessage::Go(day) => self.go(day),
                    CalendarMessage::WholeDay(whole) => self.whole = whole,
                    CalendarMessage::Act(day, act) => self.act(day, act),
                    CalendarMessage::Choosing(choosing) => self.choosing = choosing,
                    CalendarMessage::Notes(noted) => self.noted = noted,
                    CalendarMessage::Project(project) => {
                        self.project = project;
                        self.choosing = false;
                    }
                    CalendarMessage::Tick
                    | CalendarMessage::Refresh
                    | CalendarMessage::Name(_)
                    | CalendarMessage::Link(_)
                    | CalendarMessage::Fetched(_) => {}
                }
                task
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

    /// What is on show, the buttons that move it, and the ways to see it.
    fn head(&self, id: u64, view: View, wide: bool, width: f32) -> Element<'_, Message> {
        let chip = |name: String, chosen: bool, message: Option<CalendarMessage>| {
            button(label(name).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(chosen))
                .on_press_maybe(message.map(|message| Message::Calendar(id, message)))
        };
        let (title, step) = match view {
            View::Week => (week_label(week_start(self.day)), 7),
            View::Day => (day_label(self.day), 1),
            View::Calendars => (String::from("Calendars"), 0),
        };
        let go = |name: &str, day: i64, chosen: bool| {
            chip(name.to_string(), chosen, Some(CalendarMessage::Go(day)))
        };
        let today = self.today();
        let shown = match view {
            View::Week => week_start(self.day) == week_start(today),
            View::Day | View::Calendars => self.day == today,
        };
        let title = text(title).size(size::SUBTITLE).font(style::ui_strong());
        let mut moves = row![].spacing(space::M).align_y(Alignment::Center);
        if view != View::Calendars {
            moves = moves
                .push(go("Earlier", self.day - step, false))
                .push(go("Today", today, shown))
                .push(go("Later", self.day + step, false));
        }
        let show = |name: &str, to: View, offered: bool| {
            let message = offered.then_some(CalendarMessage::Show(to));
            chip(name.to_string(), view == to, message)
        };
        let project = format!("Plan on: {}", self.names.name(&self.project));
        let choose = CalendarMessage::Choosing(!self.choosing);
        let from_midnight = CalendarMessage::WholeDay(!self.whole);
        let refresh = (!self.calendars.fetching).then_some(CalendarMessage::Refresh);
        let mut tools = row![
            show("Week", View::Week, wide),
            show("Day", View::Day, true),
            show("Calendars", View::Calendars, true),
        ]
        .spacing(space::M);
        if view != View::Calendars {
            let whole = String::from("From midnight");
            tools = tools
                .push(chip(project, self.choosing, Some(choose)))
                .push(chip(whole, self.whole, Some(from_midnight)));
        }
        let tools = tools.push(chip(String::from("Refresh calendars"), false, refresh));
        // In a narrow pane the date has a line of its own.
        let first: Element<'_, Message> = match width < measure::DATE_LINE {
            true => column![title, moves].spacing(space::S).into(),
            false => row![title, Space::new().width(Length::Fill), moves]
                .align_y(Alignment::Center)
                .into(),
        };
        let mut head = column![first, tools.wrap()].spacing(space::M);
        if self.choosing && view != View::Calendars {
            let mut projects = row![].spacing(space::S);
            for project in &self.projects {
                let choose = CalendarMessage::Project(project.clone());
                let chosen = *project == self.project;
                projects = projects.push(chip(self.names.name(project), chosen, Some(choose)));
            }
            head = head.push(if self.projects.is_empty() {
                meta("No projects yet: a block is planned under No project.")
            } else {
                projects.wrap().into()
            });
        }
        head.into()
    }

    /// The pane at a width. One too narrow for seven days shows the day.
    fn at_size(&self, id: u64, size: Size) -> Element<'_, Message> {
        let width = size.width;
        let wide = width >= measure::WEEK;
        let view = match self.shown() {
            View::Week if !wide => View::Day,
            view => view,
        };
        let now = minute(&self.zone, self.today(), self.now as i64);
        let send = move |day, act| Message::Calendar(id, CalendarMessage::Act(day, act));
        let shown = &self.days[(self.day - week_start(self.day)) as usize];
        let (body, crowded, place) = match view {
            View::Week => {
                let week = week::Week {
                    days: &self.days,
                    today: self.today(),
                    now,
                    whole: self.whole,
                };
                let mut crowded: Vec<String> = Vec::new();
                for name in self.days.iter().flat_map(|day| &day.calendar.crowded) {
                    if !crowded.contains(name) {
                        crowded.push(name.clone());
                    }
                }
                (week::view(id, &week, send), crowded, "A day of this week")
            }
            View::Day => {
                let day = timeline::Day {
                    day: shown.day,
                    events: &shown.calendar.events,
                    all_day: &shown.calendar.all_day,
                    mine: &shown.mine,
                    now: (shown.day == self.today()).then_some(now),
                    whole: self.whole,
                };
                let body = timeline::view(id, &day, move |act| send(shown.day, act));
                (body, shown.calendar.crowded.clone(), "This day")
            }
            View::Calendars => (self.calendars_view(id), Vec::new(), ""),
        };
        let project = self.names.name(&self.project);
        let mut how = format!(
            "Click a free time to plan an hour of {project}. Nothing is written to a calendar."
        );
        if view != self.shown() {
            how.push_str(" The week needs a wider pane.");
        }
        let mut pane = column![self.head(id, view, wide, width)].spacing(space::L);
        if let Some(problem) = &self.problem {
            pane = pane.push(
                container(label(problem.as_str()))
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::well_bad),
            );
        }
        let notes = self.calendars.notes(&self.zone, self.now, &crowded, place);
        let how = (view != View::Calendars).then(|| meta(how));
        let mut notes = column![how, notes].spacing(space::XXS);
        // In a short pane the notes would leave the day no room.
        if size.height < measure::CALENDAR_SHORT && view != View::Calendars {
            let words = match self.noted {
                true => "Hide the notes",
                false => "Notes on this day",
            };
            let press = button(meta(words))
                .padding(Padding::from([space::XXS, space::NONE]))
                .style(style::plain)
                .on_press(Message::Calendar(id, CalendarMessage::Notes(!self.noted)));
            notes = match self.noted {
                true => column![press, notes].spacing(space::XXS),
                false => column![press],
            };
        }
        pane.push(container(body).height(Length::Fill))
            .push(notes)
            .into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        container(responsive(move |size| self.at_size(id, size)))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([space::L, space::XL]))
            .into()
    }
}
