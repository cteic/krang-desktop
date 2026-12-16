//! The subscriptions part of the usage pane: the plan the person typed, what
//! the ledger counted for its period, what the CLI printed about allowance,
//! and the observations drawn from them.

use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::shell::spend::advice::Advice;
use crate::shell::spend::history::{Meter, Reading, latest};
use crate::shell::spend::plans::{Report, money};
use crate::shell::spend::{Clock, DAY, date};
use crate::style::chart::{End, Series, THIN, mark};
use crate::style::{self, size, space};

use super::chart::day_label;
use super::{Message, count, heading, label, meta, slot_of, swatch, thousands};

/// A moment in local time, as "15 Dec 11:00".
pub fn moment(at: u64, clock: Clock) -> String {
    let minute = (at as i64 + clock.offset).rem_euclid(3600) / 60;
    let (day, hour) = (day_label(clock.day(at)), clock.hour(at));
    format!("{day} {hour:02}:{minute:02}")
}

/// Seconds since 1970 as a UTC time, as "2026-01-01 12:00 UTC".
fn utc(at: i64) -> String {
    let (year, month, day) = date(at.div_euclid(DAY as i64));
    let of_day = at.rem_euclid(DAY as i64);
    let (hour, minute) = (of_day / 3600, of_day % 3600 / 60);
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// What to say when no reading of an agent's allowance is kept.
fn unread(agent: Agent) -> &'static str {
    match agent {
        Agent::Antigravity => {
            "No reading kept yet. Refresh allowance asks `agy usage --json`, which spends no turn."
        }
        Agent::Claude => {
            "Claude Code prints its limits inside a turn's stream. No reading is kept yet."
        }
        Agent::Codex => {
            "Codex writes its limits in its own session records. No reading from the last 30 days, or the records are not read: see Outside Krang Desktop."
        }
        _ => "This CLI prints no allowance, so none is shown.",
    }
}

fn fact<'a>(name: &'a str, value: String, source: &'a str) -> Element<'a, Message> {
    row![
        container(meta(name)).width(Length::FillPortion(3)),
        label(value).width(Length::FillPortion(4)),
        container(meta(source)).width(Length::FillPortion(4)),
    ]
    .spacing(space::L)
    .into()
}

/// When a Codex limit resets. A reading is only as new as Codex's last
/// turn, so one from before the reset says so.
fn codex_reset(at: i64, clock: Clock) -> String {
    let Ok(reset) = u64::try_from(at) else {
        return String::from("no reset time printed");
    };
    let when = moment(reset, clock);
    if reset > clock.now {
        format!("resets {when}")
    } else {
        format!("reset {when}, after this reading, which no longer holds")
    }
}

/// One limit, with every figure as the CLI printed it.
fn meter<'a>(series: Series, meter: &'a Meter, clock: Clock) -> Element<'a, Message> {
    let names = [
        meter.group.as_str(),
        meter.name.as_str(),
        meter.window.as_str(),
    ];
    let names: Vec<&str> = names.into_iter().filter(|name| !name.is_empty()).collect();
    let mut said = Vec::new();
    let mut gauge: Element<'a, Message> = Space::new().into();
    if let Some(left) = meter.remaining_fraction {
        said.push(format!("{left} remaining"));
        // Drawn only inside 0 to 1, the range the CLI's own name gives it.
        if (0.0..=1.0).contains(&left) {
            let filled = (left * 1000.0).round() as u16;
            let mut line = row![].height(THIN);
            if filled > 0 {
                line = line.push(mark(series, Length::FillPortion(filled), THIN, End::All));
            }
            if filled < 1000 {
                let rest = Length::FillPortion(1000 - filled);
                line = line.push(mark(Series::Track, rest, THIN, End::All));
            }
            gauge = line.into();
        }
    }
    if let Some(used) = meter.utilization {
        said.push(format!("utilization {used}, unit not stated by the CLI"));
    }
    if let Some(used) = meter.used_percent {
        said.push(format!("{used}% used"));
    }
    match (&meter.reset_time, meter.resets_at) {
        (None, Some(reset)) if meter.used_percent.is_some() => said.push(codex_reset(reset, clock)),
        (Some(reset), _) => said.push(format!("resets {reset}")),
        (None, Some(reset)) => said.push(format!("resetsAt {reset}, which is {}", utc(reset))),
        (None, None) => said.push(String::from("no reset time printed")),
    }
    said.extend(
        meter
            .status
            .as_ref()
            .map(|status| format!("status {status}")),
    );
    row![
        label(names.join(", ")).width(Length::FillPortion(4)),
        container(gauge).width(Length::FillPortion(2)),
        container(meta(said.join(". "))).width(Length::FillPortion(5)),
    ]
    .spacing(space::L)
    .align_y(Alignment::Center)
    .into()
}

