//! The output view of the worklog pane: for the shown day and its week,
//! the person's hours beside what the agents ran and what git counted.
//!
//! It shows figures and one ratio, agent run time for each hour of the
//! person's time. It ranks nothing and calls nothing productivity.

use std::path::Path;
use std::sync::Arc;

use iced::widget::{button, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::ledger;
use crate::shell::worklog::gitlog::{self, Counted};
use crate::shell::worklog::output::{self, Row};
use crate::shell::worklog::totals::{self, Names};
use crate::shell::worklog::zone::{Zone, weekday};
use crate::shell::worklog::{Kind, dayplan, export, session};
use crate::shell::worktree;
use crate::style::{self, space};

use super::{Message, WorklogMessage, WorklogPane, heading, label, meta};

#[derive(Debug, Clone)]
pub enum OutputMessage {
    /// Show the output view, or go back to the day.
    Show(bool),
    /// Read the repositories again.
    Count,
    Counted(Arc<Git>),
    /// Write the shown day as Markdown.
    Export,
}

/// What git counted for one day and its week, by project folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Git {
    /// The day that was counted. None is nothing counted yet.
    pub day: Option<i64>,
    pub on_day: Vec<(String, Counted)>,
    pub in_week: Vec<(String, Counted)>,
    /// Each project that was not counted, and why.
    pub failed: Vec<String>,
}

/// The Monday of a day's week, and the Monday after.
fn week(day: i64) -> (i64, i64) {
    let monday = day - i64::from(weekday(day));
    (monday, monday + 7)
}

/// Counts each project's repository for a day and for its week. It runs
/// git, so the window calls it off its own thread.
pub fn count(projects: &[String], zone: &Zone, day: i64, settings: &worktree::Settings) -> Git {
    let mut git = Git {
        day: Some(day),
        ..Git::default()
    };
    let (monday, next) = week(day);
    let names = Names::of(projects.iter().map(String::as_str));
    for project in projects {
        let path = Path::new(project);
        let read = |from: i64, to: i64| {
            gitlog::read(path, zone.day_start(from), zone.day_start(to), settings)
        };
        match (read(day, day + 1), read(monday, next)) {
            (Ok(on_day), Ok(in_week)) => {
                git.on_day.push((project.clone(), on_day));
                git.in_week.push((project.clone(), in_week));
            }
            (Err(why), _) | (_, Err(why)) => {
                let name = names.name(project);
                git.failed.push(format!("{name}: {why}"));
            }
        }
    }
    git
}

impl WorklogPane {
    /// Reads the repositories off the window's thread.
    fn count_task(&mut self, id: u64) -> Task<Message> {
        self.counting = true;
        let (projects, zone, day) = (self.projects.clone(), self.zone.clone(), self.day);
        let counted = move || count(&projects, &zone, day, &worktree::Settings::load());
        Task::perform(
            async move {
                let counted = tokio::task::spawn_blocking(counted).await;
                counted.unwrap_or_default()
            },
            move |git| {
                let counted = OutputMessage::Counted(Arc::new(git));
                Message::Worklog(id, WorklogMessage::Output(counted))
            },
        )
    }

    /// Counts again when the view is on show and its counts are of
    /// another day.
    pub(super) fn count_if_stale(&mut self, id: u64) -> Task<Message> {
        if self.output && !self.counting && self.git.day != Some(self.day) {
            return self.count_task(id);
        }
        Task::none()
    }

    pub(super) fn output_message(&mut self, id: u64, message: OutputMessage) -> Task<Message> {
        match message {
            OutputMessage::Show(show) => self.output = show,
            OutputMessage::Count => return self.count_task(id),
            OutputMessage::Counted(git) => {
                self.counting = false;
                self.git = Arc::unwrap_or_clone(git);
            }
            OutputMessage::Export => self.export(),
        }
        Task::none()
    }

