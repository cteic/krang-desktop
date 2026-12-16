//! The worklog pane: a timer, the hours worked on each project, and the day.
//!
//! Hours come only from what the person started, stopped or typed. What the
//! agents did is listed apart, as a count of turns, and is never added.

mod controls;
mod dayplan;
mod entries;
mod output;
mod timeline;

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger;
use crate::shell::projects::Projects;
use crate::shell::worklog::agenda::MOST_A_DAY;
use crate::shell::worklog::feeds::{self, Cached, Gaps, Loaded};
use crate::shell::worklog::import;
use crate::shell::worklog::session::{self, Request, Stored};
use crate::shell::worklog::timer::{Mode, Phase};
use crate::shell::worklog::totals::{self, AgentWork, Names, Totals, spell};
use crate::shell::worklog::zone::{DAY, Zone, clock_text, day_label};
use crate::shell::worklog::{Draft, Kind, Log, Record};
use crate::style::{self, size, space};

use super::Message;
use entries::{Field, Form};
use timeline::{Item, What};

/// A fixed time for pictures and tests, in seconds since 1970.
pub const ENV_NOW: &str = "KRANG_NOW";

#[derive(Debug, Clone)]
pub enum WorklogMessage {
    /// Time passed: a running timer has a new length.
    Tick,
    /// Choose the project the timer will run on.
    Project(String),
    /// Start, pause, resume or stop the timer, or leave a break.
    Timer(Request),
    /// Choose the mode the next block starts in.
    Mode(Mode),
    /// Today's target hours, stop time and mode.
    DayPlan(dayplan::PlanMessage),
    /// Add the sessions of the menu-bar timer that are not here yet.
    Import,
    /// The view of hours beside agent run time.
    Output(output::OutputMessage),
    /// Show another day.
    Day(i64),
    /// Open the form for a new entry on the shown day.
    Add,
    /// Open the form on a kept entry.
    Edit(u64),
    Field(Field, String),
    FormProject(String),
    Save,
    Cancel,
    Delete(u64),
    /// Start the timeline at midnight, or at the morning.
    WholeDay(bool),
    /// Plan an hour on the timer's project, from so many minutes after the
    /// shown day's midnight.
    Plan(i64),
    /// A planned block was worked as planned: make it an entry.
    Done(u64),
    /// Read the settings again and fetch every calendar.
    RefreshCalendars,
    /// The calendars were read, and fetched when that was asked.
    Fetched(Arc<Fetched>),
}

pub struct WorklogPane {
    dir: Option<PathBuf>,
    zone: Zone,
    /// A clock that stands still, for tests.
    fixed: Option<u64>,
    now: u64,
    log: Log,
    /// The open block or break, and the mode the next block starts in.
    timer: Stored,
    rest_settings: session::Settings,
    /// Why `[breaks]` in `settings.toml` was not used, when it was not.
    rest_refused: Option<String>,
    /// Today's plan, and the form that sets it.
    plan: Option<crate::shell::worklog::dayplan::Plan>,
    plan_form: Option<dayplan::PlanForm>,
    /// A file to import in place of the menu-bar timer's own, for tests.
    trath: Option<PathBuf>,
    /// What the last import did.
    imported: Option<String>,
    /// Whether the output view is on show in place of the day.
    output: bool,
    /// What git counted, and whether it is being counted now.
    git: output::Git,
    counting: bool,
    /// Both sides for the shown day and for its week.
    out_day: Vec<crate::shell::worklog::output::Row>,
    out_week: Vec<crate::shell::worklog::output::Row>,
    /// Where the last export went.
    exported: Option<String>,
    /// The folders of the known projects, favourites first.
    projects: Vec<String>,
    /// What to call each project's folder.
    names: Names,
    /// The project the timer will run on. Empty is no project.
    project: String,
    /// Why the last change was not made.
    problem: Option<String>,
    totals: Totals,
    /// The local day that is shown.
    day: i64,
    /// What the agents did on the shown day.
    agents: Vec<AgentWork>,
    form: Option<Form>,
    /// Whether `settings.toml` names a calendar.
    any_calendar: bool,
    /// Why `settings.toml` was not used for calendars, when it was not.
    refused: Option<String>,
    /// The last good copy of each calendar.
    feeds: Vec<Cached>,
    /// How many events of those copies the viewer does not read in full.
    gaps: Gaps,
    fetching: bool,
    /// When a fetch was last started, so a failing one is not retried at
    /// every tick.
    attempted: Option<u64>,
    failures: Vec<String>,
    /// The shown day's events with a time, and the titles of those without.
    events: Vec<Item>,
    all_day: Vec<String>,
    /// The calendars with more on the shown day than is drawn.
    crowded: Vec<String>,
    /// The shown day's entries, as the timeline draws them.
    mine: Vec<Item>,
    whole: bool,
}

/// What was read of the calendars off the window's thread.
#[derive(Debug, Clone, Default)]
pub struct Fetched {
    /// Each calendar that was not fetched. None when only the kept copies
    /// were read.
    failures: Option<Vec<String>>,
    /// None when the reading stopped early: what is on show stays.
    loaded: Option<Loaded>,
}

/// The message that shows the output view, for the self-test.
pub fn show_output() -> WorklogMessage {
    WorklogMessage::Output(output::OutputMessage::Show(true))
}

/// The zone the worklog counts days in: the Mac's own.
pub fn zone() -> Zone {
    Zone::system()
}

/// Fetches the calendars when asked, then reads what is kept of them.
fn fetched(dir: &std::path::Path, zone: &Zone, now: u64, fetch: bool) -> Fetched {
    // A settings file that is refused names no calendar to fetch.
    let failures = fetch.then(|| {
        let calendars = feeds::load(dir).unwrap_or_default();
        feeds::refresh(dir, &calendars, now)
    });
    Fetched {
        failures,
        loaded: Some(feeds::open(dir, zone)),
    }
}

/// How old a calendar's copy may be before it is fetched again, in seconds.
const FRESH: u64 = 15 * 60;

impl WorklogPane {
    /// The pane on the person's own state folder. The task reads the
    /// calendars, and fetches them when their copies are old.
    pub fn new(id: u64) -> (Self, Task<Message>) {
        let mut pane = Self::open(crate::shell::store::state_dir(), Zone::system(), None);
        let read = pane.calendars(id, false);
        (pane, read)
    }

