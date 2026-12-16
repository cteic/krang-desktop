//! The day plan in the worklog pane: today's hours against the hours
//! planned, the time to stop, and the form that sets them.

use iced::widget::{button, column, container, row, text_input};
use iced::{Element, Length, Padding};

use crate::shell::worklog::dayplan::{self, Plan};
use crate::shell::worklog::session;
use crate::shell::worklog::timer::Mode;
use crate::shell::worklog::zone::{DAY, clock_text};
use crate::style::{self, size, space};

use super::{Message, WorklogMessage, WorklogPane, heading, label, meta};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanField {
    Hours,
    Stop,
}

impl PlanField {
    /// The id of the field's input, for the keyboard and for tests.
    pub fn id(self, pane: u64) -> iced::widget::Id {
        let name = match self {
            PlanField::Hours => "hours",
            PlanField::Stop => "stop",
        };
        iced::widget::Id::from(format!("worklog-{pane}-plan-{name}"))
    }
}

#[derive(Debug, Clone)]
pub enum PlanMessage {
    /// Open the form on today's plan.
    Open,
    Field(PlanField, String),
    Mode(Mode),
    Save,
    Cancel,
}

/// What is typed into the form. Nothing is kept until it is saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanForm {
    hours: String,
    stop: String,
    mode: Option<Mode>,
}

impl PlanForm {
    fn of(plan: Option<&Plan>, mode: Mode) -> Self {
        let Some(plan) = plan else {
            return Self {
                mode: Some(mode),
                ..Self::default()
            };
        };
        let (minutes, stop) = (plan.target / 60, plan.stop);
        Self {
            hours: format!("{}h{:02}", minutes / 60, minutes % 60),
            stop: stop.map(|stop| clock_text(stop as i64)).unwrap_or_default(),
            mode: plan.mode.or(Some(mode)),
        }
    }
}

impl WorklogPane {
    /// Reads today's plan again.
    pub(super) fn read_plan(&mut self) {
        let today = self.today();
        self.plan = self.dir.as_deref().and_then(|dir| dayplan::on(dir, today));
    }

    /// Typing changes only the form. True when the message was a key.
    pub(super) fn plan_typed(&mut self, message: &WorklogMessage) -> bool {
        let (WorklogMessage::DayPlan(PlanMessage::Field(field, value)), Some(form)) =
            (message, &mut self.plan_form)
        else {
            return false;
        };
        match field {
            PlanField::Hours => form.hours = value.clone(),
            PlanField::Stop => form.stop = value.clone(),
        }
        true
    }

    pub(super) fn plan_message(&mut self, message: PlanMessage) {
        match message {
            PlanMessage::Open => {
                self.plan_form = Some(PlanForm::of(self.plan.as_ref(), self.timer.mode));
            }
            PlanMessage::Mode(mode) => {
                if let Some(form) = &mut self.plan_form {
                    form.mode = Some(mode);
                }
            }
            PlanMessage::Cancel => self.plan_form = None,
            PlanMessage::Field(..) => {}
            PlanMessage::Save => self.save_plan(),
        }
    }

    /// Keeps the form as today's plan. The plan's mode becomes the mode
    /// the next block starts in. A form that does not read stays open.
    fn save_plan(&mut self) {
        let Some(form) = &self.plan_form else {
            return;
        };
        let typed = dayplan::typed(self.today(), &form.hours, &form.stop, form.mode, self.now);
        let kept = typed.and_then(|plan| {
            let dir = self.dir.as_deref();
            let dir = dir.ok_or("There is no folder to keep the plan in.")?;
            let kept = dayplan::keep(dir, &plan);
            kept.map_err(|error| format!("The plan could not be written: {}.", error.kind()))?;
            match plan.mode {
                Some(mode) => session::choose(dir, mode),
                None => Ok(()),
            }
        });
        self.problem = kept.err();
        if self.problem.is_none() {
            self.plan_form = None;
        }
        self.read_plan();
        self.read_timer();
    }

