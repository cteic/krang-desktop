//! The usage pane's charts. The bars and the split are plain containers.
//! The daily chart is drawn on a canvas, see `plot`. Each chart has its
//! numbers as text beside or under it.

use iced::widget::{Space, button, canvas, column, container, row};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::shell::spend::{Day, Span, date};
use crate::style::chart::{BAR, End, GAP, Series, THIN, mark};
use crate::style::tokens::tokens;
use crate::style::{self, space};

use super::plot::{self, MEAN_DAYS, Plot};
use super::{
    Message, UsageMessage, count, heading, label, meta, number, number_head, swatch, thousands,
};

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

pub(super) fn said(day: &Day) -> String {
    let (when, turns) = (day_label(day.day), count(day.turns, "turn"));
    format!("{when}: {} tokens in {turns}", thousands(day.total()))
}

/// The key for the mean line: a short stroke in the line's colour.
fn stroke<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(BAR + GAP)
        .height(GAP)
        .style(|theme| container::Style::default().background(tokens(theme).ink))
        .into()
}

/// Tokens per day for the last 30 days, stacked by agent, with the mean of
/// each day and the six before it as a line. A legend and the numbers of
/// the chosen window are under it.
///
/// `counted` is every day counted, oldest first: the days drawn, and before
/// them the `plot::LEAD_DAYS` that only go into the mean. `since` is the day
/// of the first turn ever counted, where the mean starts.
pub fn daily<'a>(
    id: u64,
    counted: &'a [Day],
    since: Option<i64>,
    span: Span,
    shown: bool,
) -> Element<'a, Message> {
    let lead = counted.len().saturating_sub(Span::Month.days() as usize);
    let days = &counted[lead..];
    let means = plot::means(counted, since);
    let means = &means[lead..];
    let today = days.last().map_or(0, |day| day.day);
    let chosen = |day: &Day| today - day.day < span.days();
    let plot = canvas(Plot {
        days: counted,
        since,
        drawn: days.len(),
        chosen: days.iter().filter(|day| chosen(day)).count(),
    });
    let plot = plot.width(Length::Fill).height(plot::HEIGHT);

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
    let line_name = format!("{MEAN_DAYS}-day mean");
    let key = row![stroke(), meta(line_name.clone())];
    legend = legend.push(key.spacing(space::S).align_y(Alignment::Center));
    let tallest = days.iter().max_by_key(|day| day.total());
    let tallest = tallest.map(said).unwrap_or_default();
    let window = span.label();
    let latest = match means.last().copied().flatten() {
        Some(mean) if mean.is_partial => format!(
            "The mean over the {} counted so far is {} tokens a day, \
             and the line is dashed until there are {MEAN_DAYS}.",
            count(mean.observed_days as u64, "day"),
            thousands(mean.mean.round() as u64)
        ),
        Some(mean) => format!(
            "The {line_name} is {} tokens a day today.",
            plot::mean_words(&mean)
        ),
        None => String::new(),
    };
    let note =
        format!("Tallest day, {tallest}. {latest} The strip under the columns marks {window}.");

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
        plot,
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
        let mean_head = container(meta(line_name)).width(Length::Fill);
        names.push(mean_head.align_x(Alignment::End).into());
        let mut table = column![line(names)].spacing(space::S);
        for (day, mean) in days.iter().zip(means).filter(|(day, _)| chosen(day)) {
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
            let mean = mean.as_ref().map(plot::mean_words);
            values.push(number(mean.unwrap_or_else(|| String::from("–"))));
            table = table.push(line(values));
        }
        body = body.push(table);
    }
    body.into()
}

pub(super) fn line<'a>(values: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut line = row![].spacing(space::L);
    for value in values {
        line = line.push(container(value).width(Length::FillPortion(1)));
    }
    line.into()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;

    /// 36 days that end on 15 December 2026: the last is the tallest.
    fn counted() -> Vec<Day> {
        let day = |index: i64| Day {
            day: 20_767 + index,
            turns: 1,
            tokens: [700, 0, 0, 0, 0, 0, 0, 350],
        };
        let mut days: Vec<Day> = (0..36).map(day).collect();
        days[35].turns = 2;
        days[35].tokens = [7000, 0, 0, 0, 0, 0, 0, 0];
        days
    }

    #[test]
    fn the_daily_chart_says_its_mean_in_words_and_in_the_table() {
        let days = counted();
        let mut ui = simulator(daily(7, &days, None, Span::Week, true));
        // Six days of 1,050 and one of 7,000 are 1,900 a day.
        let note = "Tallest day, 15 Dec: 7,000 tokens in 2 turns. \
                    The 7-day mean is 1,900 tokens a day today. \
                    The strip under the columns marks 7 days.";
        assert!(ui.find(note).is_ok(), "the note is not shown");
        for words in ["15 Dec", "9 Dec", "1,900", "1,050"] {
            assert!(ui.find(words).is_ok(), "{words} is not in the table");
        }
        // The table has the chosen week and no day before it.
        assert!(ui.find("8 Dec").is_err());
        assert!(ui.click("Hide the daily numbers").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent[..],
            [Message::Usage(7, UsageMessage::DailyNumbers(false))]
        ));

        let mut hidden = simulator(daily(7, &days, None, Span::Week, false));
        assert!(hidden.find(note).is_ok());
        assert!(hidden.find("1,900").is_err(), "the table is shown");
    }

    #[test]
    fn a_ledger_three_days_old_says_its_mean_is_over_three_days() {
        let mut days = counted();
        for day in &mut days[..33] {
            day.turns = 0;
            day.tokens = [0; Agent::ALL.len()];
        }
        let ui_days = days.clone();
        let mut ui = simulator(daily(7, &ui_days, Some(20_767 + 33), Span::Week, true));
        // 1,050, 1,050 and 7,000 are 3,033 a day.
        let note = "Tallest day, 15 Dec: 7,000 tokens in 2 turns. \
                    The mean over the 3 days counted so far is 3,033 tokens a day, \
                    and the line is dashed until there are 7. \
                    The strip under the columns marks 7 days.";
        assert!(ui.find(note).is_ok(), "the note is not shown");
        for words in [
            "1,050 over 1 day",
            "1,050 over 2 days",
            "3,033 over 3 days",
            "–",
        ] {
            assert!(ui.find(words).is_ok(), "{words} is not in the table");
        }
    }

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
            tokens: [1200, 0, 0, 0, 0, 0, 0, 34],
        };
        assert_eq!(said(&day), "15 Dec: 1,234 tokens in 1 turn");
    }
}