    pub fn open(dir: Option<PathBuf>, zone: Zone, fixed: Option<u64>) -> Self {
        let mut pane = Self {
            dir,
            zone,
            fixed,
            now: 0,
            log: Log::default(),
            timer: Stored::default(),
            rest_settings: session::Settings::default(),
            rest_refused: None,
            plan: None,
            plan_form: None,
            trath: None,
            imported: None,
            output: false,
            git: output::Git::default(),
            counting: false,
            out_day: Vec::new(),
            out_week: Vec::new(),
            exported: None,
            projects: Vec::new(),
            names: Names::default(),
            project: String::new(),
            problem: None,
            totals: Totals::default(),
            day: 0,
            agents: Vec::new(),
            form: None,
            any_calendar: false,
            refused: None,
            feeds: Vec::new(),
            gaps: Gaps::default(),
            fetching: false,
            attempted: None,
            failures: Vec::new(),
            events: Vec::new(),
            all_day: Vec::new(),
            crowded: Vec::new(),
            mine: Vec::new(),
            whole: false,
        };
        pane.refresh();
        pane.day = pane.today();
        pane.recount();
        pane
    }

    /// Reads the worklog, the projects and the clock again. Another pane
    /// may have written to the worklog since.
    fn refresh(&mut self) {
        let set = std::env::var(ENV_NOW).ok();
        let set = set.and_then(|now| now.trim().parse().ok());
        self.now = self.fixed.or(set).unwrap_or_else(ledger::now_seconds);
        let dir = self.dir.as_deref();
        self.log = dir.map(Log::read).unwrap_or_default();
        let mut projects = dir.map(Projects::load).unwrap_or_default().list;
        projects.sort_by_key(|project| (!project.favourite, std::cmp::Reverse(project.opened)));
        self.projects = projects.into_iter().map(|project| project.path).collect();
        if !self.projects.contains(&self.project) {
            self.project = self.projects.first().cloned().unwrap_or_default();
        }
        self.read_timer();
        self.read_plan();
        self.recount();
    }

    /// Reads the timer, and leaves the open block's pauses out of every
    /// figure drawn from the worklog.
    fn read_timer(&mut self) {
        let Some(dir) = self.dir.as_deref() else {
            return;
        };
        self.timer = session::settled(session::load(dir), &self.log);
        (self.rest_settings, self.rest_refused) = session::settings(dir);
        if let Phase::Running(running) = &self.timer.timer.phase {
            let open = running
                .paused_at
                .map_or(0, |at| self.now.saturating_sub(at));
            self.log.pause(running.id, running.paused + open);
        }
    }

    /// Sends a request to the timer and reads back what it wrote.
    fn ask(&mut self, request: Request) {
        let Some(dir) = self.dir.clone() else {
            self.problem = Some(String::from("There is no folder to keep the worklog in."));
            return;
        };
        let sent = session::send(&dir, request, self.now, self.today(), &self.rest_settings);
        self.problem = sent.err();
        self.log = Log::read(&dir);
        self.read_timer();
    }

    fn today(&self) -> i64 {
        self.zone.day(self.now as i64)
    }

    /// Works out the totals and what the agents did on the shown day.
    fn recount(&mut self) {
        self.totals = totals::totals(&self.log, &self.zone, self.now);
        let turns = self.dir.as_deref().map(ledger::read).unwrap_or_default();
        self.names = Names::all(&self.log, &turns, &self.projects);
        let names = &self.names;
        self.agents = totals::agent_work(&turns, &self.projects, names, &self.zone, self.day);
        if self.output {
            self.recount_output(&turns);
        }
        let shown = totals::on_day(&self.log, Kind::Entry, &self.zone, self.day, self.now);
        let plans = totals::on_day(&self.log, Kind::Plan, &self.zone, self.day, self.now);
        let drawn = shown.iter().chain(&plans).map(|record| self.drawn(record));
        self.mine = drawn.collect();
    }

    /// Minutes from the shown day's midnight to a moment.
    fn minute(&self, moment: i64) -> i64 {
        (self.zone.wall(moment) - self.day * DAY).div_euclid(60)
    }

    fn clock(&self, moment: i64) -> String {
        clock_text(self.zone.wall(moment))
    }

    /// An entry or a planned block as the timeline draws it.
    fn drawn(&self, record: &Record) -> Item {
        let (start, end) = (record.start as i64, record.end.unwrap_or(self.now) as i64);
        let length = spell(record.seconds(self.now));
        let span = format!("{} to {}", self.clock(start), self.clock(end));
        let (what, note) = match (record.kind, record.end) {
            // Short, because the block also holds two buttons.
            (Kind::Plan, _) => (What::Planned(record.id), format!("Plan {span}")),
            (Kind::Entry, Some(_)) => (What::Worked, format!("{span} · worked {length}")),
            (Kind::Entry, None) => {
                let since = self.clock(start);
                (What::Worked, format!("since {since} · timer running"))
            }
        };
        Item {
            what,
            title: self.names.name(&record.project),
            note,
            start: self.minute(start),
            end: self.minute(end),
        }
    }

    /// A planned hour on the timer's project. It is cut at midnight.
    fn plan(&self, minutes: i64) -> Result<Record, String> {
        let minutes = (minutes - minutes.rem_euclid(15)).clamp(0, 24 * 60 - 15);
        let end = (minutes + 60).min(24 * 60);
        let moment = |minutes: i64| self.zone.moment(self.day * DAY + minutes * 60) as u64;
        let draft = Draft {
            project: self.project.clone(),
            start: moment(minutes),
            end: moment(end),
            note: String::new(),
        };
        self.log.add(Kind::Plan, draft, self.now)
    }

