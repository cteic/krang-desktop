//! How the plan is drawn in the work pane: the queue with each item's
//! size and place, totals for each agent, the items the person started
//! and the ones that can no longer be started.

use iced::widget::{Column, Space, button, column, container, row, text};
use iced::{Element, Length, Padding};

use crate::chat::Agent;
use crate::shell::spend::project_of;
use crate::style::{self, size, space};
use crate::work::checkin::{self, Session};
use crate::work::estimate::{self, Unit};
use crate::work::plan::{self, Facts, Row};
use crate::work::queue::State;
use crate::work::{self, window};

use super::super::Message;
use super::plan::PlanMessage;
use super::{WorkMessage, WorkPane, label};

/// What the plan is, said once at its head.
pub const WHAT: &str =
    "A plan from estimates. Nothing here starts an agent: you press Start on an item.";

/// What the plan does not claim.
pub const UNITS: &str = "A provider's limit is in a unit its CLI does not fully state: Claude Code prints a utilization with no unit, Antigravity a share left, Codex and OpenCode nothing. So the app does not turn tokens or hours into a share of a limit. A place below rests only on the planned size, the order, a reset time a CLI printed, a refused turn and your own cap.";

fn heading<'a>(words: &'a str) -> Element<'a, Message> {
    container(text(words).size(size::META).style(style::muted))
        .padding(Padding::default().top(space::L))
        .into()
}

fn muted<'a>(words: String) -> Element<'a, Message> {
    label(words).style(style::muted).into()
}

fn press<'a>(words: String, message: Message) -> Element<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::quiet)
        .on_press(message)
        .into()
}

/// The first line of an item: its id, its title and its agent.
fn name<'a>(row: &Row) -> Element<'a, Message> {
    let title = row.issue.map_or("", |issue| issue.title.as_str());
    row![
        text(row.item.issue.clone())
            .size(size::MONO)
            .font(style::mono())
            .style(style::muted),
        label(title.to_string())
            .width(Length::Fill)
            .wrapping(text::Wrapping::None),
        text(row.item.agent.label())
            .size(size::META)
            .style(style::muted),
    ]
    .spacing(space::L)
    .align_y(iced::Alignment::Center)
    .into()
}

fn card<'a>(lines: Column<'a, Message>) -> Element<'a, Message> {
    container(lines.spacing(space::S))
        .padding(Padding::from([space::M, space::XL]))
        .width(Length::Fill)
        .style(style::well(false))
        .into()
}

