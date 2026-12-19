//! A week as seven tracks side by side, Monday first. Events, entries and
//! planned blocks share a day's track, and those that overlap sit side by
//! side in it.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding};

use crate::app::worklog::timeline::{self, Act, Item, Track};
use crate::shell::worklog::zone::weekday_label;
use crate::style::{self, measure, size, space};

use super::{Message, OneDay};

/// The most whole-day events a day of the week names. A click on the rest
/// shows the day, which names them all.
const MOST_WHOLE_DAYS: usize = 3;

pub struct Week<'a> {
    pub days: &'a [OneDay],
    pub today: i64,
    /// Minutes from midnight now.
    pub now: i64,
    /// Start at midnight and not at the morning.
    pub whole: bool,
}

/// The name of a day over its column, and its whole-day events.
fn head<'a>(
    day: &'a OneDay,
    today: bool,
    send: impl Fn(Act) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let open = |words: String| {
        let words = text(words).size(size::META).style(style::inherit);
        let words = if today {
            words.font(style::ui_strong())
        } else {
            words
        };
        button(words)
            .width(Length::Fill)
            .padding(Padding::from([space::XXS, space::S]))
            .style(style::toggle(today))
            .on_press(send(Act::Open))
    };
    let mut head = column![open(weekday_label(day.day))].spacing(space::XXS);
    let titles = &day.calendar.all_day;
    // The line that counts the rest takes the place of one of them.
    let named = match titles.len() {
        all @ 0..=MOST_WHOLE_DAYS => all,
        _ => MOST_WHOLE_DAYS - 1,
    };
    for (title, hue) in &titles[..named] {
        head = head.push(timeline::whole_day(title, *hue));
    }
    if titles.len() > named {
        let rest = text(format!("{} more", titles.len() - named)).size(size::META);
        let rest = button(rest.style(style::inherit))
            .width(Length::Fill)
            .padding(Padding::from([space::XXS, space::S]))
            .style(style::quiet);
        head = head.push(rest.on_press(send(Act::Open)));
    }
    head.width(Length::Fill).into()
}

pub fn view<'a>(
    id: u64,
    week: &Week<'a>,
    send: impl Fn(i64, Act) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let every: Vec<&Item> = week.days.iter().flat_map(|day| &day.items).collect();
    let first = timeline::first_hour(&every, week.whole);
    let mut heads = row![Space::new().width(measure::HOUR_NAME)].spacing(space::M);
    let mut tracks = row![timeline::hours(first)].spacing(space::M);
    for day in week.days {
        let number = day.day;
        let send = move |act| send(number, act);
        let today = number == week.today;
        heads = heads.push(head(day, today, send));
        let track = Track {
            items: &day.items,
            first,
            now: today.then_some(week.now),
            slots: Some(number),
            room: false,
        };
        tracks = tracks.push(timeline::track(id, &track, send));
    }
    // The names stand over the tracks, which leave room for a scrollbar.
    let beside = Padding::default().right(space::XL);
    let tracks = scrollable(container(tracks).padding(beside))
        .id(timeline::scroll_id(id))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill);
    column![container(heads).padding(beside), tracks]
        .spacing(space::M)
        .into()
}
