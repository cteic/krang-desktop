//! The list of issues: the filters over it, and a row for each issue.

use iced::widget::{button, column, container, pick_list, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::projects::Projects;
use crate::style::{self, measure, size, space};
use crate::work::Issue;
use crate::work::briefing;
use crate::work::triage::{self, Filter, Group, Row};

use super::super::Message;
use super::{DashboardMessage, DashboardPane, label, quiet};

/// How many rows a group shows before it says how many more there are.
pub(super) const ROWS: usize = 8;

/// A small action at the end of a row or a line of words.
fn act<'a>(words: &'a str, message: Message) -> button::Button<'a, Message> {
    button(quiet(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::M]))
        .style(style::quiet)
        .on_press(message)
}

/// Asks the window for the work pane of an issue's project.
fn open_work(id: u64, issue: &Issue, projects: &Projects) -> Message {
    let slug = issue.project.clone();
    let folder = slug
        .as_deref()
        .and_then(|slug| briefing::folder_of(slug, projects))
        .map(String::from);
    let open = DashboardMessage::OpenWork {
        folder,
        project: slug,
    };
    Message::Dashboard(id, open)
}

impl DashboardPane {
    /// Every open issue in the chosen scope, before the filter.
    fn in_scope(&self) -> Vec<Row<'_>> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let mut rows = triage::rows(issues, self.day());
        rows.retain(|row| self.scope.keeps(row.issue));
        rows
    }

    pub(super) fn tasks<'a>(&'a self, id: u64, projects: &'a Projects) -> Element<'a, Message> {
        let rows = self.in_scope();
        let mut page = column![self.filters(id, &rows)].spacing(space::M);
        if let Some(error) = &self.issues.error {
            let kept = match self.issues.value.is_some() {
                true => " The list is from the last time it did.",
                false => "",
            };
            page = page.push(
                container(label(format!("Krang Work did not answer: {error}.{kept}")))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        } else if self.issues.value.is_none() {
            page = page.push(label("Reading the issues...").style(style::muted));
        }
        if self.issues.value.is_some() {
            page = page.push(self.list(id, rows, projects));
        }
        page.into()
    }

    /// A choice for each filter with its count, and the project. There is
    /// no stale filter when the tracker dates nothing.
    fn filters(&self, id: u64, rows: &[Row]) -> Element<'_, Message> {
        let mut line = row![].spacing(space::XS).align_y(Alignment::Center);
        for filter in Filter::ALL {
            if filter == Filter::Stale && !triage::dated(rows) {
                continue;
            }
            let count = rows.iter().filter(|row| filter.keeps(row)).count();
            let words = row![
                label(filter.label()).style(style::inherit),
                quiet(count.to_string())
            ]
            .spacing(space::S)
            .align_y(Alignment::Center);
            line = line.push(
                button(words)
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(self.filter == filter))
                    .on_press(Message::Dashboard(id, DashboardMessage::Filter(filter))),
            );
        }
        let scopes = triage::scopes(self.issues.value.as_deref().unwrap_or_default());
        let picker = pick_list(scopes, Some(self.scope.clone()), move |scope| {
            Message::Dashboard(id, DashboardMessage::Scope(scope))
        })
        .width(measure::PICKER)
        .text_size(size::LABEL)
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::picker)
        .menu_style(style::picker_menu);
        line.push(picker).wrap().vertical_spacing(space::S).into()
    }

    /// The rows the filter keeps, under a heading for each group. Stale
    /// issues are one list, the ones left alone longest first.
    fn list<'a>(
        &'a self,
        id: u64,
        mut rows: Vec<Row<'a>>,
        projects: &Projects,
    ) -> Element<'a, Message> {
        rows.retain(|row| self.filter.keeps(row));
        let mut body = column![].spacing(space::XXS);
        if rows.is_empty() {
            body = body.push(label(self.filter.empty()).style(style::muted));
        }
        if self.filter == Filter::Stale {
            triage::oldest_first(&mut rows);
            for row in &rows {
                body = body.push(self.issue_row(id, row, projects));
            }
        } else {
            for group in rows.chunk_by(|a, b| a.group == b.group) {
                body = body.push(self.group(id, group, projects));
            }
        }
        scrollable(container(body).padding(Padding::default().right(space::L).bottom(space::HUGE)))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .into()
    }

    fn group<'a>(&'a self, id: u64, rows: &[Row<'a>], projects: &Projects) -> Element<'a, Message> {
        let group = rows[0].group;
        let full = self.full.contains(&group);
        let shown = if full { rows.len() } else { ROWS };
        let name = row![
            quiet(group.label()).font(style::ui_strong()),
            quiet(rows.len().to_string())
        ]
        .spacing(space::M);
        let mut body = column![container(name).padding(Padding::from([space::S, space::NONE]))]
            .spacing(space::XXS);
        for row in rows.iter().take(shown) {
            body = body.push(self.issue_row(id, row, projects));
        }
        if rows.len() > shown {
            let more = format!("Show {} more", rows.len() - shown);
            let more = button(quiet(more).style(style::inherit))
                .padding(Padding::from([space::XXS, space::M]))
                .style(style::quiet)
                .on_press(Message::Dashboard(id, DashboardMessage::More(group)));
            body = body.push(more);
        }
        container(body)
            .padding(Padding::default().bottom(space::M))
            .into()
    }

    /// One issue: its title, unless that is hidden, over where it belongs
    /// and what it waits for.
    fn issue_row<'a>(
        &'a self,
        id: u64,
        row: &Row<'a>,
        projects: &Projects,
    ) -> Element<'a, Message> {
        let issue = row.issue;
        let hidden = issue.sensitive && !self.reveal;
        let title = label(briefing::title(issue, self.reveal))
            .style(if hidden { style::muted } else { style::inherit })
            .width(Length::Fill)
            .wrapping(text::Wrapping::None);
        let said = container(column![title, self.facts(row)].spacing(space::XXS))
            .width(Length::Fill)
            .clip(true)
            .padding(Padding::from([space::XS, space::M]));
        let mut line = row![said].spacing(space::XS).align_y(Alignment::Center);
        if let Some(command) = row.group.command(&issue.id) {
            let words = match row.group {
                Group::Review => "Copy review command",
                _ => "Copy approve command",
            };
            let copy = Message::Dashboard(id, DashboardMessage::Copy(command));
            line = line.push(act(words, copy));
        }
        if row.group == Group::Ready {
            line = line.push(act("Open work", open_work(id, issue, projects)).style(style::link));
        }
        line.into()
    }

    /// The quiet line under a title.
    fn facts<'a>(&'a self, row: &Row<'a>) -> Element<'a, Message> {
        let issue = row.issue;
        let id = text(issue.id.as_str())
            .size(size::META)
            .font(style::mono())
            .style(style::muted);
        let mut line = row![id].spacing(space::L).align_y(Alignment::Center);
        if issue.sensitive {
            line = line.push(quiet("sensitive").style(style::wait));
        }
        let mut facts = Vec::new();
        facts.extend(issue.project.clone());
        if !issue.priority.label().is_empty() {
            facts.push(String::from(issue.priority.label()));
        }
        facts.extend(issue.claimed_by.clone());
        if !row.waits_on.is_empty() {
            facts.push(format!("waits on {}", row.waits_on.join(", ")));
        }
        facts.extend(row.age.filter(|age| age.is_stale()).map(|age| age.words()));
        line.push(quiet(facts.join(" · ")).wrapping(text::Wrapping::None))
            .into()
    }
}