    /// Works out both sides for the shown day and for its week.
    pub(super) fn recount_output(&mut self, turns: &[ledger::Entry]) {
        let fresh = self.git.day == Some(self.day);
        let none = Vec::new();
        let (on_day, in_week) = if fresh {
            (&self.git.on_day, &self.git.in_week)
        } else {
            (&none, &none)
        };
        let rows = |days, git| {
            let (log, projects) = (&self.log, &self.projects);
            output::rows(log, turns, projects, &self.zone, days, self.now, git)
        };
        self.out_day = rows((self.day, self.day + 1), on_day);
        self.out_week = rows(week(self.day), in_week);
    }

    /// Writes the shown day as Markdown into the state folder.
    fn export(&mut self) {
        let Some(dir) = self.dir.clone() else {
            self.problem = Some(String::from("There is no folder to keep the export in."));
            return;
        };
        let entries = totals::on_day(&self.log, Kind::Entry, &self.zone, self.day, self.now);
        let (rests, _) = session::rests(&dir);
        let plan = dayplan::on(&dir, self.day);
        let day = export::Day {
            day: self.day,
            zone: &self.zone,
            now: self.now,
            entries: &entries,
            rests: &rests,
            rows: &self.out_day,
            plan: plan.as_ref(),
            names: &self.names,
        };
        match export::write(&dir, self.day, &export::render(&day)) {
            Ok(file) => self.exported = Some(format!("Kept as {}.", file.display())),
            Err(error) => {
                let kind = error.kind();
                self.problem = Some(format!("The export could not be written: {kind}."));
            }
        }
    }

    pub(super) fn output_view(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Worklog(id, WorklogMessage::Output(message));
        let source = "your worklog entries, the token ledger and the local repositories";
        let mut view = column![
            heading("Your hours and the agents' run time", source),
            table(
                &self.out_day,
                "Nothing was logged and no agent ran on this day."
            ),
        ]
        .spacing(space::M);
        for note in export::notes(&self.out_week) {
            view = view.push(meta(note));
        }
        view = view
            .push(heading("This week", "Monday to Sunday of the shown day"))
            .push(table(
                &self.out_week,
                "Nothing was logged and no agent ran in this week.",
            ));
        let state = match (self.counting, self.git.day == Some(self.day)) {
            (true, _) => "Reading the repositories.",
            (false, true) => "Commits are of every branch, by the repository's own user.email.",
            (false, false) => "The repositories were not read for this day yet.",
        };
        view = view.push(meta(state));
        if !self.git.failed.is_empty() {
            let failed = self.git.failed.join(". ");
            view = view.push(meta(format!("Not counted: {failed}.")));
        }
        let action = |name: &'static str, message: Option<OutputMessage>| {
            button(label(name).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::secondary)
                .on_press_maybe(message.map(send))
        };
        let count = (!self.counting).then_some(OutputMessage::Count);
        view = view.push(
            row![
                action("Count commits again", count),
                action("Export this day as Markdown", Some(OutputMessage::Export)),
            ]
            .spacing(space::M),
        );
        if let Some(exported) = &self.exported {
            view = view.push(meta(exported.as_str()));
        }
        if let Some(problem) = &self.problem {
            view = view.push(label(problem.as_str()).style(style::bad));
        }
        scrollable(container(view).padding(Padding::default().right(space::XL)))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .into()
    }
}

/// How wide each column of the table is, against the others.
const WIDTHS: [u16; 11] = [4, 3, 3, 3, 3, 3, 2, 3, 2, 3, 4];

fn line<'a>(cells: impl IntoIterator<Item = Element<'a, Message>>) -> Element<'a, Message> {
    let mut line = row![].spacing(space::L).align_y(Alignment::Start);
    for (cell, width) in cells.into_iter().zip(WIDTHS) {
        line = line.push(container(cell).width(Length::FillPortion(width)));
    }
    line.into()
}