impl WorkPane {
    /// The controls of an item that still waits: its place in the order,
    /// its agent, and the one way it starts.
    fn item_controls<'a>(&self, id: u64, row: &Row, facts: &Facts) -> Element<'a, Message> {
        let issue = row.item.issue.clone();
        let send = |message: PlanMessage| Message::Work(id, WorkMessage::Plan(message));
        let mut controls = row![
            press(String::from("Up"), send(PlanMessage::Up(issue.clone()))),
            press(String::from("Down"), send(PlanMessage::Down(issue.clone()))),
        ]
        .spacing(space::M)
        .align_y(iced::Alignment::Center);
        let others = row.issue.map_or_else(Vec::new, |open| {
            work::agents_where(open, facts.available, |agent| facts.runs_here(agent))
        });
        let others: Vec<Agent> = others
            .into_iter()
            .filter(|agent| *agent != row.item.agent)
            .collect();
        if !others.is_empty() {
            let choose = send(PlanMessage::Choose(issue.clone()));
            controls = controls.push(press(String::from("Change agent"), choose));
        }
        controls = controls.push(press(
            String::from("Remove"),
            send(PlanMessage::Remove(issue.clone())),
        ));
        controls = controls.push(Space::new().width(Length::Fill));
        let here = row
            .issue
            .is_some_and(|open| work::belongs(open, self.folder_name().as_deref()));
        let start: Element<'a, Message> = match (here, self.starting.is_some()) {
            (false, _) => {
                let project = row.issue.and_then(|open| open.project.clone());
                muted(format!(
                    "Start it from a work pane of {}.",
                    project.unwrap_or_else(|| String::from("its project"))
                ))
            }
            (true, true) => muted(String::from("Making a worktree...")),
            (true, false) => {
                let start = WorkMessage::Start(issue, row.item.agent);
                button(
                    label(format!("Start with {}", row.item.agent.label())).style(style::inherit),
                )
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press(Message::Work(id, start))
                .into()
            }
        };
        let controls = controls.push(start).wrap();
        if self.plan.choosing.as_deref() != Some(row.item.issue.as_str()) {
            return controls.into();
        }
        let mut choices = row![].spacing(space::M);
        for agent in others {
            let give = send(PlanMessage::Give(row.item.issue.clone(), agent));
            choices = choices.push(press(format!("Use {}", agent.label()), give));
        }
        column![controls, choices.wrap()].spacing(space::S).into()
    }

    /// The plan: every word is made here from the rows, so nothing drawn
    /// borrows from them.
    pub(super) fn plan_view<'a>(
        &'a self,
        id: u64,
        available: &[Agent],
        sessions: &[Session],
    ) -> Column<'a, Message> {
        let loaded = &self.plan.loaded;
        let facts = Facts {
            open: &self.issues,
            finished: &loaded.finished,
            available,
            local: &loaded.local,
            allowances: &loaded.allowances,
            window: loaded.window,
            rules: &loaded.settings.rules,
        };
        let rows = plan::rows(&self.plan.queue, &facts);
        let clock =
            |moment: u64| window::hhmm(loaded.zone.wall(i64::try_from(moment).unwrap_or_default()));
        let send = |message: PlanMessage| Message::Work(id, WorkMessage::Plan(message));
        let mut body = column![
            label(WHAT),
            label(format!(
                "{} · this plan: {} to {}",
                loaded.settings.words(),
                clock(loaded.window.start),
                clock(loaded.window.end)
            )),
            text(UNITS).size(size::META).style(style::muted),
        ]
        .spacing(space::S);
        let problems = loaded.problems.iter().chain(&self.plan.refused);
        for problem in problems {
            body = body.push(
                container(label(problem.clone()))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        }
        body = body.push(heading("Queue"));
        let waiting = |row: &&Row| row.state == State::Runnable;
        if rows.iter().filter(waiting).count() == 0 {
            body = body.push(muted(String::from(
                "Nothing waits in the queue. Open an approved issue under Issues and press Queue.",
            )));
        }
        for row in rows.iter().filter(waiting) {
            let agent = row.item.agent.label();
            let mut lines = column![name(row)];
            if let Some(note) = &row.item.note {
                lines = lines.push(muted(note.clone()));
            }
            let hours = estimate::line(&row.hours, Unit::Hours, agent);
            let tokens = estimate::line(&row.tokens, Unit::Tokens, agent);
            lines = lines
                .push(label(format!("Time: {hours}")))
                .push(label(format!("Tokens: {tokens}")))
                .push(label(plan::placement_words(
                    &row.placement,
                    row.item.agent,
                    clock,
                )))
                .push(self.item_controls(id, row, &facts));
            body = body.push(card(lines));
        }
        let totals = plan::totals(&rows);
        if !totals.is_empty() {
            body = body.push(heading("Totals for each agent"));
        }
        for total in totals {
            let agent = total.agent;
            body = body.push(label(format!("{}: {}", agent.label(), total.words())));
            let standing = loaded.standings.iter().find(|(known, _)| *known == agent);
            if let Some((_, standing)) = standing {
                body = body.push(muted(format!("Allowance: {standing}")));
            }
            // Turns in this pane's project, its session worktrees included.
            let folder = self.folder_name();
            let known: Vec<String> = self.directory.iter().cloned().collect();
            let here = |entry: &&crate::shell::ledger::Entry| {
                let project = project_of(entry.directory.as_deref(), &known);
                folder.as_deref().is_none_or(|folder| project == folder)
            };
            let turns = estimate::per_turn(loaded.entries.iter().filter(here), agent);
            if let Some(turns) = turns {
                body = body.push(muted(estimate::ledger_line(&turns, agent.label())));
            }
        }
        let started = |row: &&Row| row.state == State::Started;
        let gone = |row: &&Row| matches!(row.state, State::Gone(_));
        if rows.iter().filter(started).count() > 0 {
            body = body.push(heading("Started by you"));
        }
        for row in rows.iter().filter(started) {
            let Some(began) = &row.item.started else {
                continue;
            };
            let of_item = |(issue, _): &&(String, _)| *issue == row.item.issue;
            let commits = loaded.commits.iter().find(of_item);
            let said = checkin::words(
                began,
                commits.map(|(_, commits)| commits),
                checkin::chat_of(began, sessions),
                row.issue.map(|issue| issue.status.as_str()),
                loaded.now,
            );
            let remove = send(PlanMessage::Remove(row.item.issue.clone()));
            let remove = press(String::from("Remove"), remove);
            body = body.push(card(column![name(row), label(said), remove]));
        }
        if rows.iter().filter(gone).count() > 0 {
            body = body.push(heading("No longer runnable"));
        }
        for row in rows.iter().filter(gone) {
            let State::Gone(why) = &row.state else {
                continue;
            };
            let said = format!("No longer runnable: {}.", why.words());
            let remove = send(PlanMessage::Remove(row.item.issue.clone()));
            let remove = press(String::from("Remove"), remove);
            body = body.push(card(column![name(row), label(said), remove]));
        }
        body
    }
}
