//! The timer's line in the worklog pane: the project and mode to start
//! on, the block that is open, or the break that is on.

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::worklog::session::Request;
use crate::shell::worklog::timer::{Break, Mode, Phase, Running, skips};
use crate::shell::worklog::totals::{project_name, spell};
use crate::shell::worklog::zone::clock_text;
use crate::style::{self, size, space};

use super::{Message, WorklogMessage, WorklogPane, heading, label, lines, meta};

/// What a mode does, in a few words.
pub fn mode_note(mode: Mode) -> String {
    match (mode.work(), mode.rest()) {
        (Some(work), Some(rest)) => {
            format!("{} of work, then a {} break", spell(work), spell(rest))
        }
        _ => String::from("counts up until you stop it, with no break"),
    }
}

/// How far an open block is, such as "Pomodoro · 12 min left".
pub fn progress(running: &Running, now: u64) -> String {
    let mode = running.mode.label();
    let left = |limit: u64| spell(limit.saturating_sub(running.active(now)).div_ceil(60) * 60);
    match (running.paused_at, running.owed, running.mode.work()) {
        (Some(_), _, _) => format!("{mode} · paused"),
        (None, Some(owed), _) => format!("{mode} · break back after {} of work", left(owed)),
        (None, None, Some(work)) => format!("{mode} · {} left", left(work)),
        (None, None, None) => mode.to_string(),
    }
}

fn action<'a>(name: impl text::IntoFragment<'a>) -> button::Button<'a, Message> {
    button(label(name).style(style::inherit)).padding(Padding::from([space::XS, space::XL]))
}

impl WorklogPane {
    fn open_block<'a>(&'a self, id: u64, running: &'a Running) -> Element<'a, Message> {
        let send = move |message| Message::Worklog(id, message);
        let since = clock_text(self.zone.wall(running.started as i64));
        let pause = match running.paused_at {
            Some(_) => action("Resume").on_press(send(WorklogMessage::Timer(Request::Resume))),
            None => action("Pause").on_press(send(WorklogMessage::Timer(Request::Pause))),
        };
        let step = match running.paused_at {
            Some(_) => style::Step::Waiting,
            None => style::Step::Running,
        };
        let line = row![
            style::dot(step),
            label(project_name(&running.project)).font(style::ui_strong()),
            meta(format!("since {since}")),
            Space::new().width(Length::Fill),
            text(spell(running.active(self.now))).size(size::SUBTITLE),
            pause.style(style::secondary),
            action("Stop")
                .style(style::danger)
                .on_press(send(WorklogMessage::Timer(Request::Stop))),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        column![line, meta(progress(running, self.now))]
            .spacing(space::XS)
            .into()
    }

    fn on_break<'a>(&'a self, id: u64, rest: &'a Break) -> Element<'a, Message> {
        let send = move |request| Message::Worklog(id, WorklogMessage::Timer(request));
        let until = clock_text(self.zone.wall(rest.ends as i64));
        let settings = self.rest_settings.timer();
        let offer = skips::offer(&self.timer.timer, self.now, self.today(), &settings);
        let (skips_left, can_postpone) =
            offer.map_or((0, false), |offer| (offer.skips_left, offer.can_postpone));
        let skip = match skips_left {
            0 => String::from("No skips left today"),
            left => format!("Skip ({left} left today)"),
        };
        let line = row![
            style::dot(style::Step::Waiting),
            label("Break").font(style::ui_strong()),
            meta(format!("until {until} · {}", rest.mode.label())),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        // Under the line, because three buttons are wider than the column.
        let ways_out = row![
            action(skip)
                .style(style::secondary)
                .on_press_maybe((skips_left > 0).then(|| send(Request::Skip))),
            action(format!("Postpone {}", spell(settings.postpone)))
                .style(style::secondary)
                .on_press_maybe(can_postpone.then(|| send(Request::Postpone))),
            action("End break")
                .style(style::danger)
                .on_press(send(Request::Exit)),
        ]
        .spacing(space::M);
        let kept = "Each way out is kept in the day's record. End break is kept as aborted.";
        column![line, ways_out.wrap(), meta(kept)]
            .spacing(space::M)
            .into()
    }

    fn idle(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Worklog(id, message);
        let toggle = |name: String, chosen: bool, message: WorklogMessage| {
            button(label(name).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(chosen))
                .on_press(send(message))
        };
        let mut choices = row![].spacing(space::S);
        for project in &self.projects {
            let chosen = *project == self.project;
            let message = WorklogMessage::Project(project.clone());
            choices = choices.push(toggle(project_name(project), chosen, message));
        }
        let none = meta("No projects yet: time is kept under No project.");
        let choices: Element<'_, Message> = if self.projects.is_empty() {
            none
        } else {
            choices.wrap().into()
        };
        let mut modes = row![].spacing(space::S).align_y(Alignment::Center);
        for mode in Mode::ALL {
            let chosen = mode == self.timer.mode;
            let message = WorklogMessage::Mode(mode);
            modes = modes.push(toggle(mode.label().to_string(), chosen, message));
        }
        modes = modes.push(meta(mode_note(self.timer.mode)));
        let start = action("Start")
            .style(style::primary)
            .on_press(send(WorklogMessage::Timer(Request::Start {
                project: self.project.clone(),
            })));
        let line = row![container(choices).width(Length::Fill), start]
            .spacing(space::L)
            .align_y(Alignment::Center);
        column![line, modes.wrap()].spacing(space::M).into()
    }

    pub(super) fn timer(&self, id: u64) -> Element<'_, Message> {
        let line = match &self.timer.timer.phase {
            Phase::Running(running) => self.open_block(id, running),
            Phase::Break(rest) => self.on_break(id, rest),
            Phase::Idle => self.idle(id),
        };
        let mut timer = column![
            heading("Timer", "one at a time, kept by its start time"),
            line
        ];
        if !self.rest_settings.overlay {
            let off = "Breaks are not enforced: overlay is off under [breaks] in settings.toml.";
            timer = timer.push(meta(off));
        }
        if let Some(refused) = &self.rest_refused {
            let refused = format!("[breaks] in settings.toml was not used: {refused}.");
            timer = timer.push(meta(refused));
        }
        if self.log.unread > 0 {
            timer = timer.push(meta(format!(
                "{} of the worklog file could not be read and are not counted.",
                lines(self.log.unread)
            )));
        }
        timer.spacing(space::M).into()
    }
}
