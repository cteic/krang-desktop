//! The entries of the shown day, and the form that adds or corrects one.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::worklog::totals::{self, Names, spell};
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
    /// The kept entry's start and end, and the day and times they were
    /// written as. While those words stand, the moments are kept to the
    /// second: a minute, or an hour that comes twice in autumn, cannot be
    /// read back from them.
    was: Option<([String; 3], (u64, u64))>,
    /// The entry's pause, which its times hold and its length does not.
    paused: u64,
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
    /// the minute, so a changed time drops the seconds of a timed entry.
    pub fn of(record: &Record, zone: &Zone) -> Self {
        let start = zone.wall(record.start as i64);
        let end = record.end.unwrap_or(record.start) as i64;
        let same_day = zone.day(end) == zone.day(record.start as i64);
        // From the start to the end, with any pause in it: the entry keeps
        // its pause, which is taken off again when it is counted.
        let minutes = (end as u64).saturating_sub(record.start) / 60;
        let day = day_text(zone.day(record.start as i64));
        let start = clock_text(start);
        // An entry that runs past midnight is written as a length.
        let until = if same_day {
            clock_text(zone.wall(end))
        } else {
            format!("{}h{:02}", minutes / 60, minutes % 60)
        };
        let words = [day.clone(), start.clone(), until.clone()];
        Self {
            editing: Some(record.id),
            project: record.project.clone(),
            day,
            start,
            end: until,
            note: record.note.clone(),
            was: Some((words, (record.start, end as u64))),
            paused: record.paused,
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
        let same =
            |words: &[String; 3]| *words == [&self.day, &self.start, &self.end].map(String::clone);
        let (start, end) = match &self.was {
            Some((words, times)) if same(words) => *times,
            _ => totals::span(zone, &self.day, &self.start, &self.end)?,
        };
        Ok(Draft {
            project: self.project.clone(),
            start,
            end,
            note: self.note.trim().to_string(),
        })
    }

    pub fn view<'a>(
        &'a self,
        id: u64,
        projects: &'a [String],
        names: &Names,
    ) -> Element<'a, Message> {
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
                button(label(names.name(project)).style(style::inherit))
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
        let mut hint =
            String::from("Day, start, then an end time or a length such as 1h30 or 45m.");
        if self.paused >= 60 {
            let paused = spell(self.paused);
            hint.push_str(&format!(" {paused} of it was paused and is taken off."));
        }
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
    names: &Names,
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
            cell(names.name(&entry.project), 3),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::worklog::Log;

    /// 23:00 UTC on Monday 2 March 2026.
    const LATE: u64 = 1_772_442_000 + 14 * 3600;

    fn noted(entry: &Record, zone: &Zone) -> Record {
        let log = Log::from_text(&serde_json::to_string(entry).unwrap());
        let mut form = Form::of(entry, zone);
        form.set(Field::Note, String::from("only a note"));
        log.change(entry.id, form.draft(zone).unwrap(), 1).unwrap()
    }

    #[test]
    fn a_note_on_a_paused_entry_over_midnight_changes_no_time() {
        let zone = Zone::fixed("UTC", 0);
        let entry = Record {
            id: 1,
            start: LATE + 7,
            end: Some(LATE + 7207),
            paused: 1800,
            ..Record::default()
        };
        assert_eq!(noted(&entry, &zone).seconds(0), 5400);
        // A new start keeps the length that is shown, with its pause.
        let mut form = Form::of(&entry, &zone);
        assert_eq!(form.end, "2h00");
        form.set(Field::Start, String::from("22:30"));
        let draft = form.draft(&zone).unwrap();
        assert_eq!((draft.start, draft.end), (LATE - 1800, LATE + 5400));
        // So does an entry shorter than a minute or longer than a day.
        for seconds in [20, 50 * 3600] {
            let entry = Record {
                end: Some(entry.start + seconds),
                paused: 0,
                ..entry.clone()
            };
            assert_eq!(noted(&entry, &zone).seconds(0), seconds);
        }
    }

    #[test]
    fn a_note_on_an_entry_in_the_hour_that_comes_twice_changes_no_time() {
        // The hour that comes twice, in whatever zone this Mac is set to:
        // a wall time that names another moment than the one it came from.
        let zone = Zone::system();
        let start = 1_772_442_000u64;
        let twice = (0..366 * 24).map(|hour| start + hour * 3600);
        let twice = twice.filter(|at| zone.moment(zone.wall(*at as i64)) != *at as i64);
        for at in twice {
            let entry = Record {
                id: 1,
                start: at - 3600,
                end: Some(at + 3600),
                ..Record::default()
            };
            assert_eq!(noted(&entry, &zone).seconds(0), 7200);
            let entry = Record { start: at, ..entry };
            assert_eq!(noted(&entry, &zone).start, at);
        }
    }
}