    /// Works out what the calendars have on the shown day.
    fn agenda(&mut self) {
        (self.events, self.all_day) = (Vec::new(), Vec::new());
        self.crowded.clear();
        for cached in &self.feeds {
            let on_day = cached.feed.on_day(&self.zone, self.day);
            if on_day.len() >= MOST_A_DAY {
                self.crowded.push(cached.name.clone());
            }
            for shown in on_day {
                if shown.all_day {
                    self.all_day
                        .push(format!("{} · {}", shown.title, cached.name));
                    continue;
                }
                let (start, end) = (self.clock(shown.start), self.clock(shown.end));
                // A zone that was not converted comes before the calendar's
                // name, where a narrow block still shows it.
                let zone = shown.unconverted.as_deref();
                let zone = zone.map(|zone| format!(" {zone} time, not converted"));
                let zone = zone.unwrap_or_default();
                let note = format!("{start} to {end}{zone} · {}", cached.name);
                self.events.push(Item {
                    what: What::Event,
                    title: shown.title,
                    note,
                    start: self.minute(shown.start),
                    end: self.minute(shown.end),
                });
            }
        }
    }

    /// Fetches the calendars when any copy is missing or old, and no fetch
    /// was started lately.
    fn fetch_if_old(&mut self, id: u64) -> Task<Message> {
        let fresh = |at: Option<u64>| at.is_some_and(|at| self.now.saturating_sub(at) < FRESH);
        let old = self.feeds.iter().any(|cached| !fresh(cached.fetched));
        if !old || self.fetching || fresh(self.attempted) {
            return Task::none();
        }
        self.calendars(id, true)
    }

    /// Reads the settings and the calendars' kept copies, after fetching
    /// every calendar when that is asked. All of it is off the window's
    /// thread: a calendar can be 20 MB long.
    fn calendars(&mut self, id: u64, fetch: bool) -> Task<Message> {
        let Some(dir) = self.dir.clone() else {
            return Task::none();
        };
        self.fetching = true;
        if fetch {
            self.attempted = Some(self.now);
        }
        let (zone, now) = (self.zone.clone(), self.now);
        let read = move || fetched(&dir, &zone, now, fetch);
        Task::perform(
            async move {
                let read = tokio::task::spawn_blocking(read).await;
                read.unwrap_or_else(|_| Fetched {
                    failures: Some(vec![String::from("the fetch stopped early")]),
                    loaded: None,
                })
            },
            move |read| Message::Worklog(id, WorklogMessage::Fetched(Arc::new(read))),
        )
    }

    /// Takes in what was read. The first reading may show that the copies
    /// are old, and then they are fetched.
    fn take_calendars(&mut self, id: u64, read: Fetched) -> Task<Message> {
        self.fetching = false;
        if let Some(loaded) = read.loaded {
            self.refused = loaded.refused;
            self.any_calendar = !loaded.calendars.is_empty();
            self.feeds = loaded.feeds;
            self.gaps = loaded.gaps;
            self.agenda();
        }
        match read.failures {
            Some(failures) => {
                self.failures = failures;
                Task::none()
            }
            None => self.fetch_if_old(id),
        }
    }

    /// Reads the menu-bar timer's log and keeps each session that is not
    /// here yet as an entry. The file is read only on this request.
    fn import(&mut self) {
        let Some(dir) = self.dir.clone() else {
            self.problem = Some(String::from("There is no folder to keep the worklog in."));
            return;
        };
        let file = self.trath.clone().or_else(import::file);
        let Some(text) = file.and_then(|file| std::fs::read_to_string(file).ok()) else {
            let missing = "No Tráth log was found at ~/Library/Application Support/ie.cteic.trath/sessions.jsonl.";
            self.imported = Some(String::from(missing));
            return;
        };
        let (records, counts) = import::records(&text, &self.log, &self.projects, self.now);
        for record in records {
            if let Err(error) = self.log.keep(&dir, record) {
                let kind = error.kind();
                self.problem = Some(format!("The worklog could not be written: {kind}."));
                return;
            }
        }
        self.imported = Some(counts.words());
    }

    /// Keeps what the form says, as a new entry or as a correction.
    fn save(&mut self) {
        let Some(form) = &self.form else {
            return;
        };
        let made = form.draft(&self.zone).and_then(|draft| match form.editing {
            Some(id) => self.log.change(id, draft, self.now),
            None => self.log.add(Kind::Entry, draft, self.now),
        });
        self.keep(made);
        // A form that was refused stays open with what was typed.
        if self.problem.is_none() {
            self.form = None;
        }
    }

    /// Writes a change to the worklog, or says why it was not made.
    fn keep(&mut self, made: Result<Record, String>) {
        let kept = made.and_then(|record| {
            let dir = self
                .dir
                .as_deref()
                .ok_or("There is no folder to keep the worklog in.")?;
            let kept = self.log.keep(dir, record);
            kept.map_err(|error| format!("The worklog could not be written: {}.", error.kind()))
        });
        self.problem = kept.err();
    }

    pub fn update(&mut self, id: u64, message: WorklogMessage) -> Task<Message> {
        // Typing in the form changes only the form: no file is read again
        // for a key.
        let message = match (message, &mut self.form) {
            (WorklogMessage::Field(field, value), Some(form)) => {
                form.set(field, value);
                return Task::none();
            }
            (WorklogMessage::FormProject(project), Some(form)) => {
                form.project = project;
                return Task::none();
            }
            (message, _) => message,
        };
        if self.plan_typed(&message) {
            return Task::none();
        }
        let problem = self.problem.take();
        let before = self.today();
        self.refresh();
        let mut task = Task::none();
        match message {
            // The last problem stays until the person does something.
            WorklogMessage::Tick => {
                self.problem = problem;
                // Midnight passed with today on show: it shows the new day,
                // so an entry is not added to yesterday by mistake.
                if self.day == before && self.today() != before {
                    self.day = self.today();
                    self.agenda();
                }
                task = self.fetch_if_old(id);
            }
            WorklogMessage::WholeDay(whole) => self.whole = whole,
            WorklogMessage::Plan(minutes) => self.keep(self.plan(minutes)),
            WorklogMessage::Done(id) => self.keep(self.log.done(id, self.now)),
            WorklogMessage::RefreshCalendars => {
                if !self.fetching {
                    task = self.calendars(id, true);
                }
            }
            WorklogMessage::Fetched(read) => {
                task = self.take_calendars(id, Arc::unwrap_or_clone(read));
            }
            WorklogMessage::Project(project) => self.project = project,
            WorklogMessage::DayPlan(message) => self.plan_message(message),
            WorklogMessage::Import => self.import(),
            WorklogMessage::Output(message) => task = self.output_message(id, message),
            WorklogMessage::Timer(request) => self.ask(request),
            WorklogMessage::Mode(mode) => {
                self.problem = self
                    .dir
                    .as_deref()
                    .and_then(|dir| session::choose(dir, mode).err());
                self.read_timer();
            }
            WorklogMessage::Day(day) => {
                self.day = day;
                self.agenda();
            }
            WorklogMessage::Add => self.form = Some(Form::new(&self.project, self.day)),
            WorklogMessage::Edit(id) => {
                self.form = self.log.get(id).map(|entry| Form::of(entry, &self.zone));
            }
            WorklogMessage::Field(..) | WorklogMessage::FormProject(_) => {}
            WorklogMessage::Save => self.save(),
            WorklogMessage::Cancel => self.form = None,
            WorklogMessage::Delete(id) => {
                self.keep(self.log.delete(id, self.now));
                self.form = None;
            }
        }
        self.recount();
        Task::batch([task, self.count_if_stale(id)])
    }

