//! The usage pane: what each agent used, read from the token ledger, and how
//! much of the work ran on a model that costs nothing.
//!
//! Every figure says where it came from: counted by this app, printed by a
//! CLI, or typed by the person. Nothing is estimated.

mod allowance;
mod chart;
mod flow;
mod outside;
mod plot;
mod ribbons;

use std::sync::Arc;
use std::time::Duration;

use iced::alignment::Horizontal;
use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::shell::ledger::{self, Entry};
use crate::shell::projects::Projects;
use crate::shell::spend::advice::{self, Advice};
use crate::shell::spend::history::{self, Hit, Reading};
use crate::shell::spend::plans::{self, Plan, Report};
use crate::shell::spend::{self, Clock, Day, Line, Share, Span, Tally};
use crate::style::chart::{self as marks, End, Series};
use crate::style::{self, size, space};

use super::Message;
use outside::{OutsideMessage, Section};

/// A fixed time for pictures and tests, in seconds since 1970, so a made-up
/// ledger draws the same days every run.
pub const ENV_NOW: &str = "KRANG_USAGE_NOW";

#[derive(Debug, Clone)]
pub enum UsageMessage {
    Span(Span),
    /// Show or hide the numbers under the daily chart.
    DailyNumbers(bool),
    /// Show or hide the table under the flow diagram.
    Flows(bool),
    /// Ask each CLI that has a command for it what allowance is left.
    RefreshAllowance,
    /// The CLIs were asked. Each line is one that could not answer.
    Allowance(Arc<Vec<String>>),
    /// The section for the other apps on this Mac.
    Outside(OutsideMessage),
}

pub struct UsagePane {
    entries: Vec<Entry>,
    projects: Vec<String>,
    clock: Clock,
    span: Span,
    /// None shows the daily numbers for a week or less and hides them for
    /// 30 days, until the person chooses.
    daily_numbers: Option<bool>,
    /// Whether the table under the flow diagram is shown.
    flow_numbers: bool,
    plans: Vec<(Agent, Plan)>,
    /// Why `settings.toml` was not used for subscriptions, when it was not.
    refused: Option<String>,
    readings: Vec<Reading>,
    hits: Vec<Hit>,
    /// Whether the CLIs are being asked now.
    asking: bool,
    /// What the last ask could not read.
    failures: Vec<String>,
    figures: Figures,
    outside: Section,
}

/// What the view draws, worked out once per refresh and not per frame.
#[derive(Default)]
struct Figures {
    total: Tally,
    /// The turns billed to the person's own login, and those billed to an
    /// API key. Their costs are never added together.
    login: Tally,
    keyed: Tally,
    agents: Vec<Line>,
    models: Vec<Line>,
    projects: Vec<Line>,
    share: Share,
    hours: Vec<(usize, u64)>,
    days: Vec<Day>,
    /// The day of the first turn ever counted.
    since: Option<i64>,
    flows: flow::Flows,
    reports: Vec<Report>,
    advice: Vec<Advice>,
}

impl Default for UsagePane {
    fn default() -> Self {
        let mut pane = Self {
            entries: Vec::new(),
            projects: Vec::new(),
            clock: clock(),
            span: Span::default(),
            daily_numbers: None,
            flow_numbers: false,
            plans: Vec::new(),
            refused: None,
            readings: Vec::new(),
            hits: Vec::new(),
            asking: false,
            failures: Vec::new(),
            figures: Figures::default(),
            outside: Section::default(),
        };
        pane.refresh();
        pane
    }
}

/// How far local time is from UTC at a moment, in seconds.
fn local_offset(now: u64) -> i64 {
    let mut parts = std::mem::MaybeUninit::<libc::tm>::zeroed();
    let seconds = now as libc::time_t;
    // SAFETY: both pointers are valid for the call, and `localtime_r` fills
    // the struct before it returns a pointer that is not null.
    unsafe {
        if libc::localtime_r(&seconds, parts.as_mut_ptr()).is_null() {
            return 0;
        }
        parts.assume_init().tm_gmtoff
    }
}

/// The moment allowance readings are stamped and judged at.
pub(super) fn now() -> u64 {
    clock().now
}