/// The table of both sides, with a last row that adds the others up.
fn table<'a>(rows: &[Row], empty: &'a str) -> Element<'a, Message> {
    if rows.is_empty() {
        return meta(empty);
    }
    let mut table = column![line(export::HEAD.map(meta))].spacing(space::S);
    let all = (rows.len() > 1).then(|| output::sum(rows));
    for row in rows.iter().chain(&all) {
        let cells = export::cells(row).map(|cell| label(cell).into());
        table = table.push(line(cells));
    }
    table.into()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{MONDAY, PANE, click, pane, shows};
    use super::*;

    fn turn(at: u64, seconds: Option<u64>) -> String {
        let seconds = seconds.map(|seconds| format!("\"seconds\":{seconds},"));
        format!(
            "{{\"at\":{at},\"agent\":\"claude\",\"directory\":\"/Users/demo/src/demo-api\",{}\"usage\":{{\"input_tokens\":1200,\"output_tokens\":300}}}}\n",
            seconds.unwrap_or_default()
        )
    }

    #[test]
    fn the_output_view_shows_both_sides_and_what_was_not_recorded() {
        let mut pane = pane("output");
        let dir = pane.dir.clone().unwrap();
        // An hour on demo-api, and three turns: one from before lengths
        // were kept.
        let entry = format!(
            "{{\"id\":1,\"project\":\"/Users/demo/src/demo-api\",\"start\":{},\"end\":{MONDAY}}}\n",
            MONDAY - 3600
        );
        std::fs::write(crate::shell::worklog::file(&dir), entry).unwrap();
        let turns = [
            turn(MONDAY - 3000, None),
            turn(MONDAY - 2000, Some(900)),
            turn(MONDAY - 1000, Some(600)),
        ];
        std::fs::write(ledger::ledger_file(&dir), turns.concat()).unwrap();
        click(&mut pane, "Output");
        assert!(shows(&pane, "Your hours and the agents' run time"));
        assert!(shows(&pane, "3 (1 with no length)"));
        // 25 minutes of agent run time over one hour of the person's.
        assert_eq!(export::cells(&pane.out_day[0])[10], "25 min");
        assert_eq!(export::cells(&pane.out_day[0])[7], "not read");
        // The window reads the repositories off its thread. Here nothing
        // runs that, so the view goes on saying that it is reading.
        assert!(pane.counting && shows(&pane, "Reading the repositories."));
        assert!(shows(
            &pane,
            "Turns with no length recorded: 1. They ran before lengths were kept. They count as turns and add nothing to the run time."
        ));

        // The folders of these made-up projects are not there, so git
        // counts nothing and each says why.
        let git = count(
            &pane.projects,
            &pane.zone,
            pane.day,
            &worktree::Settings::default(),
        );
        assert_eq!((git.on_day.len(), git.failed.len()), (0, 2));
        let counted = Git {
            day: Some(pane.day),
            on_day: vec![(
                String::from("/Users/demo/src/demo-api"),
                Counted {
                    commits: 2,
                    files: 3,
                    added: 40,
                    removed: 5,
                    in_sessions: 1,
                },
            )],
            in_week: vec![(
                String::from("/Users/demo/src/demo-api"),
                Counted {
                    commits: 5,
                    files: 9,
                    added: 90,
                    removed: 15,
                    in_sessions: 1,
                },
            )],
            failed: vec![String::from("tide-times: not a repository")],
        };
        let counted = OutputMessage::Counted(Arc::new(counted));
        let _ = pane.update(PANE, WorklogMessage::Output(counted));
        assert!(shows(&pane, "2 (1 in sessions)") && shows(&pane, "+40 -5"));
        assert!(shows(&pane, "5 (1 in sessions)"), "the week");
        assert!(shows(&pane, "Not counted: tide-times: not a repository."));
        assert!(shows(
            &pane,
            "Lines are what git counted. They are not a measure of how much was done."
        ));

        // Another day's counts are not shown for this day.
        click(&mut pane, "Next day");
        assert_eq!(pane.out_week[0].git, None);
        click(&mut pane, "Today");
        click(&mut pane, "Export this day as Markdown");
        let file = dir.join("exports/worklog-2026-03-02.md");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("| demo-api | 1 h | 25 min | 3 (1 with no length) | 3,600 | 900 | not given | 2 (1 in sessions) | 3 | +40 -5 | 25 min |"));
        assert!(text.ends_with("Turns with no length recorded: 1.\n"));
        assert!(shows(&pane, &format!("Kept as {}.", file.display())));
        click(&mut pane, "Output");
        assert!(shows(&pane, "Entries"), "back to the day");
        let _ = std::fs::remove_dir_all(dir);
    }
}