    pub fn context(&self) -> String {
        String::from("hours, and the day's calendar")
    }

    pub fn status_note(&self) -> String {
        format!("{} today", spell(self.totals.today))
    }

    /// The shown day, and the buttons that move it.
    fn head(&self, id: u64) -> Element<'_, Message> {
        let today = self.today();
        let refresh = Message::Worklog(id, WorklogMessage::RefreshCalendars);
        let go = |name: &'static str, day: i64, chosen: bool| {
            button(label(name).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(chosen))
                .on_press(Message::Worklog(id, WorklogMessage::Day(day)))
        };
        row![
            text(day_label(self.day))
                .size(size::SUBTITLE)
                .font(style::ui_strong()),
            Space::new().width(Length::Fill),
            button(label("Output").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.output))
                .on_press(Message::Worklog(
                    id,
                    WorklogMessage::Output(output::OutputMessage::Show(!self.output))
                )),
            button(label("From midnight").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.whole))
                .on_press(Message::Worklog(id, WorklogMessage::WholeDay(!self.whole))),
            button(label("Refresh calendars").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::quiet)
                .on_press_maybe((!self.fetching).then_some(refresh)),
            go("Previous day", self.day - 1, false),
            go("Today", today, self.day == today),
            go("Next day", self.day + 1, false),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
    }

    /// The shown day's entries, the form, and why a change was refused.
    fn entries(&self, id: u64) -> Element<'_, Message> {
        let shown = totals::on_day(&self.log, Kind::Entry, &self.zone, self.day, self.now);
        let editing = self.form.as_ref().and_then(|form| form.editing);
        let add = label("Add an entry").wrapping(text::Wrapping::None);
        let add = button(add.style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::secondary)
            .on_press(Message::Worklog(id, WorklogMessage::Add));
        let import = label("Import from Tráth").wrapping(text::Wrapping::None);
        let import = button(import.style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::quiet)
            .on_press(Message::Worklog(id, WorklogMessage::Import));
        let head = row![
            heading("Entries", "timed or typed"),
            Space::new().width(Length::Fill),
            import,
            add
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let list = entries::list(id, &shown, &self.names, &self.zone, self.now, editing);
        let mut entries = column![head, list].spacing(space::M);
        if let Some(imported) = &self.imported {
            entries = entries.push(meta(imported.as_str()));
        }
        if let Some(problem) = &self.problem {
            entries = entries.push(
                container(label(problem.as_str()))
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::well_bad),
            );
        }
        if let Some(form) = &self.form {
            entries = entries.push(form.view(id, &self.projects, &self.names));
        }
        entries.into()
    }

    fn hours(&self) -> Element<'_, Message> {
        let totals = &self.totals;
        let tiles = row![
            tile("Today", spell(totals.today)),
            tile("This week", spell(totals.week)),
        ]
        .spacing(space::M);
        let mut table = column![cells(
            meta("Project"),
            number_head("Today"),
            number_head("This week")
        )]
        .spacing(space::S);
        for hours in &totals.projects {
            table = table.push(cells(
                label(self.names.name(&hours.project)).into(),
                number(spell(hours.today)),
                number(spell(hours.week)),
            ));
        }
        let source = "your entries and the timer, weeks from Monday";
        let mut hours = column![heading("Hours", source), tiles].spacing(space::M);
        if !totals.projects.is_empty() {
            hours = hours.push(table);
        }
        hours.into()
    }

    /// What the agents did on the shown day. It is a count of turns: the
    /// ledger does not say how long a turn ran.
    fn agents(&self) -> Element<'_, Message> {
        let source = "turns counted from the token ledger, never added to your hours";
        let mut agents = column![heading("Agents", source)].spacing(space::S);
        for work in &self.agents {
            let (first, last) = (work.first as i64, work.last as i64);
            let span = if first == last {
                format!("at {}", clock_text(self.zone.wall(first)))
            } else {
                let (first, last) = (self.zone.wall(first), self.zone.wall(last));
                format!("between {} and {}", clock_text(first), clock_text(last))
            };
            let turns = if work.turns == 1 { "turn" } else { "turns" };
            agents = agents.push(label(format!(
                "{}: {} {turns} ended {span}",
                work.project, work.turns
            )));
        }
        agents.into()
    }

    pub fn scroll_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("worklog-{id}"))
    }

    /// What is known about each calendar: when it was fetched, what
    /// failed, and what the viewer does not read. It never shows a link.
    fn calendar_notes(&self) -> Element<'_, Message> {
        let mut notes = column![].spacing(space::XXS);
        if let Some(refused) = &self.refused {
            notes = notes.push(meta(format!("Calendars are off: {refused}.")));
        } else if !self.any_calendar && !self.fetching {
            let how = "No calendar is set. Name one under [[calendars]] in settings.toml: see docs/worklog.md.";
            notes = notes.push(meta(how));
        }
        let mut fetched = Vec::new();
        for cached in &self.feeds {
            fetched.push(match cached.fetched.map(|at| at as i64) {
                Some(at) if self.zone.day(at) == self.today() => {
                    format!("{} fetched {}", cached.name, self.clock(at))
                }
                Some(at) => {
                    let day = day_label(self.zone.day(at));
                    format!("{} fetched {day} {}", cached.name, self.clock(at))
                }
                None => format!("{} not fetched yet", cached.name),
            });
        }
        if self.fetching {
            fetched.push(String::from("fetching now"));
        }
        if !fetched.is_empty() {
            notes = notes.push(meta(format!("{}.", fetched.join(", "))));
        }
        if !self.failures.is_empty() {
            let failed = self.failures.join(". ");
            notes = notes.push(meta(format!(
                "Not fetched: {failed}. The last good copy is shown."
            )));
        }
        let Gaps {
            rules,
            zones,
            starts,
        } = self.gaps;
        if rules > 0 {
            notes = notes.push(meta(format!(
                "Repeating events with a rule this app does not read: {rules}. Only the first time of each is shown."
            )));
        }
        if zones > 0 {
            notes = notes.push(meta(format!(
                "Events in another time zone, not converted: {zones}. Each is drawn at its own clock time and names its zone."
            )));
        }
        if !self.crowded.is_empty() {
            let names = self.crowded.join(", ");
            notes = notes.push(meta(format!(
                "This day is full. At most {MOST_A_DAY} events of one calendar are drawn: {names}."
            )));
        }
        if starts > 0 {
            notes = notes.push(meta(format!(
                "Events left out because their start could not be read: {starts}."
            )));
        }
        notes.into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        if self.output {
            return container(column![self.head(id), self.output_view(id)].spacing(space::XL))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([space::L, space::XL]))
                .into();
        }
        let mut side = column![
            self.timer(id),
            self.day_plan(id),
            self.entries(id),
            self.hours()
        ]
        .spacing(space::HUGE);
        if !self.agents.is_empty() {
            side = side.push(self.agents());
        }
        let side = scrollable(container(side).padding(Padding::default().right(space::XL)))
            .id(Self::scroll_id(id))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill);
        let today = self.day == self.today();
        let day = timeline::Day {
            events: &self.events,
            all_day: &self.all_day,
            mine: &self.mine,
            now: today.then(|| self.minute(self.now as i64)),
            whole: self.whole,
        };
        let project = self.names.name(&self.project);
        let how = format!(
            "Click a free time under Your hours and plan to plan an hour of {project}. A planned block counts for nothing until it is done, and nothing is written to a calendar."
        );
        let day =
            column![timeline::view(id, &day), meta(how), self.calendar_notes()].spacing(space::M);
        let columns = row![
            container(day).width(Length::FillPortion(5)),
            container(side).width(Length::FillPortion(4)),
        ]
        .spacing(space::HUGE);
        container(column![self.head(id), columns].spacing(space::XL))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([space::L, space::XL]))
            .into()
    }
}

