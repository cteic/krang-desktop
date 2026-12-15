//! The usage pane's charts, drawn with plain containers: no canvas, so no
//! new dependency. Each chart has its numbers as text beside or under it.

use iced::widget::{Space, button, column, container, row, tooltip};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::shell::spend::{Day, Span, date};
use crate::style::chart::{BAR, COLUMN, End, GAP, PLOT, Series, THIN, mark};
use crate::style::{self, space};

use super::{Message, UsageMessage, count, heading, label, meta, number, swatch, thousands};

const WHOLE: u16 = 1000;

/// A value as a share of the largest, in thousandths. Anything above zero
/// gets at least one, so a small value still leaves a mark.
fn portion(value: u64, most: u64) -> u16 {
    if value == 0 || most == 0 {
        return 0;
    }
    let share = u128::from(value) * u128::from(WHOLE) / u128::from(most);
    (share as u16).clamp(1, WHOLE)
}

/// A horizontal bar, as long as `value` is of `most`.
pub fn bar<'a>(series: Series, value: u64, most: u64) -> Element<'a, Message> {
    let filled = portion(value, most);
    let mut line = row![].height(BAR);
    if filled > 0 {
        line = line.push(mark(series, Length::FillPortion(filled), BAR, End::Right));
    }
    if filled < WHOLE {
        line = line.push(Space::new().width(Length::FillPortion(WHOLE - filled)));
    }
    line.into()
}

/// One whole in two parts: `part` of `whole`, then the rest.
pub fn split<'a>(part: u64, whole: u64) -> Element<'a, Message> {
    let first = portion(part, whole);
    let mut line = row![].spacing(GAP).height(THIN);
    if first > 0 {
        line = line.push(mark(
            Series::Local,
            Length::FillPortion(first),
            THIN,
            End::All,
        ));
    }
    if first < WHOLE {
        let rest = if whole == 0 {
            Series::Track
        } else {
            Series::Plain
        };
        line = line.push(mark(
            rest,
            Length::FillPortion(WHOLE - first),
            THIN,
            End::All,
        ));
    }
    line.into()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A day as "9 Dec".
pub fn day_label(day: i64) -> String {
    let (_, month, day) = date(day);
    format!("{day} {}", MONTHS[(month as usize + 11) % 12])
}

fn said(day: &Day) -> String {
    let (when, turns) = (day_label(day.day), count(day.turns, "turn"));
    format!("{when}: {} tokens in {turns}", thousands(day.total()))
}

/// One day's column: each agent's tokens stacked from the baseline, in the
/// order of `Agent::ALL`.
fn stack<'a>(day: &Day, most: u64) -> Element<'a, Message> {
    let parts = day.tokens.iter().enumerate();
    let parts: Vec<(usize, u16)> = parts
        .map(|(slot, tokens)| (slot, portion(*tokens, most)))
        .filter(|(_, part)| *part > 0)
        .collect();
    let used: u16 = parts.iter().map(|(_, part)| part).sum();
    let mut stack = column![].spacing(GAP).max_width(COLUMN);
    if used < WHOLE {
        stack = stack.push(Space::new().height(Length::FillPortion(WHOLE - used)));
    }
    for (place, (slot, part)) in parts.iter().rev().enumerate() {
        let end = if place == 0 { End::Top } else { End::None };
        let height = Length::FillPortion(*part);
        stack = stack.push(mark(Series::Agent(*slot), Length::Fill, height, end));
    }
    let cell = container(stack)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center);
    if day.turns == 0 {
        return cell.into();
    }
    let tip = container(meta(said(day)))
        .padding(Padding::from([space::XS, space::M]))
        .style(style::overlay_panel);
    tooltip(cell, tip, tooltip::Position::Top)
        .gap(space::XS)
        .into()
}