pub fn clock() -> Clock {
    let fixed = std::env::var(ENV_NOW).ok().and_then(|now| now.parse().ok());
    let now = fixed.unwrap_or_else(ledger::now_seconds);
    Clock {
        now,
        offset: local_offset(now),
    }
}

impl UsagePane {
    /// The pane, and the task that reads the other apps' records.
    pub fn new(id: u64) -> (Self, Task<Message>) {
        let mut pane = Self::default();
        let load = pane.outside.load(id, pane.clock, false);
        (pane, load)
    }

    /// Reads the ledger again, with the typed subscriptions and the kept
    /// allowance readings. It starts no program.
    pub fn refresh(&mut self) {
        let dir = crate::shell::store::state_dir();
        self.entries = dir.as_deref().map(ledger::read).unwrap_or_default();
        let projects = dir.as_deref().map(Projects::load).unwrap_or_default();
        self.projects = projects.list.into_iter().map(|p| p.path).collect();
        self.readings = dir.as_deref().map(history::read).unwrap_or_default();
        self.hits = dir.as_deref().map(history::read_hits).unwrap_or_default();
        (self.plans, self.refused) = match plans::load() {
            Ok(plans) => (plans, None),
            Err(refused) => (Vec::new(), Some(refused)),
        };
        self.clock = clock();
        self.outside.sync();
        self.take_limits();
        self.recount();
    }

    /// Codex writes its allowance in its records and no CLI prints it, so it
    /// joins the kept readings here and is not written to their file.
    fn take_limits(&mut self) {
        self.readings.retain(|kept| kept.agent != Agent::Codex);
        let read = self.outside.read.as_ref();
        self.readings
            .extend(read.and_then(|read| read.limits.clone()));
    }

    fn recount(&mut self) {
        let chosen = spend::within(&self.entries, self.span, self.clock);
        let keyed = |entry: &&Entry| !entry.billing.is_login();
        // A subscription's allowance is measured on its own turns only.
        let login: Vec<Entry> = self
            .entries
            .iter()
            .filter(|entry| entry.billing.is_login())
            .cloned()
            .collect();
        // A card for each hosted agent the app knows something about.
        let known = |agent: &Agent| {
            let plan = self.plans.iter().find(|(known, _)| known == agent);
            let used = self.entries.iter().any(|entry| entry.agent == *agent);
            let read = history::latest(&self.readings, *agent).is_some();
            (plan.is_some() || ((used || read) && !agent.runs_locally()))
                .then(|| plans::report(*agent, plan.map(|(_, plan)| plan), &login, self.clock))
        };
        let reports: Vec<Report> = Agent::ALL.iter().filter_map(known).collect();
        let advice = advice::all(
            &login,
            &reports,
            &self.readings,
            &self.hits,
            &self.projects,
            self.clock,
        );
        self.figures = Figures {
            reports,
            advice,
            total: Tally::of(chosen.iter().copied()),
            login: Tally::of(chosen.iter().copied().filter(|entry| !keyed(entry))),
            keyed: Tally::of(chosen.iter().copied().filter(keyed)),
            agents: spend::by_agent(&chosen),
            models: spend::by_model(&chosen),
            projects: spend::by_project(&chosen, &self.projects),
            share: spend::local_share(&chosen),
            hours: spend::busiest_hours(&chosen, self.clock),
            days: spend::by_day(
                &self.entries,
                self.clock,
                Span::Month.days() + plot::LEAD_DAYS,
            ),
            flows: flow::flows(&chosen, &self.projects),
            since: (self.entries.iter().map(|entry| entry.at).min()).map(|at| self.clock.day(at)),
        };
    }

    pub fn update(&mut self, id: u64, message: UsageMessage) -> Task<Message> {
        match message {
            UsageMessage::Span(span) => {
                self.span = span;
                self.clock = clock();
                self.recount();
                return self.outside.load(id, self.clock, false);
            }
            UsageMessage::Outside(message) => {
                let task = self.outside.update(id, message, clock());
                self.take_limits();
                self.recount();
                return task;
            }
            UsageMessage::DailyNumbers(shown) => self.daily_numbers = Some(shown),
            UsageMessage::Flows(shown) => self.flow_numbers = shown,
            UsageMessage::RefreshAllowance if !self.asking => {
                self.asking = true;
                return ask(id, clock().now);
            }
            UsageMessage::RefreshAllowance => {}
            UsageMessage::Allowance(failures) => {
                self.asking = false;
                self.failures = failures.to_vec();
                self.refresh();
            }
        }
        Task::none()
    }

