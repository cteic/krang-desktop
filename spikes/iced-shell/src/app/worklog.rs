//! The worklog pane: a timer, the hours worked on each project, and the day.
//!
//! Hours come only from what the person started, stopped or typed. What the
//! agents did is listed apart, as a count of turns, and is never added.

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger;
use crate::shell::projects::Projects;
use crate::shell::worklog::totals::{self, AgentWork, Totals, project_name, spell};
use crate::shell::worklog::zone::{Zone, clock_text};
use crate::shell::worklog::{Log, Record};
use crate::style::{self, size, space};

use super::Message;

/// A fixed time for pictures and tests, in seconds since 1970.
pub const ENV_NOW: &str = "KRANG_NOW";

#[derive(Debug, Clone)]
pub enum WorklogMessage {
    /// Time passed: a running timer has a new length.
    Tick,
    /// Choose the project the timer will run on.
    Project(String),
    Start,
    Stop,
}

pub struct WorklogPane {
    dir: Option<PathBuf>,
    zone: Zone,
    /// A clock that stands still, for tests.
    fixed: Option<u64>,
    now: u64,
    log: Log,
    /// The folders of the known projects, favourites first.
    projects: Vec<String>,
    /// The project the timer will run on. Empty is no project.
    project: String,
    /// Why the last change was not made.
    problem: Option<String>,
    totals: Totals,
    agents: Vec<AgentWork>,
}

impl Default for WorklogPane {
    fn default() -> Self {
        Self::open(crate::shell::store::state_dir(), Zone::system(), None)
    }
}

impl WorklogPane {
    pub fn open(dir: Option<PathBuf>, zone: Zone, fixed: Option<u64>) -> Self {
        let mut pane = Self {
            dir,
            zone,
            fixed,
            now: 0,
            log: Log::default(),
            projects: Vec::new(),
            project: String::new(),
            problem: None,
            totals: Totals::default(),
            agents: Vec::new(),
        };
        pane.refresh();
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
        self.totals = totals::totals(&self.log, &self.zone, self.now);
        let turns = dir.map(ledger::read).unwrap_or_default();
        let today = self.zone.day(self.now as i64);
        self.agents = totals::agent_work(&turns, &self.projects, &self.zone, today);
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

    pub fn update(&mut self, message: WorklogMessage) -> Task<Message> {
        let problem = self.problem.take();
        self.refresh();
        match message {
            // The last problem stays until the person does something.
            WorklogMessage::Tick => self.problem = problem,
            WorklogMessage::Project(project) => self.project = project,
            WorklogMessage::Start => self.keep(self.log.start(&self.project, self.now)),
            WorklogMessage::Stop => self.keep(self.log.stop(self.now)),
        }
        self.totals = totals::totals(&self.log, &self.zone, self.now);
        Task::none()
    }

    pub fn context(&self) -> String {
        String::from("hours by project")
    }

    pub fn status_note(&self) -> String {
        format!("{} today", spell(self.totals.today))
    }

    fn timer(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Worklog(id, message);
        let action = |name: &'static str| {
            button(label(name).style(style::inherit)).padding(Padding::from([space::XS, space::XL]))
        };
        let line: Element<'_, Message> = match self.log.running() {
            Some(running) => {
                let since = clock_text(self.zone.wall(running.start as i64));
                row![
                    style::dot(style::Step::Running),
                    label(project_name(&running.project)).font(style::ui_strong()),
                    meta(format!("since {since}")),
                    Space::new().width(Length::Fill),
                    text(spell(running.seconds(self.now))).size(size::SUBTITLE),
                    action("Stop")
                        .style(style::danger)
                        .on_press(send(WorklogMessage::Stop)),
                ]
                .spacing(space::L)
                .align_y(Alignment::Center)
                .into()
            }
            None => {
                let mut choices = row![].spacing(space::S);
                for project in &self.projects {
                    let chosen = *project == self.project;
                    choices = choices.push(
                        button(label(project_name(project)).style(style::inherit))
                            .padding(Padding::from([space::XXS, space::L]))
                            .style(style::toggle(chosen))
                            .on_press(send(WorklogMessage::Project(project.clone()))),
                    );
                }
                let none = meta("No projects yet: time is kept under No project.");
                let choices: Element<'_, Message> = if self.projects.is_empty() {
                    none
                } else {
                    choices.wrap().into()
                };
                row![
                    container(choices).width(Length::Fill),
                    action("Start")
                        .style(style::primary)
                        .on_press(send(WorklogMessage::Start)),
                ]
                .spacing(space::L)
                .align_y(Alignment::Center)
                .into()
            }
        };
        let mut timer = column![
            heading("Timer", "one at a time, kept by its start time"),
            line
        ];
        if let Some(problem) = &self.problem {
            timer = timer.push(
                container(label(problem.as_str()))
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::well_bad),
            );
        }
        if self.log.unread > 0 {
            timer = timer.push(meta(format!(
                "{} of the worklog file could not be read and are not counted.",
                lines(self.log.unread)
            )));
        }
        timer.spacing(space::M).into()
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
                label(project_name(&hours.project)).into(),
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

    /// What the agents did today. It is a count of turns: the ledger does
    /// not say how long a turn ran.
    fn agents(&self) -> Element<'_, Message> {
        let source = "turns counted from the token ledger, never added to your hours";
        let mut agents = column![heading("Agents today", source)].spacing(space::S);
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

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let mut body = column![self.timer(id), self.hours()].spacing(space::HUGE);
        if !self.agents.is_empty() {
            body = body.push(self.agents());
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .id(Self::scroll_id(id))
        .style(style::scrollbar)
        .height(Length::Fill)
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
                let _ = pane.update(message);
            }
        }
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
        let mut pane = WorklogPane::open(dir, Zone::fixed("UTC", 0), Some(MONDAY + 3000));
        assert!(shows(&pane, "since 09:00"));
        assert_eq!(pane.status_note(), "50 min today");
        pane.fixed = Some(MONDAY + 4800);
        let _ = pane.update(WorklogMessage::Tick);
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
        let _ = pane.update(WorklogMessage::Tick);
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
