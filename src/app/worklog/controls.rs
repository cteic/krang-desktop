//! The timer's line in the worklog pane: the project and mode to start
//! on, the block that is open, or the break that is on.

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::worklog::REFUSED;
use crate::shell::worklog::session::{self, Request};
use crate::shell::worklog::timer::{Break, Gap, Mode, Phase, Running, skips};
use crate::shell::worklog::totals::{project_name, spell};
use crate::shell::worklog::zone::{clock_text, day_label};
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

    /// A moment in a gap's line: `18:00`, with its day when that is not
    /// today, such as `Fri 18:00`.
    fn gap_end(&self, moment: u64) -> String {
        let day = self.zone.day(moment as i64);
        let clock = self.clock(moment as i64);
        match day_label(day).split_whitespace().next() {
            Some(name) if day != self.today() => format!("{name} {clock}"),
            _ => clock,
        }
    }

    /// A time the timer saw nothing of, and the way to count it after all.
    fn gap(&self, id: u64, gap: &Gap) -> Element<'_, Message> {
        let (from, to) = (self.gap_end(gap.from), self.gap_end(gap.to));
        let count = Request::Count { from: gap.from };
        row![
            meta(format!("Asleep or closed {from} to {to}, left out.")),
            button(label("Count it").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::secondary)
                .on_press(Message::Worklog(id, WorklogMessage::Timer(count))),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center)
        .into()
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
        for left in self.timer.timer.left.iter().rev() {
            timer = timer.push(self.gap(id, left));
        }
        if !self.rest_settings.overlay {
            let off = "Breaks are not enforced: overlay is off under [breaks] in settings.toml.";
            timer = timer.push(meta(off));
        }
        if let Some(refused) = &self.rest_refused {
            let refused = format!("[breaks] in settings.toml was not used: {refused}.");
            timer = timer.push(meta(refused));
        }
        // What the window's clock could not write is said here too.
        let refused = self.log.refused.then(|| String::from(REFUSED));
        let unwritten = self.dir.as_deref().and_then(session::problem);
        let unwritten = unwritten.filter(|words| self.problem.as_ref() != Some(words));
        if let Some(problem) = unwritten.or(refused) {
            timer = timer.push(
                container(label(problem))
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::{MONDAY, PANE, click, pane, shows};
    use super::*;
    use crate::shell::worklog::zone::Zone;

    /// Time passes with the app open: the timer gets its ticks.
    fn later(pane: &mut WorklogPane, seconds: u64) {
        let dir = pane.dir.clone().unwrap();
        session::tests::pass(&dir, MONDAY + seconds, &pane.rest_settings);
        pane.fixed = Some(MONDAY + seconds);
        let _ = pane.update(PANE, WorklogMessage::Tick);
    }

    /// The window's own clock, which the pane does not have: one tick of
    /// the timer at the pane's time.
    fn tick(pane: &mut WorklogPane, seconds: u64) {
        later(pane, seconds);
        let dir = pane.dir.clone().unwrap();
        let (at, day) = (MONDAY + seconds, pane.today());
        session::send(&dir, Request::Tick, at, day, &pane.rest_settings).unwrap();
        later(pane, seconds);
    }

    #[test]
    fn a_mode_is_chosen_and_a_block_is_paused_resumed_and_kept_as_one_entry() {
        let mut pane = pane("modes");
        assert!(shows(&pane, "counts up until you stop it, with no break"));
        click(&mut pane, "Pomodoro");
        assert!(shows(&pane, "25 min of work, then a 5 min break"));
        click(&mut pane, "Start");
        assert!(shows(&pane, "Pomodoro · 25 min left"));

        later(&mut pane, 600);
        assert!(shows(&pane, "Pomodoro · 15 min left"));
        click(&mut pane, "Pause");
        later(&mut pane, 1500);
        // Fifteen minutes of pause are in no total.
        assert!(shows(&pane, "Pomodoro · paused") && shows(&pane, "Resume"));
        assert_eq!(pane.status_note(), "10 min today");
        click(&mut pane, "Resume");
        later(&mut pane, 1800);
        assert!(shows(&pane, "Pomodoro · 10 min left"));
        click(&mut pane, "Stop");
        // One entry, with the pause left out of its length.
        assert!(shows(&pane, "09:00 to 09:30") && shows(&pane, "15 min"));
        assert!(
            shows(&pane, "Pomodoro"),
            "its mode stands where a note would"
        );
        let entry = pane.log.entries().next().cloned().unwrap();
        assert_eq!((entry.paused, entry.mode), (900, Some(Mode::Pomodoro)));
        assert_eq!(pane.log.entries().count(), 1);
        // The mode is remembered for the next block, and over a restart.
        let dir = pane.dir.clone();
        let pane = WorklogPane::open(dir, Zone::fixed("UTC", 0), Some(MONDAY + 1900));
        assert!(shows(&pane, "25 min of work, then a 5 min break"));
        let _ = std::fs::remove_dir_all(pane.dir.as_deref().unwrap());
    }

    #[test]
    fn the_pane_says_what_the_clock_could_not_write() {
        let mut pane = pane("unwritten");
        click(&mut pane, "Pomodoro");
        click(&mut pane, "Start");
        tick(&mut pane, 1560);
        assert!(matches!(pane.timer.timer.phase, Phase::Break(_)));
        let dir = pane.dir.clone().unwrap();
        session::tests::block(&dir.join("timer.json.new"));
        let (at, day) = (MONDAY + 1570, pane.today());
        let refused = session::send(&dir, Request::Exit, at, day, &pane.rest_settings);
        later(&mut pane, 1580);
        assert!(shows(&pane, &refused.unwrap_err()));
        assert_eq!(pane.timer.timer.phase, Phase::Idle);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_night_asleep_is_left_out_and_one_press_counts_it() {
        let mut pane = pane("asleep");
        click(&mut pane, "Start");
        // Nine hours of work, then nothing until 08:00 the next day. The
        // person presses Stop before the first tick.
        later(&mut pane, 9 * 3600);
        pane.fixed = Some(MONDAY + 23 * 3600);
        let _ = pane.update(PANE, WorklogMessage::Tick);
        click(&mut pane, "Stop");
        // The last minute may be in the gap: the app keeps a time a minute.
        let left = pane.timer.timer.left[0];
        assert!(MONDAY + 9 * 3600 - left.from <= 60);
        assert_eq!(pane.totals.week, left.from - MONDAY);
        assert_eq!(pane.totals.today, 0, "none of it was today");
        // It is offered after a restart too.
        let (dir, now) = (pane.dir.clone(), pane.fixed);
        let mut pane = WorklogPane::open(dir.clone(), Zone::fixed("UTC", 0), now);
        assert!(shows(
            &pane,
            "Asleep or closed Mon 17:59 to 08:00, left out."
        ));
        click(&mut pane, "Count it");
        assert_eq!(pane.totals.week, 23 * 3600);
        assert!(pane.timer.timer.left.is_empty() && pane.problem.is_none());
        let _ = std::fs::remove_dir_all(dir.unwrap());
    }

    #[test]
    fn a_break_is_shown_with_its_ways_out_and_each_is_kept() {
        let mut pane = pane("break");
        click(&mut pane, "Pomodoro");
        click(&mut pane, "Start");
        tick(&mut pane, 1500);
        assert!(shows(&pane, "until 09:30 · Pomodoro"));
        assert!(shows(&pane, "09:00 to 09:25") && shows(&pane, "25 min"));
        assert!(!shows(&pane, "Start"), "a break is not left by starting");

        click(&mut pane, "Postpone 5 min");
        assert!(shows(&pane, "Pomodoro · break back after 5 min of work"));
        tick(&mut pane, 1800);
        assert!(shows(&pane, "until 09:35 · Pomodoro"));
        let mut ui = iced_test::simulator(pane.view(PANE));
        assert!(ui.click("Postpone 5 min").is_ok());
        assert_eq!(ui.into_messages().count(), 0, "once for each break");

        click(&mut pane, "Skip (3 left today)");
        assert!(shows(&pane, "Pomodoro · 25 min left"));
        tick(&mut pane, 3300);
        assert!(shows(&pane, "Skip (2 left today)"));
        click(&mut pane, "End break");
        assert!(shows(&pane, "Start"));
        let dir = pane.dir.clone().unwrap();
        let kept: Vec<_> = session::rests(&dir)
            .0
            .iter()
            .map(|rest| rest.what)
            .collect();
        use session::What::{Aborted, Postponed, Skipped};
        assert_eq!(kept, [Postponed, Skipped, Aborted]);
        assert_eq!(pane.log.entries().count(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_pane_says_when_breaks_are_not_enforced_or_the_settings_are_wrong() {
        let mut pane = pane("unenforced");
        let off = "Breaks are not enforced: overlay is off under [breaks] in settings.toml.";
        assert!(!shows(&pane, off));
        let dir = pane.dir.clone().unwrap();
        std::fs::write(dir.join("settings.toml"), "[breaks]\noverlay = false\n").unwrap();
        later(&mut pane, 0);
        assert!(shows(&pane, off));
        std::fs::write(dir.join("settings.toml"), "[breaks]\ncover = false\n").unwrap();
        later(&mut pane, 0);
        let refused = pane.rest_refused.clone().unwrap();
        assert!(refused.contains("line 2") && refused.contains("unknown field `cover`"));
        assert!(!refused.contains('\n'));
        assert!(shows(
            &pane,
            &format!("[breaks] in settings.toml was not used: {refused}.")
        ));
        let _ = std::fs::remove_dir_all(dir);
    }
}