    fn plan_form_view<'a>(&'a self, id: u64, form: &'a PlanForm) -> Element<'a, Message> {
        let send = move |message| Message::Worklog(id, WorklogMessage::DayPlan(message));
        let field = |field: PlanField, hint: &'static str, value: &'a str| {
            text_input(hint, value)
                .id(field.id(id))
                .on_input(move |value| send(PlanMessage::Field(field, value)))
                .on_submit(send(PlanMessage::Save))
                .size(size::BODY)
                .padding(Padding::from([space::XS, space::M]))
                .style(style::input)
        };
        let mut modes = row![].spacing(space::S);
        for mode in Mode::ALL {
            let name = format!("Mode: {}", mode.label());
            modes = modes.push(
                button(label(name).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(form.mode == Some(mode)))
                    .on_press(send(PlanMessage::Mode(mode))),
            );
        }
        let action = |name: &'static str| {
            button(label(name).style(style::inherit)).padding(Padding::from([space::XS, space::XL]))
        };
        let actions = row![
            action("Save plan")
                .style(style::primary)
                .on_press(send(PlanMessage::Save)),
            action("Cancel plan")
                .style(style::secondary)
                .on_press(send(PlanMessage::Cancel)),
        ]
        .spacing(space::M);
        let times = row![
            field(PlanField::Hours, "Hours, such as 7.5", &form.hours).width(Length::Fill),
            field(PlanField::Stop, "Stop at, such as 18:00", &form.stop).width(Length::Fill),
        ]
        .spacing(space::M);
        container(column![times, modes.wrap(), actions].spacing(space::M))
            .padding(Padding::from([space::L, space::XL]))
            .style(style::well(true))
            .into()
    }

    /// Today's hours against today's plan. It is about today whichever
    /// day is shown.
    pub(super) fn day_plan(&self, id: u64) -> Element<'_, Message> {
        let of_day = self.zone.wall(self.now as i64).rem_euclid(DAY) as u64;
        let line: Element<'_, Message> = match &self.plan {
            Some(plan) => label(plan.line(self.totals.today, of_day)).into(),
            None => meta("No plan for today."),
        };
        let open = match self.plan {
            Some(_) => "Change today's plan",
            None => "Set today's plan",
        };
        let open = button(label(open).style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::secondary)
            .on_press(Message::Worklog(
                id,
                WorklogMessage::DayPlan(PlanMessage::Open),
            ));
        let source = "a nudge at the stop time, never a lock";
        let mut plan = column![heading("Day plan", source), line].spacing(space::M);
        plan = match &self.plan_form {
            Some(form) => plan.push(self.plan_form_view(id, form)),
            None => plan.push(open),
        };
        plan.into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{MONDAY, PANE, click, pane, shows};
    use super::*;
    use iced_test::simulator;

    fn type_in(pane: &mut WorklogPane, field: PlanField, words: &str) {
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

    #[test]
    fn a_plan_is_set_and_shown_against_the_hours_worked() {
        let mut pane = pane("dayplan");
        assert!(shows(&pane, "No plan for today."));
        click(&mut pane, "Set today's plan");
        type_in(&mut pane, PlanField::Hours, "lots");
        click(&mut pane, "Save plan");
        assert!(shows(
            &pane,
            "The hours are not a number such as 7.5 or a length such as 7h30."
        ));
        let hours = PlanMessage::Field(PlanField::Hours, String::from("7.5"));
        let _ = pane.update(PANE, WorklogMessage::DayPlan(hours));
        type_in(&mut pane, PlanField::Stop, "18:00");
        click(&mut pane, "Mode: Deep work");
        click(&mut pane, "Save plan");
        assert!(pane.problem.is_none() && pane.plan_form.is_none());
        assert!(shows(&pane, "0 min of 7 h 30 min, stop at 18:00"));
        // The plan's mode is the mode the next block starts in.
        assert!(shows(&pane, "1 h 30 min of work, then a 20 min break"));

        // Two hours on the timer, then the stop time passes.
        click(&mut pane, "Start");
        pane.fixed = Some(MONDAY + 7200);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(shows(&pane, "2 h of 7 h 30 min, stop at 18:00"));
        pane.fixed = Some(MONDAY + 9 * 3600);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        assert!(shows(
            &pane,
            "Target reached: 9 h of 7 h 30 min. It is past 18:00, the time you set to stop."
        ));

        // The form opens on the kept plan, and a change is a second line.
        click(&mut pane, "Change today's plan");
        let form = pane.plan_form.clone().unwrap();
        assert_eq!((form.hours.as_str(), form.stop.as_str()), ("7h30", "18:00"));
        assert_eq!(form.mode, Some(Mode::Deep));
        click(&mut pane, "Cancel plan");
        let dir = pane.dir.clone().unwrap();
        let text = std::fs::read_to_string(dayplan::file(&dir)).unwrap();
        assert_eq!(text.lines().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