    pub fn scroll_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("usage-{id}"))
    }

    pub fn status_note(&self) -> String {
        match self.entries.len() {
            1 => String::from("1 turn"),
            turns => format!("{turns} turns"),
        }
    }

    fn head(&self, id: u64) -> Element<'_, Message> {
        let mut head = row![].spacing(space::M).align_y(Alignment::Center);
        for span in Span::ALL {
            head = head.push(
                button(label(span.label()).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(self.span == span))
                    .on_press(Message::Usage(id, UsageMessage::Span(span))),
            );
        }
        let note = match (self.asking, self.failures.is_empty()) {
            (true, _) => String::from("Asking the CLIs..."),
            (false, true) => String::new(),
            (false, false) => format!("Not read: {}", self.failures.join(". ")),
        };
        let refresh = button(label("Refresh allowance").style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::quiet)
            .on_press_maybe(
                (!self.asking).then_some(Message::Usage(id, UsageMessage::RefreshAllowance)),
            );
        head.push(Space::new().width(Length::Fill))
            .push(meta(note))
            .push(refresh)
            .into()
    }

    fn tiles(&self) -> Element<'_, Message> {
        let figures = &self.figures;
        let total = figures.total;
        let login = figures.login;
        let cost = match login.cost {
            Some(cost) => (
                money(Some(cost)),
                format!("printed for {} of {} turns", login.priced, login.turns),
            ),
            None => (String::from("none"), String::from("no CLI printed a cost")),
        };
        let share = figures.share;
        let reported = || String::from("as each CLI reported");
        let tiles = row![
            tile(
                "Turns",
                thousands(total.turns),
                String::from("counted by this app")
            ),
            tile("Tokens in", thousands(total.input), reported()),
            tile("Tokens out", thousands(total.output), reported()),
            tile("API-equivalent cost", cost.0, cost.1),
            tile(
                "Ran on this Mac",
                percent(share.local_turns, share.turns),
                format!(
                    "{} of {}",
                    thousands(share.local_turns),
                    count(share.turns, "turn")
                ),
            ),
        ]
        .spacing(space::M);
        let keyed = figures.keyed;
        let tiles = match keyed.turns {
            0 => tiles,
            turns => tiles.push(tile(
                "Billed to API keys",
                money(keyed.cost),
                format!(
                    "{}, {}",
                    crate::chat::billing::KEY_LABEL,
                    count(turns, "turn")
                ),
            )),
        };
        let busiest = figures.hours.iter().take(3);
        let busiest: Vec<String> = busiest
            .map(|(hour, turns)| format!("{hour:02}:00 ({})", count(*turns, "turn")))
            .collect();
        let mut body = column![tiles].spacing(space::M);
        if !busiest.is_empty() {
            body = body.push(meta(format!("Busiest hours: {}.", busiest.join(", "))));
        }
        body.into()
    }

    /// One bar and one table row for each line, longest first.
    fn breakdown<'a>(title: &'a str, first: &'a str, lines: &'a [Line]) -> Element<'a, Message> {
        let most = lines.iter().map(|line| line.tally.tokens()).max();
        let numbers = ["Tokens", "Turns", "In", "Out", "Printed cost"].map(number_head);
        let [tokens, turns, input, output, cost] = numbers;
        let names = [meta(first), meta(""), tokens, turns, input, output, cost];
        let mut table = column![cells(names)].spacing(space::S);
        for line in lines {
            let slot = line.agent.and_then(slot_of);
            let series = slot.map_or(Series::Plain, Series::Agent);
            // A model belongs to an agent, so its row names both.
            let agent = line.agent.map(Agent::label);
            let name = match agent.filter(|agent| *agent != line.name) {
                Some(agent) => format!("{agent}, {}", line.name),
                None => line.name.clone(),
            };
            let tally = line.tally;
            let cost = tally.cost.map(|cost| money(Some(cost)));
            table = table.push(cells([
                row![swatch(series), label(name)]
                    .spacing(space::M)
                    .align_y(Alignment::Center)
                    .into(),
                chart::bar(series, tally.tokens(), most.unwrap_or(0)),
                number(thousands(tally.tokens())),
                number(thousands(tally.turns)),
                number(thousands(tally.input)),
                number(thousands(tally.output)),
                number(cost.unwrap_or_else(|| String::from("none"))),
            ]));
        }
        let source = "tokens as each CLI reported, turns counted by this app";
        column![heading(title, source), table]
            .spacing(space::M)
            .into()
    }

    fn share(&self) -> Element<'_, Message> {
        let share = self.figures.share;
        let line = |name: &'static str, local: u64, all: u64| -> Element<'_, Message> {
            let words = format!(
                "{name}: {} on this Mac, {} hosted ({} on this Mac)",
                thousands(local),
                thousands(all - local),
                percent(local, all)
            );
            column![chart::split(local, all), meta(words)]
                .spacing(space::XS)
                .into()
        };
        let named = |series, name: &'static str| {
            row![swatch(series), meta(name)]
                .spacing(space::S)
                .align_y(Alignment::Center)
        };
        let key = row![
            named(Series::Local, "On this Mac"),
            named(Series::Plain, "Hosted")
        ];
        let key = key.spacing(space::XL);
        column![
            heading("Local and hosted", "counted by this app"),
            key,
            line("Turns", share.local_turns, share.turns),
            line("Tokens", share.local_tokens, share.tokens),
        ]
        .spacing(space::M)
        .into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let mut body = column![self.head(id)].spacing(space::HUGE);
        let figures = &self.figures;
        let refused = self.refused.as_deref();
        let plans = allowance::subscriptions(&figures.reports, &self.readings, refused, self.clock);
        let mut rest = column![].spacing(space::HUGE);
        if self.entries.is_empty() {
            body = body.push(
                text("No chat turns yet. Each finished reply in a chat pane is counted here.")
                    .size(size::LABEL)
                    .style(style::muted),
            );
            body = body.push(self.outside.pointer(id, self.span, self.clock));
        } else {
            let shown = self.daily_numbers.unwrap_or(self.span.days() <= 7);
            body = body
                .push(self.tiles())
                .push(self.outside.pointer(id, self.span, self.clock))
                .push(allowance::observations(&figures.advice))
                .push(chart::daily(
                    id,
                    &figures.days,
                    figures.since,
                    self.span,
                    shown,
                ));
            if figures.total.turns == 0 {
                let window = self.span.label();
                body = body.push(meta(format!("No turns in this window: {window}.")));
            } else {
                if !figures.flows.is_empty() {
                    rest = rest.push(flow::view(id, &figures.flows, self.flow_numbers));
                }
                rest = rest
                    .push(Self::breakdown("By agent", "Agent", &figures.agents))
                    .push(Self::breakdown(
                        "By model",
                        "Model the chat asked for",
                        &figures.models,
                    ))
                    .push(Self::breakdown("By project", "Project", &figures.projects))
                    .push(self.share());
            }
        }
        body = body
            .push(plans)
            .push(rest)
            .push(meta(SOURCES))
            .push(self.outside.view(id, self.span, self.clock));
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .id(Self::scroll_id(id))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }
}

