//! "Outside Krang Desktop": the turns of the other coding apps on this Mac,
//! from their own session records. It is the last part of the page and has
//! its own sums, so it is never added to what this app counted.

use std::sync::Arc;

use iced::widget::{Space, button, column, row};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::prefs::{self, Prefs};
use crate::shell::spend::outside::records::App;
use crate::shell::spend::outside::{self, Outside, Used};
use crate::shell::spend::{Clock, Span};
use crate::style::chart::Series;
use crate::style::{self, space};

use super::allowance::moment;
use super::chart::{bar, day_label};
use super::{
    Message, UsageMessage, cells, count, heading, label, meta, number, number_head, slot_of,
    swatch, thousands,
};

/// How old what is shown may be before the records are looked at again.
const FRESH: u64 = 5 * 60;

#[derive(Debug, Clone)]
pub enum OutsideMessage {
    /// Count the other apps, or read nothing of theirs.
    Count(bool),
    ReadAgain,
    Read(Arc<Outside>),
    /// Show or hide the numbers of each day.
    Daily(bool),
    /// Scroll the page to this section.
    Show,
}

pub struct Section {
    pub counted: bool,
    pub reading: bool,
    /// None until the records are read once.
    pub read: Option<Arc<Outside>>,
    daily: Option<bool>,
}

impl Default for Section {
    fn default() -> Self {
        let dir = crate::shell::store::state_dir();
        let prefs = dir.as_deref().map(Prefs::load).unwrap_or_default();
        Self {
            counted: prefs.outside_usage,
            reading: false,
            read: None,
            daily: None,
        }
    }
}

impl Section {
    /// Takes up a choice made elsewhere, such as in the settings. With the
    /// switch off, what was read is let go as well.
    pub fn sync(&mut self) {
        self.counted = Self::default().counted;
        if !self.counted {
            self.read = None;
        }
    }

    /// Reads the records off the window's thread, unless the switch is off,
    /// a read is under way, or what is shown is new enough.
    pub fn load(&mut self, id: u64, clock: Clock, again: bool) -> Task<Message> {
        let fresh = self
            .read
            .as_ref()
            .is_some_and(|read| clock.now.saturating_sub(read.at) < FRESH);
        if !self.counted || self.reading || (fresh && !again) {
            return Task::none();
        }
        let (Some(home), Some(state)) = (dirs::home_dir(), crate::shell::store::state_dir()) else {
            return Task::none();
        };
        self.reading = true;
        let read = move || outside::read(&home, &state, clock);
        Task::perform(
            async move {
                let read = tokio::task::spawn_blocking(read);
                Arc::new(read.await.unwrap_or_default())
            },
            move |read| Message::Usage(id, UsageMessage::Outside(OutsideMessage::Read(read))),
        )
    }

    pub fn update(&mut self, id: u64, message: OutsideMessage, clock: Clock) -> Task<Message> {
        match message {
            OutsideMessage::Count(counted) => {
                if let Some(dir) = crate::shell::store::state_dir()
                    && let Err(error) = prefs::change(&dir, |prefs| prefs.outside_usage = counted)
                {
                    eprintln!("krang-desktop: could not keep the choice: {error}");
                }
                self.counted = counted;
                if !counted {
                    self.read = None;
                }
                return self.load(id, clock, true);
            }
            OutsideMessage::ReadAgain => return self.load(id, clock, true),
            OutsideMessage::Read(read) => {
                self.reading = false;
                // The switch may have been turned off during the read.
                self.read = self.counted.then_some(read);
            }
            OutsideMessage::Daily(shown) => self.daily = Some(shown),
            OutsideMessage::Show => {
                return iced::widget::operation::snap_to_end(super::UsagePane::scroll_id(id));
            }
        }
        Task::none()
    }