fn lines(count: usize) -> String {
    match count {
        1 => String::from("1 line"),
        count => format!("{count} lines"),
    }
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn meta<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(words).size(size::META).style(style::muted).into()
}

/// A section's name, and where its figures come from.
fn heading<'a>(title: &'a str, source: &'a str) -> Element<'a, Message> {
    let title = text(title).size(size::HEADING).font(style::ui_strong());
    row![title, meta(source)]
        .spacing(space::L)
        .align_y(Alignment::End)
        .into()
}

fn tile<'a>(name: &'a str, value: String) -> Element<'a, Message> {
    let words = column![meta(name), text(value).size(size::SUBTITLE)];
    container(words.spacing(space::XS))
        .padding(Padding::from([space::L, space::XL]))
        .width(Length::Fill)
        .style(style::well(true))
        .into()
}

fn number_head<'a>(name: &'a str) -> Element<'a, Message> {
    container(meta(name))
        .width(Length::Fill)
        .align_x(Alignment::End)
        .into()
}

fn number<'a>(words: String) -> Element<'a, Message> {
    label(words)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

/// A table row: a wide name, then two figures.
fn cells<'a>(
    name: Element<'a, Message>,
    today: Element<'a, Message>,
    week: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        container(name).width(Length::FillPortion(3)),
        container(today).width(Length::FillPortion(1)),
        container(week).width(Length::FillPortion(1)),
    ]
    .spacing(space::L)
    .align_y(Alignment::Center)
    .into()
}

/// These tests lay the pane out without a window, with iced's own test
/// simulator, and write to a folder of their own.
#[cfg(test)]
pub(super) mod tests {
    use iced_test::simulator;

    use super::*;

    pub const PANE: u64 = 4;
    /// 09:00 UTC on Monday 2 March 2026.
    pub const MONDAY: u64 = 1_772_442_000;

