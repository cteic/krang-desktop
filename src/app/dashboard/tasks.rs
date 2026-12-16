//! The list of issues: the filters over it, and a row for each issue.

use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::projects::Projects;
use crate::style::{self, measure, size, space};
use crate::work::Issue;
use crate::work::briefing;
use crate::work::triage::{self, Filter, Group, Row};

use super::super::Message;
use super::desk::{self, DeskMessage, Verdict};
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

/// Quiet words, and full ink on a chosen row or filter: muted text is too
/// faint on the colour those are filled with.
fn aside_on(chosen: bool) -> fn(&iced::Theme) -> text::Style {
    if chosen { style::inherit } else { style::muted }
}

fn to_desk(id: u64, message: DeskMessage) -> Message {
    Message::Dashboard(id, DashboardMessage::Desk(message))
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

/// A line of words in a well at the foot of the list.
fn foot<'a>(
    line: Element<'a, Message>,
    look: impl Fn(&iced::Theme) -> container::Style + 'a,
) -> Element<'a, Message> {
    container(line)
        .padding(Padding::from([space::S, space::L]))
        .width(Length::Fill)
        .style(look)
        .into()
}

/// Under an issue an agent has: what ticking it off ends, and the second
/// press that does it.
fn ask_again<'a>(id: u64, issue: &Issue, verdict: Verdict) -> Element<'a, Message> {
    let why = match &issue.claimed_by {
        Some(worker) => format!("{worker} has claimed this. Undo will not bring the claim back."),
        None => String::from("This is in progress. Undo will not bring a claim back."),
    };
    let sure = button(quiet(format!("Mark {}", verdict.words())).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::secondary)
        .on_press(to_desk(id, DeskMessage::Sure));
    let line = row![
        quiet(why).style(style::wait),
        sure,
        act("Keep", to_desk(id, DeskMessage::Keep)),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center);
    container(line.wrap().vertical_spacing(space::XS))
        .padding(Padding::from([space::XS, space::NONE]).left(measure::TICK + space::XL))
        .into()
}

