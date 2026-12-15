//! The entries of the shown day, and the form that adds or corrects one.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::worklog::totals::{self, project_name, spell};
use crate::shell::worklog::zone::{Zone, clock_text, day_text};
use crate::shell::worklog::{Draft, Record};
use crate::style::{self, size, space};

use super::{Message, WorklogMessage, heading, label, meta};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Day,
    Start,
    End,
    Note,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Day => "day",
            Field::Start => "start",
            Field::End => "end",
            Field::Note => "note",
        }
    }

    /// The id of the field's input, for the keyboard and for tests.
    pub fn id(self, pane: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("worklog-{pane}-{}", self.name()))
    }
}

/// What is typed into the form. Nothing is kept until it is saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Form {
    /// The entry being corrected. None adds a new one.
    pub editing: Option<u64>,
    pub project: String,
    day: String,
    start: String,
    end: String,
    note: String,
}

impl Form {
    /// An empty form for a new entry on a day.
    pub fn new(project: &str, day: i64) -> Self {
        Self {
            project: project.to_string(),
            day: day_text(day),
            ..Self::default()
        }
    }

    /// A form that holds a kept entry, to correct it. Times are shown to
    /// the minute, so saving drops the seconds of a timed entry.
    pub fn of(record: &Record, zone: &Zone) -> Self {
        let start = zone.wall(record.start as i64);
        let end = record.end.unwrap_or(record.start) as i64;
        let same_day = zone.day(end) == zone.day(record.start as i64);
        let minutes = record.seconds(0) / 60;
        Self {
            editing: Some(record.id),
            project: record.project.clone(),
            day: day_text(zone.day(record.start as i64)),
            start: clock_text(start),
            // An entry that runs past midnight is written as a length.
            end: if same_day {
                clock_text(zone.wall(end))
            } else {
                format!("{}h{:02}", minutes / 60, minutes % 60)
            },
            note: record.note.clone(),
        }
    }

    pub fn set(&mut self, field: Field, value: String) {
        match field {
            Field::Day => self.day = value,
            Field::Start => self.start = value,
            Field::End => self.end = value,
            Field::Note => self.note = value,
        }
    }

    /// What the form says, or which field does not read.
    pub fn draft(&self, zone: &Zone) -> Result<Draft, String> {
        let (start, end) = totals::span(zone, &self.day, &self.start, &self.end)?;
        Ok(Draft {
            project: self.project.clone(),
            start,
            end,
            note: self.note.trim().to_string(),
        })
    }

    pub fn view<'a>(&'a self, id: u64, projects: &'a [String]) -> Element<'a, Message> {
        let send = move |message| Message::Worklog(id, message);
        let field = |field: Field, hint: &'static str, value: &'a str| {
            text_input(hint, value)
                .id(field.id(id))
                .on_input(move |value| send(WorklogMessage::Field(field, value)))
                .on_submit(send(WorklogMessage::Save))
                .size(size::BODY)
                .padding(Padding::from([space::XS, space::M]))
                .style(style::input)
        };
        let mut choices = row![].spacing(space::S);
        for project in projects {
            choices = choices.push(
                button(label(project_name(project)).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(*project == self.project))
                    .on_press(send(WorklogMessage::FormProject(project.clone()))),
            );
        }
        let action = |name: &'static str| {
            button(label(name).style(style::inherit)).padding(Padding::from([space::XS, space::XL]))
        };
        let mut actions = row![
            action("Save")
                .style(style::primary)
                .on_press(send(WorklogMessage::Save)),
            action("Cancel")
                .style(style::secondary)
                .on_press(send(WorklogMessage::Cancel)),
            Space::new().width(Length::Fill),
        ]
        .spacing(space::M);
        if let Some(editing) = self.editing {
            actions = actions.push(
                action("Delete")
                    .style(style::danger)
                    .on_press(send(WorklogMessage::Delete(editing))),
            );
        }
        let times = row![
            field(Field::Day, "2026-03-02", &self.day).width(Length::FillPortion(3)),
            field(Field::Start, "09:00", &self.start).width(Length::FillPortion(2)),
            field(Field::End, "17:00 or 1h30", &self.end).width(Length::FillPortion(3)),
        ]
        .spacing(space::M);
        let title = match self.editing {
            Some(_) => "Correct an entry",
            None => "Add an entry",
        };
        let hint = "Day, start, then an end time or a length such as 1h30 or 45m.";
        container(
            column![
                heading(title, "kept as a new line: the old one stays in the file"),
                choices.wrap(),
                times,
                meta(hint),
                field(Field::Note, "Note (optional)", &self.note),
                actions,
            ]
            .spacing(space::M),
        )
        .padding(Padding::from([space::L, space::XL]))
        .style(style::well(true))
        .into()
    }
}

/// The entries that touch a day, each with a way to correct it.
pub fn list<'a>(
    id: u64,
    entries: &[&'a Record],
    zone: &Zone,
    now: u64,
    editing: Option<u64>,
) -> Element<'a, Message> {
    let mut list = column![].spacing(space::XS);
    for entry in entries {
        let start = clock_text(zone.wall(entry.start as i64));
        let span = match entry.end {
            Some(end) => format!("{start} to {}", clock_text(zone.wall(end as i64))),
            None => format!("{start}, running"),
        };
        // One line each, cut off at the column's edge in a narrow window.
        let cell = |words: String, portion: u16| {
            container(label(words).wrapping(text::Wrapping::None))
                .width(Length::FillPortion(portion))
                .clip(true)
        };
        // A timed block with no note shows its mode there.
        let mode = entry.mode.filter(|mode| mode.work().is_some());
        let note = match (entry.note.as_str(), mode) {
            ("", Some(mode)) => mode.label(),
            (note, _) => note,
        };
        let mut line = row![
            cell(span, 4),
            cell(project_name(&entry.project), 3),
            container(meta(note)).width(Length::FillPortion(3)),
            cell(spell(entry.seconds(now)), 3),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        // A running timer is stopped, not corrected.
        let edit = entry.end.is_some().then(|| {
            button(label("Edit").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(editing == Some(entry.id)))
                .on_press(Message::Worklog(id, WorklogMessage::Edit(entry.id)))
        });
        // The column is there without the button, so the rows line up.
        let edit = match edit {
            Some(edit) => container(edit),
            None => container(Space::new()),
        };
        line = line.push(edit.width(Length::FillPortion(2)).align_x(Alignment::End));
        list = list.push(line);
    }
    if entries.is_empty() {
        list = list.push(meta("No entries on this day."));
    }
    list.into()
}