const SOURCES: &str = "In this app. Counted by this app: turns, days, hours, projects. Printed by a CLI: tokens, cost, allowance. Typed by you: plans and prices. A figure a CLI does not print is not estimated.";

/// How long one CLI may take to say what allowance is left.
pub(super) const ASK_TIMEOUT: Duration = Duration::from_secs(20);

/// Asks each installed agent's CLI for its allowance, off the window's
/// thread, and keeps what it printed with `now` as the time it was read.
fn ask(id: u64, now: u64) -> Task<Message> {
    let asked = move || {
        let dir = crate::shell::store::state_dir();
        let mut failures = Vec::new();
        for agent in crate::chat::harness::available() {
            let kept = match crate::chat::quota::ask(agent, ASK_TIMEOUT) {
                Ok(Some(quota)) => match &dir {
                    Some(dir) => history::record(dir, agent, &quota, now).map(|_| ()),
                    None => Ok(()),
                }
                .map_err(|error| error.to_string()),
                Ok(None) => Ok(()),
                Err(error) => Err(error),
            };
            failures.extend(
                kept.err()
                    .map(|error| format!("{}: {error}", agent.label())),
            );
        }
        failures
    };
    Task::perform(
        async move {
            let asked = tokio::task::spawn_blocking(asked);
            asked.await.unwrap_or_else(|error| vec![error.to_string()])
        },
        move |failures| Message::Usage(id, UsageMessage::Allowance(Arc::new(failures))),
    )
}