impl DashboardPane {
    /// Every open issue in the chosen scope, before the filter.
    fn in_scope(&self) -> Vec<Row<'_>> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let mut rows = triage::rows(issues, self.day());
        rows.retain(|row| self.scope.keeps(row.issue));
        rows
    }

    /// `tight` is for a pane too narrow to end a row with its actions.
    pub(super) fn tasks<'a>(
        &'a self,
        id: u64,
        projects: &'a Projects,
        tight: bool,
    ) -> Element<'a, Message> {
        let mut rows = self.in_scope();
        let mut page = column![self.filters(id, &rows)].spacing(space::M);
        rows.retain(|row| self.filter.keeps(row));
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
        if let Some(error) = &self.unkept {
            let words = format!("The choice about sensitive titles was not kept: {error}.");
            page = page.push(label(words).style(style::bad));
        }
        if self.issues.value.is_some() {
            page = page.push(self.together(id, &rows));
            page = page.push(self.list(id, rows, projects, tight));
            page = page.push(self.notice(id));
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
            let chosen = self.filter == filter;
            let words = row![
                label(filter.label()).style(style::inherit),
                quiet(count.to_string()).style(aside_on(chosen))
            ]
            .spacing(space::S)
            .align_y(Alignment::Center);
            line = line.push(
                button(words)
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(chosen))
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
        tight: bool,
    ) -> Element<'a, Message> {
        let mut body = column![].spacing(space::XXS);
        if rows.is_empty() {
            body = body.push(label(self.filter.empty()).style(style::muted));
        }
        if self.filter == Filter::Stale {
            triage::oldest_first(&mut rows);
            for row in &rows {
                body = body.push(self.issue_row(id, row, projects, tight));
            }
        } else {
            for group in rows.chunk_by(|a, b| a.group == b.group) {
                body = body.push(self.group(id, group, projects, tight));
            }
        }
        scrollable(container(body).padding(Padding::default().right(space::L).bottom(space::HUGE)))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .into()
    }

    /// The rows of one group that are on show.
    fn shown<'r, 'a>(&self, rows: &'r [Row<'a>]) -> &'r [Row<'a>] {
        let full = self.filter == Filter::Stale
            || rows
                .first()
                .is_some_and(|row| self.full.contains(&row.group));
        match full {
            true => rows,
            false => &rows[..rows.len().min(ROWS)],
        }
    }

    /// The line over the list that ticks several issues off at once. It
    /// takes the same room with and without a selection, so the rows do
    /// not move under the pointer.
    fn together(&self, id: u64, rows: &[Row]) -> Element<'_, Message> {
        let strong = |words: String, message: DeskMessage| {
            button(quiet(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::secondary)
                .on_press(to_desk(id, message))
        };
        let mut line = row![].spacing(space::M).align_y(Alignment::Center);
        if let Some((ids, verdict)) = self.desk.asking().filter(|(ids, _)| ids.len() > 1) {
            let chosen = rows.iter().filter(|row| ids.contains(&row.issue.id));
            let claimed = chosen.filter(|row| desk::holds_claim(row.issue)).count();
            let why = format!(
                "{claimed} of these {} are with an agent or in review. Undo will not bring a claim back.",
                ids.len()
            );
            let sure = format!("Mark {} {}", ids.len(), verdict.words());
            line = line
                .push(quiet(why).style(style::wait).width(Length::Fill))
                .push(strong(sure, DeskMessage::Sure))
                .push(act("Keep", to_desk(id, DeskMessage::Keep)));
            return line.into();
        }
        let chosen: Vec<String> = self.desk.selected().iter().cloned().collect();
        if chosen.is_empty() {
            let shown: Vec<String> = rows
                .chunk_by(|a, b| a.group == b.group || self.filter == Filter::Stale)
                .flat_map(|group| self.shown(group))
                .map(|row| row.issue.id.clone())
                .collect();
            line = line.push(
                quiet("Tick the box when an issue is done. Click rows to select several.")
                    .width(Length::Fill),
            );
            if !shown.is_empty() {
                let all = DeskMessage::SelectAll(shown);
                line = line.push(act("Select all", to_desk(id, all)));
            }
        } else {
            let count = label(format!("{} selected", chosen.len())).font(style::ui_strong());
            let close = |verdict| DeskMessage::Close(chosen.clone(), verdict);
            let clear = DeskMessage::SelectAll(Vec::new());
            line = line
                .push(count)
                .push(strong(String::from("Mark done"), close(Verdict::Done)))
                .push(strong(String::from("Not doing"), close(Verdict::NotDoing)))
                .push(act("Clear", to_desk(id, clear)));
        }
        line.height(measure::ROW).into()
    }

    fn group<'a>(
        &'a self,
        id: u64,
        rows: &[Row<'a>],
        projects: &Projects,
        tight: bool,
    ) -> Element<'a, Message> {
        let group = rows[0].group;
        let shown = self.shown(rows);
        let name = row![
            quiet(group.label()).font(style::ui_strong()),
            quiet(rows.len().to_string())
        ]
        .spacing(space::M);
        let mut body = column![container(name).padding(Padding::from([space::S, space::NONE]))]
            .spacing(space::XXS);
        for row in shown {
            body = body.push(self.issue_row(id, row, projects, tight));
        }
        if rows.len() > shown.len() {
            let more = format!("Show {} more", rows.len() - shown.len());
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
        tight: bool,
    ) -> Element<'a, Message> {
        let issue = row.issue;
        let hidden = issue.sensitive && !self.reveal;
        let writing = self.desk.verdict_on(&issue.id);
        let chosen = self.desk.selected().contains(&issue.id);
        let pale = (hidden || writing.is_some()) && !chosen;
        let title = label(briefing::title(issue, self.reveal))
            .style(aside_on(!pale))
            .width(Length::Fill)
            .wrapping(text::Wrapping::None);
        let said = container(column![title, self.facts(row)].spacing(space::XXS)).clip(true);
        let asking = self
            .desk
            .asking()
            .filter(|(ids, _)| *ids == [issue.id.clone()]);
        let free = writing.is_none() && asking.is_none();
        let close = |verdict| to_desk(id, DeskMessage::Close(vec![issue.id.clone()], verdict));
        let done = close(Verdict::Done);
        let tick = checkbox(writing == Some(Verdict::Done))
            .size(measure::TICK)
            .style(style::tick)
            .on_toggle_maybe(free.then_some(move |_| done.clone()));
        let select = to_desk(id, DeskMessage::Select(issue.id.clone()));
        let said = button(said)
            .width(Length::Fill)
            .padding(Padding::from([space::XS, space::M]))
            .style(style::list_row(chosen))
            .on_press_maybe(free.then_some(select));
        let line = row![tick, said]
            .spacing(space::XS)
            .align_y(Alignment::Center);
        let mut acts = row![].spacing(space::XS).align_y(Alignment::Center);
        // The stale list is for clearing out, so it offers only that.
        let stale = self.filter == Filter::Stale;
        if let Some(command) = row.group.command(&issue.id).filter(|_| !stale) {
            let words = match row.group {
                Group::Review => "Copy review command",
                _ => "Copy approve command",
            };
            let copy = Message::Dashboard(id, DashboardMessage::Copy(command));
            acts = acts.push(act(words, copy));
        }
        if row.group == Group::Ready && !stale {
            acts = acts.push(act("Open work", open_work(id, issue, projects)).style(style::link));
        }
        if free {
            acts = acts.push(act("Not doing", close(Verdict::NotDoing)));
        }
        let line: Element<'a, Message> = match tight {
            true => {
                let inset = Padding::default().left(measure::TICK + space::XS);
                column![line, container(acts).padding(inset)].into()
            }
            false => line.push(acts).into(),
        };
        match asking {
            Some((_, verdict)) => column![line, ask_again(id, issue, verdict)].into(),
            None => line,
        }
    }

    /// The line at the foot of the list: what the tracker would not do, or
    /// the last change with a way back.
    fn notice<'a>(&'a self, id: u64) -> Element<'a, Message> {
        let issues = self.issues.value.as_deref().unwrap_or_default();
        let dismiss = || act("Dismiss", to_desk(id, DeskMessage::Dismiss));
        let mut lines = column![].spacing(space::S);
        if let Some(failure) = self.desk.failure(issues, self.reveal) {
            let mut line = row![label(failure).width(Length::Fill)]
                .spacing(space::M)
                .align_y(Alignment::Center);
            if self.desk.last().is_none() {
                line = line.push(dismiss());
            }
            lines = lines.push(foot(line.into(), style::well_bad));
        }
        if let Some(change) = self.desk.last() {
            let what = match change.issues.as_slice() {
                [issue] => desk::named(issue, self.reveal),
                issues => format!("{} issues", issues.len()),
            };
            let claims = Vec::from_iter(change.claims()).join(", ");
            let claims = match claims.is_empty() {
                true => claims,
                false => format!(" Undo does not bring back the claim of {claims}."),
            };
            let words = format!("{what}: marked {}.{claims}", change.verdict.words());
            let undo = button(quiet("Undo").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::secondary)
                .on_press(to_desk(id, DeskMessage::Undo));
            let line = row![label(words).width(Length::Fill), undo, dismiss()]
                .spacing(space::M)
                .align_y(Alignment::Center);
            lines = lines.push(foot(line.into(), style::well(true)));
        }
        container(lines)
            .padding(Padding::default().bottom(space::L))
            .into()
    }

    /// The quiet line under a title.
    fn facts<'a>(&'a self, row: &Row<'a>) -> Element<'a, Message> {
        let issue = row.issue;
        let chosen = self.desk.selected().contains(&issue.id);
        let id = text(issue.id.as_str())
            .size(size::META)
            .font(style::mono())
            .style(aside_on(chosen));
        let mut line = row![id].spacing(space::L).align_y(Alignment::Center);
        if let Some(verdict) = self.desk.verdict_on(&issue.id) {
            let words = format!("Marking {}...", verdict.words());
            return line.push(quiet(words)).into();
        }
        if issue.sensitive {
            line = line.push(quiet("sensitive").style(if chosen {
                style::inherit
            } else {
                style::wait
            }));
        }
        let mut facts = Vec::new();
        facts.extend(issue.project.clone());
        if !issue.priority.label().is_empty() {
            facts.push(String::from(issue.priority.label()));
        }
        if self.filter == Filter::Stale {
            // The stale list has no heading that says so.
            facts.push(row.group.label().to_lowercase());
        }
        facts.extend(issue.claimed_by.clone());
        if !row.waits_on.is_empty() {
            facts.push(format!("waits on {}", row.waits_on.join(", ")));
        }
        facts.extend(row.age.filter(|age| age.is_stale()).map(|age| age.words()));
        line.push(quiet(facts.join(" · ")).style(aside_on(chosen)))
            .into()
    }
}