fn card<'a>(
    report: &'a Report,
    reading: Option<&'a Reading>,
    clock: Clock,
) -> Element<'a, Message> {
    let agent = report.agent;
    let series = slot_of(agent).map_or(Series::Plain, Series::Agent);
    let title = text(agent.label())
        .size(size::LABEL)
        .font(style::ui_strong());
    let title = row![swatch(series), title].spacing(space::M);
    let mut body = column![title.align_y(Alignment::Center)].spacing(space::S);

    let currency = report
        .plan
        .as_ref()
        .and_then(|plan| plan.currency.as_deref());
    let typed = "typed by you in settings.toml";
    match &report.plan {
        Some(plan) => {
            let mut words: Vec<String> = plan.plan.iter().cloned().collect();
            words.extend(
                plan.monthly
                    .map(|price| format!("{} a month", money(price, currency))),
            );
            words.extend(plan.renews_day.map(|day| format!("renews on day {day}")));
            body = body.push(fact("Plan", words.join(", "), typed));
        }
        None => {
            let how = format!(
                "none typed: add [subscriptions.{}] to settings.toml",
                agent.name()
            );
            body = body.push(fact("Plan", how, ""));
        }
    }
    let since = day_label(report.period.first_day);
    let period = if report.period.renewal {
        format!("since {since}, the renewal day")
    } else {
        format!("since {since}: 30 days, as no renewal day is typed")
    };
    let used = format!(
        "{}, {} tokens",
        count(report.turns, "turn"),
        thousands(report.tokens)
    );
    let last = match report.idle_days {
        Some(0) => String::from("today"),
        Some(days) => format!("{} ago", count(days, "day")),
        None => String::from("none in the ledger"),
    };
    let counted = "counted by this app, turns run here only";
    body = body
        .push(fact("Period", period, ""))
        .push(fact("Used this period", used, counted))
        .push(fact("Last turn", last, counted));
    if let Some(each) = report.per_turn {
        let each = format!("{} a turn", money(each, currency));
        let source = "arithmetic on your typed price: the price divided by the period's turns";
        body = body.push(fact("Plan price per turn", each, source));
    }
    let value = match report.printed_cost {
        Some(cost) => format!(
            "${cost:.2}, for {} of {}",
            report.priced,
            count(report.turns, "turn")
        ),
        None => String::from("this CLI printed no cost"),
    };
    let source = "the CLI's own figure, not money paid on the plan";
    body = body.push(fact("API-equivalent value of what you used", value, source));

    match reading {
        Some(reading) => {
            let source = match agent {
                Agent::Codex => "from Codex's own session record, written",
                _ => "printed by the CLI, read",
            };
            let read = format!("Allowance, {source} {}", moment(reading.at, clock));
            body = body.push(Space::new().height(space::XS)).push(meta(read));
            for limit in &reading.meters {
                body = body.push(meter(series, limit, clock));
            }
        }
        None => body = body.push(fact("Allowance", String::from(unread(agent)), "")),
    }
    container(body)
        .padding(Padding::from([space::L, space::XL]))
        .width(Length::Fill)
        .style(style::well(true))
        .into()
}

pub fn subscriptions<'a>(
    reports: &'a [Report],
    readings: &'a [Reading],
    refused: Option<&'a str>,
    clock: Clock,
) -> Element<'a, Message> {
    let source = "the plan is typed by you, the allowance is printed by each CLI";
    let mut body = column![heading("Subscriptions and allowance", source)].spacing(space::M);
    if let Some(refused) = refused {
        let words = format!("settings.toml was not used for subscriptions: {refused}");
        body = body.push(
            container(label(words))
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(style::well_bad),
        );
    }
    if reports.is_empty() {
        body = body.push(meta(
            "No hosted agent has a turn, a typed plan or an allowance reading yet.",
        ));
    }
    for report in reports {
        body = body.push(card(report, latest(readings, report.agent), clock));
    }
    body.into()
}

pub fn observations(found: &[Advice]) -> Element<'_, Message> {
    let source = "observations, each with what it rests on. No figure is estimated";
    let mut body = column![heading("What the numbers show", source)].spacing(space::M);
    if found.is_empty() {
        body = body.push(meta("Nothing stands out in the figures this app has."));
    }
    for advice in found {
        let words = column![label(advice.text.as_str()), meta(advice.basis.join(" "))];
        let mark = container(style::mark()).padding(Padding::default().top(space::S));
        body = body.push(row![mark, words.spacing(space::XXS)].spacing(space::M));
    }
    body.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_words() {
        // Noon UTC on 15 December 2026, one hour ahead of UTC.
        let clock = Clock {
            now: 1_797_336_000,
            offset: 3600,
        };
        assert_eq!(moment(clock.now - 30 * 60, clock), "15 Dec 12:30");
        assert_eq!(moment(clock.now - 14 * 3600, clock), "14 Dec 23:00");
        assert_eq!(utc(1_767_268_800), "2026-01-01 12:00 UTC");
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
    }

    #[test]
    fn a_codex_reading_from_before_its_reset_says_so() {
        let clock = Clock {
            now: 1_797_336_000,
            offset: 0,
        };
        assert_eq!(codex_reset(1_797_339_600, clock), "resets 15 Dec 13:00");
        let past = codex_reset(1_797_332_400, clock);
        assert!(past.starts_with("reset 15 Dec 11:00, after this reading"));
    }

    #[test]
    fn a_cli_with_no_allowance_says_so() {
        assert!(unread(Agent::Codex).contains("its own session records"));
        assert!(unread(Agent::Gemini).contains("prints no allowance"));
        assert!(unread(Agent::Antigravity).contains("agy usage --json"));
        assert!(unread(Agent::Claude).contains("turn's stream"));
    }
}