/// Tokens per day for the last 30 days, stacked by agent, with a legend and
/// the numbers of the chosen window under it.
pub fn daily<'a>(id: u64, days: &'a [Day], span: Span, shown: bool) -> Element<'a, Message> {
    let most = days.iter().map(Day::total).max().unwrap_or(0);
    let today = days.last().map_or(0, |day| day.day);
    let chosen = |day: &Day| today - day.day < span.days();
    let mut plot = row![].spacing(GAP).height(PLOT);
    let mut under = row![].spacing(GAP).height(GAP);
    let mut dates = row![];
    for (index, day) in days.iter().enumerate() {
        plot = plot.push(stack(day, most));
        under = under.push(if chosen(day) {
            mark(Series::Plain, Length::Fill, GAP, End::None)
        } else {
            Space::new().width(Length::Fill).into()
        });
        if index % 5 == 0 {
            dates = dates.push(container(meta(day_label(day.day))).width(Length::FillPortion(5)));
        }
    }

    let mut totals = [0u64; Agent::ALL.len()];
    for day in days {
        for (slot, tokens) in day.tokens.iter().enumerate() {
            totals[slot] += tokens;
        }
    }
    let present: Vec<usize> = (0..totals.len()).filter(|slot| totals[*slot] > 0).collect();
    let mut legend = row![].spacing(space::XL);
    for slot in &present {
        let name = format!("{} {}", Agent::ALL[*slot].label(), thousands(totals[*slot]));
        let key = row![swatch(Series::Agent(*slot)), meta(name)];
        legend = legend.push(key.spacing(space::S).align_y(Alignment::Center));
    }
    let tallest = days.iter().max_by_key(|day| day.total());
    let tallest = tallest.map(said).unwrap_or_default();
    let window = span.label();
    let note = format!("Tallest day, {tallest}. The line under the columns marks {window}.");

    let words = if shown {
        "Hide the daily numbers"
    } else {
        "Show the daily numbers"
    };
    let toggle = button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::quiet)
        .on_press(Message::Usage(id, UsageMessage::DailyNumbers(!shown)));
    let mut body = column![
        heading("Tokens per day, last 30 days", "as each CLI reported"),
        legend.wrap(),
        meta(note),
        column![plot, style::hline(), under, dates].spacing(space::XXS),
        row![toggle],
    ]
    .spacing(space::M);
    if shown {
        let mut names = vec![meta("Day"), number_head("Turns")];
        names.extend(
            present
                .iter()
                .map(|slot| number_head(Agent::ALL[*slot].label())),
        );
        names.push(number_head("All"));
        let mut table = column![line(names)].spacing(space::S);
        for day in days.iter().filter(|day| chosen(day)) {
            let mut values = vec![
                label(day_label(day.day)).into(),
                number(thousands(day.turns)),
            ];
            values.extend(
                present
                    .iter()
                    .map(|slot| number(thousands(day.tokens[*slot]))),
            );
            values.push(number(thousands(day.total())));
            table = table.push(line(values));
        }
        body = body.push(table);
    }
    body.into()
}

fn number_head<'a>(name: &'a str) -> Element<'a, Message> {
    container(meta(name))
        .width(Length::Fill)
        .align_x(Alignment::End)
        .into()
}

fn line<'a>(values: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut line = row![].spacing(space::L);
    for value in values {
        line = line.push(container(value).width(Length::FillPortion(1)));
    }
    line.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_value_still_leaves_a_mark_and_nothing_leaves_none() {
        assert_eq!(portion(0, 500), 0);
        assert_eq!(portion(5, 0), 0);
        assert_eq!(portion(1, 1_000_000), 1);
        assert_eq!(portion(250, 1000), 250);
        assert_eq!(portion(1000, 1000), WHOLE);
        assert_eq!(portion(u64::MAX, u64::MAX), WHOLE);
    }

    #[test]
    fn a_day_reads_as_words() {
        // Day 20,802 is 15 December 2026.
        assert_eq!(day_label(20_802), "15 Dec");
        assert_eq!(day_label(0), "1 Jan");
        let day = Day {
            day: 20_802,
            turns: 1,
            tokens: [1200, 0, 0, 0, 0, 0, 34],
        };
        assert_eq!(said(&day), "15 Dec: 1,234 tokens in 1 turn");
    }
}