    /// One line near the top of the page that leads to the section.
    pub fn pointer(&self, id: u64, span: Span, clock: Clock) -> Element<'_, Message> {
        let words = match (&self.read, self.counted) {
            (_, false) => String::from("Other apps are not counted."),
            (None, true) => String::from("Reading what the other apps used..."),
            (Some(read), true) => {
                let turns = read.within(span, clock).map(|used| used.turns).sum();
                format!(
                    "Every figure above is for turns in this app. Other apps on this Mac had {} in this window.",
                    count(turns, "turn")
                )
            }
        };
        row![meta(words), action(id, "Show them", OutsideMessage::Show)]
            .spacing(space::M)
            .align_y(Alignment::Center)
            .into()
    }

    pub fn view(&self, id: u64, span: Span, clock: Clock) -> Element<'_, Message> {
        let source =
            "from each app's own session records on this Mac, not added to the figures above";
        let mut body = column![
            style::hline(),
            heading("Outside Krang Desktop", source),
            self.controls(id, clock)
        ]
        .spacing(space::M);
        let read = match (&self.read, self.counted) {
            (_, false) => {
                let off = "Off. No record of another app is read.";
                return body.push(meta(off)).into();
            }
            (None, true) => return body.push(meta("Nothing is read yet.")).into(),
            (Some(read), true) => read,
        };
        let apps = read.by_app(span, clock);
        if apps.is_empty() {
            let window = span.label();
            body = body.push(meta(format!(
                "No turns of another app in this window: {window}."
            )));
        } else {
            let most = apps.iter().map(Used::fresh).max().unwrap_or(0);
            let mut table = column![head("App", "Fresh tokens, in and out")].spacing(space::S);
            for used in &apps {
                let long = bar(series(used.app), used.fresh(), most);
                table = table.push(line(used, name(used.app), long));
            }
            body = body.push(table);
            if span != Span::Today {
                body = body.push(self.daily(id, read, span, clock));
            }
        }
        for note in notes(read) {
            body = body.push(meta(note));
        }
        body.into()
    }

    fn controls(&self, id: u64, clock: Clock) -> Element<'_, Message> {
        let choice = |words: &'static str, counted: bool| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.counted == counted))
                .on_press(message(id, OutsideMessage::Count(counted)))
        };
        let mut line = row![
            label("Count other apps"),
            choice("On", true),
            choice("Off", false)
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        if self.counted {
            let said = match (&self.read, self.reading) {
                (_, true) => String::from("Reading the records..."),
                (Some(read), false) => format!(
                    "Read {}: {}, {} of them new or changed",
                    moment(read.at, clock),
                    count(read.files as u64, "file"),
                    thousands(read.opened as u64)
                ),
                (None, false) => String::new(),
            };
            line = line
                .push(Space::new().width(Length::Fill))
                .push(meta(said))
                .push(action(id, "Read again", OutsideMessage::ReadAgain));
        }
        line.into()
    }

    fn daily<'a>(
        &self,
        id: u64,
        read: &'a Outside,
        span: Span,
        clock: Clock,
    ) -> Element<'a, Message> {
        let shown = self.daily.unwrap_or(span.days() <= 7);
        let words = if shown {
            "Hide each day"
        } else {
            "Show each day"
        };
        let toggle = action(id, words, OutsideMessage::Daily(!shown));
        let mut body = column![row![toggle]].spacing(space::S);
        if shown {
            body = body.push(head("Day", "App"));
            let mut last = None;
            for used in read.within(span, clock) {
                // A day is named once, on its first row.
                let day = match last.replace(used.day) {
                    Some(last) if last == used.day => Space::new().into(),
                    _ => label(day_label(used.day)).into(),
                };
                body = body.push(line(used, day, name(used.app)));
            }
        }
        body.into()
    }
}