fn slot_of(agent: Agent) -> Option<usize> {
    Agent::ALL.iter().position(|known| *known == agent)
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn meta<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(words).size(size::META).style(style::muted).into()
}

/// The name of a column of numbers, set over their right edge.
fn number_head<'a>(name: &'a str) -> Element<'a, Message> {
    container(meta(name))
        .width(Length::Fill)
        .align_x(Alignment::End)
        .into()
}

fn number<'a>(words: String) -> Element<'a, Message> {
    label(words)
        .width(Length::Fill)
        .align_x(Horizontal::Right)
        .into()
}

/// A section's name, and where its figures come from.
fn heading<'a>(title: &'a str, source: &'a str) -> Element<'a, Message> {
    let title = text(title).size(size::HEADING).font(style::ui_strong());
    row![title, meta(source)]
        .spacing(space::L)
        .align_y(Alignment::End)
        .into()
}

fn swatch<'a>(series: Series) -> Element<'a, Message> {
    marks::mark(series, marks::SWATCH, marks::SWATCH, End::All)
}

fn tile<'a>(name: &'a str, value: String, source: String) -> Element<'a, Message> {
    let words = column![meta(name), text(value).size(size::SUBTITLE), meta(source)];
    container(words.spacing(space::XS))
        .padding(Padding::from([space::L, space::XL]))
        .width(Length::Fill)
        .style(style::well(true))
        .into()
}

/// A table row: a wide name, a wide bar, then the numbers.
fn cells<'a, const N: usize>(values: [Element<'a, Message>; N]) -> Element<'a, Message> {
    let mut line = row![].spacing(space::L).align_y(Alignment::Center);
    for (index, value) in values.into_iter().enumerate() {
        let portion = if index < 2 { 5 } else { 2 };
        line = line.push(container(value).width(Length::FillPortion(portion)));
    }
    line.into()
}

/// A count with its noun, as in "1 turn" and "12 turns".
fn count(value: u64, noun: &str) -> String {
    let plural = if value == 1 { "" } else { "s" };
    format!("{} {noun}{plural}", thousands(value))
}

/// A share as a whole percentage, or a dash when there is nothing to share.
fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return String::from("-");
    }
    // Counts stay far below 2^52, where f64 stops being exact.
    format!("{:.0}%", part as f64 * 100.0 / whole as f64)
}

/// A price as the chat shows it, or "unknown" when the agent gave none.
fn money(cost: Option<f64>) -> String {
    match cost {
        Some(0.0) => String::from("$0"),
        Some(cost) => format!("${cost:.2}"),
        None => String::from("unknown"),
    }
}

/// A count with commas between groups of three, as in 12,580.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_grouped_in_threes() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(12_580), "12,580");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn a_missing_price_says_so() {
        assert_eq!(money(None), "unknown");
        assert_eq!(money(Some(0.0)), "$0");
        assert_eq!(money(Some(1.234)), "$1.23");
    }

    #[test]
    fn shares_and_counts_read_as_words() {
        assert_eq!(percent(30, 120), "25%");
        assert_eq!(percent(0, 0), "-");
        assert_eq!(count(1, "turn"), "1 turn");
        assert_eq!(count(1200, "turn"), "1,200 turns");
        assert_eq!(slot_of(Agent::Codex), Some(1));
    }
}