    /// A pane on a new folder with two made-up projects, at 09:00 on a
    /// Monday in UTC.
    pub fn pane(name: &str) -> WorklogPane {
        let dir = std::env::temp_dir().join(format!("krang-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let projects = r#"{"list":[{"path":"/Users/demo/src/tide-times","opened":5},
            {"path":"/Users/demo/src/demo-api","favourite":true,"opened":1}]}"#;
        std::fs::write(dir.join("projects.json"), projects).unwrap();
        WorklogPane::open(Some(dir), Zone::fixed("UTC", 0), Some(MONDAY))
    }

    pub fn shows(pane: &WorklogPane, words: &str) -> bool {
        simulator(pane.view(PANE)).find(words).is_ok()
    }

    /// Clicks the text that reads `words` and gives the pane what it sent.
    pub fn click(pane: &mut WorklogPane, words: &str) {
        let mut ui = simulator(pane.view(PANE));
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(!sent.is_empty(), "{words:?} sent nothing");
        for message in sent {
            if let Message::Worklog(PANE, message) = message {
                let _ = pane.update(PANE, message);
            }
        }
    }

    /// Types into a field of the form, a key at a time as a person does.
    pub fn type_in(pane: &mut WorklogPane, field: Field, words: &str) {
        for key in words.chars() {
            let mut ui = simulator(pane.view(PANE));
            assert!(ui.click(field.id(PANE)).is_ok(), "no field {field:?}");
            ui.typewrite(&key.to_string());
            for message in ui.into_messages() {
                if let Message::Worklog(PANE, message) = message {
                    let _ = pane.update(PANE, message);
                }
            }
        }
    }

    fn lines_kept(pane: &WorklogPane) -> usize {
        let file = crate::shell::worklog::file(pane.dir.as_deref().unwrap());
        std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .count()
    }

    #[test]
    fn an_entry_is_typed_corrected_and_deleted_without_losing_a_line() {
        let mut pane = pane("entry");
        assert!(shows(&pane, "Mon 2 Mar 2026"));
        assert!(shows(&pane, "No entries on this day."));
        click(&mut pane, "Add an entry");
        // The day is filled in. A form that does not read is refused, stays
        // open with what was typed, and keeps nothing.
        type_in(&mut pane, Field::Start, "7:15");
        type_in(&mut pane, Field::End, "7:00");
        click(&mut pane, "Save");
        assert!(shows(&pane, "The end is not after the start."));
        assert_eq!((lines_kept(&pane), pane.totals.today), (0, 0));

        let _ = pane.update(
            PANE,
            WorklogMessage::Field(Field::End, String::from("1h30")),
        );
        type_in(&mut pane, Field::Note, "import fix");
        click(&mut pane, "tide-times");
        click(&mut pane, "Save");
        assert!(pane.form.is_none() && pane.problem.is_none());
        assert!(shows(&pane, "07:15 to 08:45"));
        assert!(shows(&pane, "import fix"));
        assert_eq!(pane.status_note(), "1 h 30 min today");

        // A correction is a second line with the same id.
        click(&mut pane, "Edit");
        assert!(shows(&pane, "Correct an entry"));
        let _ = pane.update(
            PANE,
            WorklogMessage::Field(Field::End, String::from("8:00")),
        );
        click(&mut pane, "Save");
        assert!(shows(&pane, "07:15 to 08:00"));
        assert_eq!((lines_kept(&pane), pane.totals.today), (2, 2700));
        assert_eq!(pane.log.entries().count(), 1);

        // A deletion is a third line. Nothing was overwritten.
        click(&mut pane, "Edit");
        click(&mut pane, "Delete");
        assert!(shows(&pane, "No entries on this day."));
        assert_eq!((lines_kept(&pane), pane.totals.today), (3, 0));
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn a_made_up_log_of_the_menu_bar_timer_is_imported_once() {
        let mut pane = pane("import");
        let dir = pane.dir.clone().unwrap();
        // The file is always a made-up one here, never the person's own.
        pane.trath = Some(dir.join("sessions.jsonl"));
        click(&mut pane, "Import from Tráth");
        assert!(shows(
            &pane,
            "No Tráth log was found at ~/Library/Application Support/ie.cteic.trath/sessions.jsonl."
        ));
        std::fs::write(dir.join("sessions.jsonl"), import::tests::MADE_UP).unwrap();
        click(&mut pane, "Import from Tráth");
        assert!(shows(
            &pane,
            "Imported 3 sessions from Tráth. 2 lines could not be read."
        ));
        // A Pomodoro of 25 minutes that took 35 on the clock.
        assert!(shows(&pane, "09:00 to 09:35") && shows(&pane, "25 min"));
        assert!(shows(&pane, "Write retry tests") && shows(&pane, "billing: Invoices"));
        assert_eq!(pane.totals.today, 1500 + 5400 + 600);
        click(&mut pane, "Import from Tráth");
        assert!(shows(
            &pane,
            "Imported 0 sessions from Tráth. 3 sessions already here. 2 lines could not be read."
        ));
        assert_eq!((lines_kept(&pane), pane.log.entries().count()), (3, 3));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_day_shows_its_own_entries_and_the_form_starts_on_it() {
        let mut pane = pane("days");
        click(&mut pane, "Previous day");
        assert!(shows(&pane, "Sun 1 Mar 2026"));
        click(&mut pane, "Add an entry");
        let _ = pane.update(
            PANE,
            WorklogMessage::Field(Field::Start, String::from("22:00")),
        );
        // Three hours from 22:00 run past midnight into Monday.
        let _ = pane.update(PANE, WorklogMessage::Field(Field::End, String::from("3h")));
        click(&mut pane, "Save");
        assert!(shows(&pane, "22:00 to 01:00"));
        // Sunday is last week: only Monday's hour is in this week.
        assert_eq!((pane.totals.today, pane.totals.week), (3600, 3600));
        click(&mut pane, "Today");
        assert!(shows(&pane, "22:00 to 01:00"), "it touches Monday too");
        click(&mut pane, "Edit");
        let form = pane.form.clone().unwrap();
        assert_eq!(
            form.draft(&pane.zone).map(|draft| draft.end - draft.start),
            Ok(10_800)
        );
        click(&mut pane, "Cancel");
        click(&mut pane, "Next day");
        assert!(shows(&pane, "Tue 3 Mar 2026"));
        assert!(shows(&pane, "No entries on this day."));
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn projects_in_folders_with_one_name_are_told_apart_everywhere() {
        let mut pane = pane("alike");
        let dir = pane.dir.clone().unwrap();
        let projects = r#"{"list":[{"path":"/Users/demo/src/tide-times/web","opened":5},
            {"path":"/Users/demo/src/demo-api/web","favourite":true,"opened":1}]}"#;
        std::fs::write(dir.join("projects.json"), projects).unwrap();
        let entry = |id: u64, name: &str, hours: u64| {
            format!(
                "{{\"id\":{id},\"project\":\"/Users/demo/src/{name}/web\",\"start\":{},\"end\":{MONDAY}}}\n",
                MONDAY - hours * 3600
            )
        };
        let entries = [entry(1, "tide-times", 1), entry(2, "demo-api", 2)].concat();
        std::fs::write(crate::shell::worklog::file(&dir), entries).unwrap();
        let _ = pane.update(PANE, WorklogMessage::Tick);
        // Nothing on the pane reads only "web": no button, entry or total.
        assert!(shows(&pane, "tide-times/web") && shows(&pane, "demo-api/web"));
        assert!(!shows(&pane, "web"));
        click(&mut pane, "Add an entry");
        assert!(!shows(&pane, "web"));
        click(&mut pane, "Output");
        assert!(shows(&pane, "demo-api/web") && !shows(&pane, "web"));
        click(&mut pane, "Export this day as Markdown");
        let file = dir.join("exports/worklog-2026-03-02.md");
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("| tide-times/web |") && !text.contains("| web |"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pane_left_open_over_midnight_moves_to_the_new_day() {
        let mut pane = pane("overnight");
        pane.fixed = Some(MONDAY + 86_400);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(shows(&pane, "Tue 3 Mar 2026"));
        click(&mut pane, "Add an entry");
        for (field, words) in [(Field::Start, "8:00"), (Field::End, "1h")] {
            let _ = pane.update(PANE, WorklogMessage::Field(field, words.into()));
        }
        click(&mut pane, "Save");
        assert_eq!(pane.totals.today, 3600);
        // A day the person chose stays.
        click(&mut pane, "Previous day");
        pane.fixed = Some(MONDAY + 2 * 86_400);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(shows(&pane, "Mon 2 Mar 2026"));
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    const FEED: &str = "BEGIN:VCALENDAR\n\
BEGIN:VEVENT\nSUMMARY:Stand-up\nDTSTART:20260302T093000Z\nDTEND:20260302T094500Z\nRRULE:FREQ=DAILY;COUNT=2\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Supplier call\nDTSTART;TZID=Asia/Tokyo:20260302T180000\nDURATION:PT1H\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Bank holiday\nDTSTART;VALUE=DATE:20260303\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Rent due\nDTSTART;VALUE=DATE:20260302\nRRULE:FREQ=MONTHLY\nEND:VEVENT\n\
END:VCALENDAR\n";

    /// Does what the window does off its thread.
    fn read(pane: &mut WorklogPane, fetch: bool) {
        let dir = pane.dir.clone().unwrap();
        let read = fetched(&dir, &pane.zone, pane.now, fetch);
        let _ = pane.update(PANE, WorklogMessage::Fetched(Arc::new(read)));
    }

    /// Names a made-up calendar in the pane's settings and fetches it from
    /// a file in the pane's own folder, as the window does off its thread.
    fn fetch(pane: &mut WorklogPane) {
        let dir = pane.dir.clone().unwrap().canonicalize().unwrap();
        std::fs::write(dir.join("made-up.ics"), FEED).unwrap();
        let link = format!("file://{}/made-up.ics", dir.display());
        let settings = format!("[[calendars]]\nname = \"Work\"\nurl = \"{link}\"\n");
        std::fs::write(dir.join("settings.toml"), settings).unwrap();
        read(pane, true);
    }

    #[test]
    fn the_day_shows_the_calendars_events_and_says_what_it_did_not_read() {
        let mut pane = pane("calendar");
        assert!(shows(
            &pane,
            "No calendar is set. Name one under [[calendars]] in settings.toml: see docs/worklog.md."
        ));
        fetch(&mut pane);
        assert!(shows(&pane, "Work fetched 09:00."));
        assert!(shows(&pane, "Stand-up"));
        assert!(shows(&pane, "Rent due · Work"), "a whole-day event");
        // The stand-up is 45 points tall: too short for its second line.
        assert!(shows(
            &pane,
            "18:00 to 19:00 Asia/Tokyo time, not converted · Work"
        ));
        assert!(shows(
            &pane,
            "Repeating events with a rule this app does not read: 1. Only the first time of each is shown."
        ));
        assert!(shows(
            &pane,
            "Events in another time zone, not converted: 1. Each is drawn at its own clock time and names its zone."
        ));

        click(&mut pane, "Next day");
        assert!(shows(&pane, "Stand-up"), "the second of two days");
        assert!(shows(&pane, "Bank holiday · Work"));
        assert!(!shows(&pane, "Supplier call") && !shows(&pane, "Rent due · Work"));
        click(&mut pane, "Next day");
        assert!(!shows(&pane, "Stand-up"), "the count of two is used up");
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn opening_the_pane_waits_for_no_calendar_and_a_crash_takes_none_away() {
        let mut old = pane("threads");
        fetch(&mut old);
        let (dir, now) = (old.dir.clone(), Some(MONDAY));
        let mut pane = WorklogPane::open(dir.clone(), Zone::fixed("UTC", 0), now);
        assert!(pane.feeds.is_empty(), "nothing was read yet");
        read(&mut pane, false);
        assert!(shows(&pane, "Stand-up") && !pane.fetching, "a fresh copy");
        let stopped = Fetched {
            failures: Some(vec![String::from("the fetch stopped early")]),
            loaded: None,
        };
        let _ = pane.update(PANE, WorklogMessage::Fetched(Arc::new(stopped)));
        assert!(shows(&pane, "Stand-up"));

        // A day with more than can be drawn says so.
        let event = "BEGIN:VEVENT\nSUMMARY:Busy\nDTSTART;VALUE=DATE:20260302\nEND:VEVENT\n";
        let busy = format!("BEGIN:VCALENDAR\n{}END:VCALENDAR\n", event.repeat(300));
        let dir = dir.unwrap();
        std::fs::write(dir.join("made-up.ics"), busy).unwrap();
        read(&mut pane, true);
        assert!(shows(
            &pane,
            "This day is full. At most 200 events of one calendar are drawn: Work."
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_fetch_keeps_the_last_copy_and_no_note_holds_the_link() {
        let mut pane = pane("offline");
        fetch(&mut pane);
        let dir = pane.dir.clone().unwrap().canonicalize().unwrap();
        // The source goes away. An hour later the copy is old.
        std::fs::remove_file(dir.join("made-up.ics")).unwrap();
        pane.fixed = Some(MONDAY + 3600);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(pane.fetching, "an old copy is fetched again");
        read(&mut pane, true);
        assert!(shows(
            &pane,
            "Not fetched: Work: the file could not be read. The last good copy is shown."
        ));
        assert!(shows(&pane, "Work fetched 09:00."));
        assert!(shows(&pane, "Stand-up"));

        // A settings file that does not parse turns calendars off, and the
        // reason names a line and never the link.
        let broken = format!(
            "[[calendars]]\nname = \"Work\"\nurl = \"file://{}/made-up.ics\n",
            dir.display()
        );
        std::fs::write(dir.join("settings.toml"), broken).unwrap();
        let _ = pane.update(PANE, WorklogMessage::RefreshCalendars);
        assert!(pane.fetching && shows(&pane, "Stand-up"));
        read(&mut pane, true);
        assert!(shows(
            &pane,
            "Calendars are off: settings.toml is not valid TOML near line 3."
        ));
        assert!(!shows(&pane, "Stand-up") && !pane.fetching);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Clicks the free slot that starts at a time on the shown day.
    fn click_slot(pane: &mut WorklogPane, minutes: i64) {
        let mut ui = simulator(pane.view(PANE));
        let slot = timeline::slot_id(PANE, minutes);
        assert!(ui.click(slot).is_ok(), "no slot at {minutes} minutes");
        let sent: Vec<Message> = ui.into_messages().collect();
        for message in sent {
            if let Message::Worklog(PANE, message) = message {
                let _ = pane.update(PANE, message);
            }
        }
    }

    #[test]
    fn a_free_slot_plans_an_hour_that_counts_only_once_it_is_done() {
        let mut pane = pane("plan");
        // 11:15: slots are a quarter of an hour, and a block is an hour.
        click_slot(&mut pane, 11 * 60 + 15);
        assert!(shows(&pane, "Plan 11:15 to 12:15"));
        assert_eq!(pane.log.plans().count(), 1);
        assert_eq!(pane.totals.week, 0, "a plan is not hours");
        assert!(shows(&pane, "No entries on this day."));
        // The plan is on the chosen project, and on the shown day.
        let plan = pane.log.plans().next().cloned().unwrap();
        assert_eq!(plan.project, "/Users/demo/src/demo-api");
        assert_eq!(
            (plan.start, plan.end),
            (MONDAY + 8100, Some(MONDAY + 11_700))
        );

        // A second plan, removed again: both stay in the file.
        click(&mut pane, "tide-times");
        click_slot(&mut pane, 15 * 60);
        assert_eq!(pane.log.plans().count(), 2);
        let _ = pane.update(PANE, WorklogMessage::Delete(plan.id + 1));
        assert!(!shows(&pane, "Plan 15:00 to 16:00"));

        click(&mut pane, "Done");
        assert!(!shows(&pane, "Plan 11:15 to 12:15"));
        assert!(shows(&pane, "11:15 to 12:15 · worked 1 h"));
        assert!(shows(&pane, "11:15 to 12:15"), "it is in the day's entries");
        assert_eq!((pane.log.plans().count(), pane.totals.week), (0, 3600));
        assert_eq!(lines_kept(&pane), 4);

        // A block is not a free slot: a click on it plans nothing more.
        let mut ui = simulator(pane.view(PANE));
        assert!(ui.click("11:15 to 12:15 · worked 1 h").is_ok());
        assert_eq!(ui.into_messages().count(), 0);
        // The last quarter of the day is cut at midnight.
        let _ = pane.update(PANE, WorklogMessage::Plan(23 * 60 + 50));
        let late = pane.log.plans().next().cloned().unwrap();
        assert_eq!(late.seconds(0), 900);
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn worked_time_is_drawn_on_the_timeline_beside_the_calendar() {
        let mut pane = pane("drawn");
        click(&mut pane, "Start");
        let dir = pane.dir.clone().unwrap();
        session::tests::pass(&dir, MONDAY + 5400, &pane.rest_settings);
        pane.fixed = Some(MONDAY + 5400);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(shows(&pane, "since 09:00 · timer running"));
        click(&mut pane, "Stop");
        assert!(shows(&pane, "09:00 to 10:30 · worked 1 h 30 min"));
        assert_eq!((pane.mine[0].start, pane.mine[0].end), (540, 630));
        // The timeline starts at 07:00 until it is asked for the whole day.
        assert!(shows(&pane, "07:00") && !shows(&pane, "06:00"));
        click(&mut pane, "From midnight");
        assert!(shows(&pane, "00:00") && shows(&pane, "06:00"));
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn the_timer_starts_on_the_chosen_project_and_stops_into_the_totals() {
        let mut pane = pane("timer");
        // The favourite comes first and is chosen.
        assert_eq!(pane.project, "/Users/demo/src/demo-api");
        assert_eq!(pane.status_note(), "0 min today");
        click(&mut pane, "tide-times");
        click(&mut pane, "Start");
        assert!(shows(&pane, "since 09:00"));
        assert!(!shows(&pane, "Start"), "one timer at a time");

        // Fifty minutes pass, and the app is closed and opened again.
        let dir = pane.dir.clone();
        session::tests::pass(dir.as_ref().unwrap(), MONDAY + 4800, &pane.rest_settings);
        let mut pane = WorklogPane::open(dir, Zone::fixed("UTC", 0), Some(MONDAY + 3000));
        assert!(shows(&pane, "since 09:00"));
        assert_eq!(pane.status_note(), "50 min today");
        pane.fixed = Some(MONDAY + 4800);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert_eq!(pane.status_note(), "1 h 20 min today");

        click(&mut pane, "Stop");
        assert!(shows(&pane, "Start"));
        assert!(shows(&pane, "tide-times"));
        assert_eq!(pane.totals.week, 4800);
        assert_eq!(pane.log.entries().count(), 1);
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn a_change_that_cannot_be_kept_says_so_and_counts_nothing() {
        let mut pane = WorklogPane::open(None, Zone::fixed("UTC", 0), Some(MONDAY));
        assert!(shows(
            &pane,
            "No projects yet: time is kept under No project."
        ));
        click(&mut pane, "Start");
        assert!(shows(&pane, "There is no folder to keep the worklog in."));
        assert!(shows(&pane, "Start"), "no timer is shown as running");
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(pane.problem.is_some(), "a tick does not hide the problem");
    }

    #[test]
    fn agent_turns_are_listed_apart_from_the_hours() {
        let pane = pane("agents");
        let dir = pane.dir.clone().unwrap();
        let turn = |at: u64| {
            format!(
                "{{\"at\":{at},\"agent\":\"claude\",\"directory\":\"/Users/demo/src/demo-api\",\"usage\":{{}}}}\n"
            )
        };
        let ledger = [turn(MONDAY - 3600), turn(MONDAY - 900)].concat();
        std::fs::write(ledger::ledger_file(&dir), ledger).unwrap();
        let pane = WorklogPane::open(Some(dir.clone()), Zone::fixed("UTC", 0), Some(MONDAY));
        assert!(shows(
            &pane,
            "demo-api: 2 turns ended between 08:00 and 08:45"
        ));
        assert_eq!(pane.totals.today, 0, "turns are not hours");
        let _ = std::fs::remove_dir_all(dir);
    }
}