/// What the figures do and do not hold.
fn notes(read: &Outside) -> Vec<String> {
    let mut notes = vec![
        String::from(
            "A turn is one message an app answered, on the day of its last reply. The tokens of helper agents count, and their runs are not turns.",
        ),
        String::from(
            "Cached tokens are apart because they are priced differently. No cost is shown: no record has one for a turn or a day.",
        ),
        format!(
            "Left out: {} in the last 30 days that this app ran, so nothing is counted twice. A session started here and carried on elsewhere is left out whole. A chat deleted for good before this version may still be counted here.",
            count(read.left_out, "turn")
        ),
        String::from(
            "Not covered: chats in the Claude and ChatGPT apps that are not code sessions, and anything run on another machine. OpenCode keeps its counts in a database that also has a place for sign-in details, so this app does not open it.",
        ),
    ];
    if read.skipped + read.unread > 0 {
        notes.push(format!(
            "Not counted: {} that could not be read, in a damaged or unknown shape, and {}.",
            count(read.skipped, "line"),
            count(read.unread, "whole file")
        ));
    }
    notes
}

fn message(id: u64, message: OutsideMessage) -> Message {
    Message::Usage(id, UsageMessage::Outside(message))
}

fn action<'a>(id: u64, words: &'a str, pressed: OutsideMessage) -> Element<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::quiet)
        .on_press(message(id, pressed))
        .into()
}

fn series(app: App) -> Series {
    slot_of(app.agent()).map_or(Series::Plain, Series::Agent)
}

fn name<'a>(app: App) -> Element<'a, Message> {
    row![swatch(series(app)), label(app.label())]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
}

fn head<'a>(first: &'a str, second: &'a str) -> Element<'a, Message> {
    let [turns, input, read, written, output] =
        ["Turns", "Fresh in", "Cache read", "Cache written", "Out"].map(number_head);
    cells([
        meta(first),
        meta(second),
        turns,
        input,
        read,
        written,
        output,
    ])
}

fn line<'a>(
    used: &Used,
    first: Element<'a, Message>,
    second: Element<'a, Message>,
) -> Element<'a, Message> {
    let [turns, input, read, written, output] =
        [used.turns, used.input, used.read, used.written, used.output]
            .map(|value| number(thousands(value)));
    cells([first, second, turns, input, read, written, output])
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;

    const CLOCK: Clock = Clock {
        now: 1_797_336_000,
        offset: 0,
    };

    fn section(counted: bool, read: Option<Outside>) -> Section {
        Section {
            counted,
            reading: false,
            read: read.map(Arc::new),
            daily: None,
        }
    }

    #[test]
    fn with_the_switch_off_nothing_is_read_and_on_is_one_click() {
        let mut off = section(false, None);
        let _ = off.load(7, CLOCK, true);
        assert!(!off.reading, "a read was started with the switch off");
        // A read that was under way when the switch went off is let go.
        let late = OutsideMessage::Read(Arc::new(Outside::default()));
        let _ = off.update(7, late, CLOCK);
        assert!(off.read.is_none());
        let mut ui = simulator(off.view(7, Span::Week, CLOCK));
        assert!(ui.find("Off. No record of another app is read.").is_ok());
        assert!(ui.find("Read again").is_err());
        assert!(ui.click("On").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent[..],
            [Message::Usage(
                7,
                UsageMessage::Outside(OutsideMessage::Count(true))
            )]
        ));
    }

    #[test]
    fn each_app_has_a_row_and_what_is_missing_is_said() {
        let used = Used {
            day: CLOCK.today() - 2,
            app: App::CodexDesktop,
            turns: 12,
            input: 3456,
            read: 70_000,
            written: 0,
            output: 789,
        };
        let shown = section(
            true,
            Some(Outside {
                at: CLOCK.now,
                days: vec![used],
                left_out: 4,
                skipped: 1,
                ..Outside::default()
            }),
        );
        let mut ui = simulator(shown.view(7, Span::Week, CLOCK));
        for words in ["Codex Desktop", "12", "3,456", "70,000", "789", "13 Dec"] {
            assert!(ui.find(words).is_ok(), "{words} is not shown");
        }
        let read = shown.read.as_deref().map(notes).unwrap_or_default();
        assert!(read[2].starts_with("Left out: 4 turns"));
        assert!(read[4].starts_with("Not counted: 1 line that"));
        let today = simulator(shown.view(7, Span::Today, CLOCK))
            .find("No turns of another app in this window: Today.")
            .is_ok();
        assert!(today);
    }
}
