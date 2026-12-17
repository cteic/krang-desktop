//! The shown day as a timeline: hours down the side, the calendar's events
//! in one track and the person's own hours in the other, and a line at the
//! time now.

use iced::widget::{
    Space, button, column, container, mouse_area, opaque, row, scrollable, stack, text, tooltip,
};
use iced::{Element, Length, Padding};

use crate::shell::worklog::looks::Hue;
use crate::shell::worklog::totals::{self, Names, spell};
use crate::shell::worklog::zone::{DAY, Zone, clock_text};
use crate::shell::worklog::{Draft, Kind, Log, Record};
use crate::style::{self, Block, measure, size, space};

use super::{Message, meta};

/// What a click on a timeline asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Plan an hour from so many minutes after the day's midnight.
    Plan(i64),
    /// A planned block was worked as planned: make it an entry.
    Done(u64),
    /// Take a planned block away.
    Remove(u64),
    /// Show the day by itself, with room for more.
    Open,
}

/// The hour the timeline starts at unless something is earlier.
pub const MORNING: i64 = 7;
const DAY_MINUTES: i64 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// An event, in its calendar's colour.
    Event(Hue),
    /// An entry of the worklog. A running timer ends now.
    Worked,
    /// A planned block, by its id in the worklog.
    Planned(u64),
}

/// Something with a start and an end on the shown day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub what: What,
    pub title: String,
    /// The times as words, and what kind of block it is.
    pub note: String,
    /// Minutes from the day's midnight. A start before it or an end after
    /// the next one is drawn at the edge.
    pub start: i64,
    pub end: i64,
}

/// Minutes from a day's midnight to a moment, as the clock on the wall
/// counts them.
pub fn minute(zone: &Zone, day: i64, moment: i64) -> i64 {
    (zone.wall(moment) - day * DAY).div_euclid(60)
}

/// The entries and planned blocks of a day, as the timeline draws them.
pub fn mine(log: &Log, names: &Names, zone: &Zone, day: i64, now: u64) -> Vec<Item> {
    let shown = totals::on_day(log, Kind::Entry, zone, day, now);
    let plans = totals::on_day(log, Kind::Plan, zone, day, now);
    let drawn = shown.iter().chain(&plans);
    drawn
        .map(|record| drawn_on(record, names, zone, day, now))
        .collect()
}

fn drawn_on(record: &Record, names: &Names, zone: &Zone, day: i64, now: u64) -> Item {
    let clock = |moment| clock_text(zone.wall(moment));
    let (start, end) = (record.start as i64, record.end.unwrap_or(now) as i64);
    let length = spell(record.seconds(now));
    let span = format!("{} to {}", clock(start), clock(end));
    let (what, note) = match (record.kind, record.end) {
        // Short, because the block also holds two buttons.
        (Kind::Plan, _) => (What::Planned(record.id), format!("Plan {span}")),
        (Kind::Entry, Some(_)) => (What::Worked, format!("{span} · worked {length}")),
        (Kind::Entry, None) => {
            let since = clock(start);
            (What::Worked, format!("since {since} · timer running"))
        }
    };
    Item {
        what,
        title: names.name(&record.project),
        note,
        start: minute(zone, day, start),
        end: minute(zone, day, end),
    }
}

/// A planned hour on a project, from so many minutes after a day's
/// midnight. It is cut at the next midnight.
pub fn planned(
    log: &Log,
    project: &str,
    zone: &Zone,
    day: i64,
    minutes: i64,
    now: u64,
) -> Result<Record, String> {
    let minutes = (minutes - minutes.rem_euclid(15)).clamp(0, DAY_MINUTES - 15);
    let end = (minutes + 60).min(DAY_MINUTES);
    let moment = |minutes: i64| zone.moment(day * DAY + minutes * 60) as u64;
    let draft = Draft {
        project: project.to_string(),
        start: moment(minutes),
        end: moment(end),
        note: String::new(),
    };
    log.add(Kind::Plan, draft, now)
}

/// Where an item is drawn: how far down, how tall, and in which lane of
/// which group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub top: f32,
    pub height: f32,
    pub group: usize,
    pub lane: usize,
}

/// Items whose drawn boxes touch in time, directly or through another.
/// They share the track's width in lanes. An item alone is a group of one
/// and has the whole width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub top: f32,
    pub bottom: f32,
    pub lanes: usize,
}

/// The hour the timeline starts at: the morning, or the hour of the
/// earliest item when that is earlier, or midnight when asked.
pub fn first_hour(items: &[&Item], whole: bool) -> i64 {
    let earliest = items
        .iter()
        .map(|item| item.start.clamp(0, DAY_MINUTES - 1) / 60);
    match whole {
        true => 0,
        false => earliest.min().unwrap_or(MORNING).min(MORNING),
    }
}

fn down(minutes: i64, first: i64) -> f32 {
    (minutes - first * 60) as f32 * measure::HOUR / 60.0
}

/// A place for each item, in the order given, and the groups they form.
pub fn place(items: &[Item], first: i64) -> (Vec<Place>, Vec<Group>) {
    let end_of_day = down(DAY_MINUTES, first);
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|index| (items[*index].start, std::cmp::Reverse(items[*index].end)));
    let nowhere = Place {
        top: 0.0,
        height: 0.0,
        group: 0,
        lane: 0,
    };
    let mut places = vec![nowhere; items.len()];
    let mut groups: Vec<Group> = Vec::new();
    // How far down each lane of the newest group is used.
    let mut lanes: Vec<f32> = Vec::new();
    for index in order {
        let item = &items[index];
        let start = item.start.clamp(first * 60, DAY_MINUTES);
        let end = item.end.clamp(start, DAY_MINUTES);
        let height = (down(end, first) - down(start, first)).max(measure::BLOCK);
        // A short block at the end of the day is moved up to fit.
        let top = down(start, first).min(end_of_day - height);
        let clear = |used: &f32| *used <= top + 0.01;
        if groups.last().is_none_or(|group| clear(&group.bottom)) {
            lanes.clear();
            groups.push(Group {
                top,
                bottom: top,
                lanes: 0,
            });
        }
        let lane = lanes.iter().position(clear).unwrap_or(lanes.len());
        if lane == lanes.len() {
            lanes.push(0.0);
        }
        lanes[lane] = top + height;
        let group = groups.len() - 1;
        groups[group].bottom = groups[group].bottom.max(top + height);
        groups[group].lanes = lanes.len();
        places[index] = Place {
            top,
            height,
            group,
            lane,
        };
    }
    (places, groups)
}

/// An item as a block. In a track with no `room` for buttons a click on it
/// opens the day.
fn block<'a>(
    item: &'a Item,
    height: f32,
    room: bool,
    send: impl Fn(Act) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let kind = match item.what {
        What::Event(hue) => Block::Event(hue),
        What::Worked => Block::Worked,
        What::Planned(_) => Block::Planned,
    };
    let one_line =
        |words: &'a str, size: f32| text(words).size(size).wrapping(text::Wrapping::None);
    let mut words = column![one_line(&item.title, size::META)];
    // Two lines need room for both.
    if height >= 2.0 * measure::BLOCK {
        words = words.push(one_line(&item.note, size::TAG));
    }
    let mut inside = row![container(words).width(Length::Fill).clip(true)];
    if let What::Planned(id) = item.what
        && room
    {
        let act = |name: &'static str, act: Act| {
            button(text(name).size(size::META).style(style::inherit))
                .padding(Padding::from([space::NONE, space::S]))
                .style(style::list_row(false))
                .on_press(send(act))
        };
        inside = inside
            .push(act("Done", Act::Done(id)))
            .push(act("Remove", Act::Remove(id)));
    }
    let pad = if height > measure::BLOCK {
        space::XXS
    } else {
        space::NONE
    };
    let inside = container(inside.spacing(space::XS))
        .padding(Padding::from([pad, space::S]))
        .width(Length::Fill);
    // An event has its calendar's colour down its side, which worked and
    // planned blocks do not.
    let inside: Element<'a, Message> = match item.what {
        What::Event(hue) => row![style::calendar::edge(hue), inside]
            .height(Length::Fill)
            .into(),
        What::Worked | What::Planned(_) => inside.into(),
    };
    let block = container(inside)
        .width(Length::Fill)
        .height(height)
        .clip(true)
        .style(style::block(kind));
    // A short or narrow block cuts its words off, so pointing at it shows
    // them whole.
    let whole = column![
        text(item.title.as_str()).size(size::META),
        text(item.note.as_str()).size(size::TAG)
    ];
    let whole = container(whole)
        .padding(Padding::from([space::S, space::L]))
        .style(style::overlay_panel);
    let block = tooltip(block, whole, tooltip::Position::FollowCursor);
    // A click on a block is not a click on the free slot under it.
    if room {
        opaque(block)
    } else {
        opaque(mouse_area(block).on_press(send(Act::Open)))
    }
}

/// The id of the free slot that starts so many minutes after a day's
/// midnight.
pub fn slot_id(pane: u64, day: i64, minutes: i64) -> iced::widget::Id {
    iced::widget::Id::from(format!("slot-{pane}-{day}-{minutes}"))
}

/// The lines of one hour. With `slots`, the day they are on, each quarter
/// of the hour is a slot that plans a block when it is clicked.
fn hour<'a>(
    pane: u64,
    hour: i64,
    slots: Option<i64>,
    send: impl Fn(Act) -> Message,
) -> Element<'a, Message> {
    let mut lines = column![style::hline()];
    let Some(day) = slots else {
        return lines
            .push(Space::new().height(measure::HOUR - measure::LINE))
            .into();
    };
    for quarter in 0..4 {
        let minutes = hour * 60 + quarter * 15;
        let line = if quarter == 0 { measure::LINE } else { 0.0 };
        let slot = button(Space::new())
            .width(Length::Fill)
            .height(measure::HOUR / 4.0 - line)
            .padding(space::NONE)
            .style(style::list_row(false))
            .on_press(send(Act::Plan(minutes)));
        lines = lines.push(container(slot).id(slot_id(pane, day, minutes)));
    }
    lines.into()
}

/// One track: hour lines, its items over them, and the now line.
pub struct Track<'a> {
    pub items: &'a [Item],
    /// The hour it starts at.
    pub first: i64,
    /// Minutes from midnight now, when the track's day is today.
    pub now: Option<i64>,
    /// The day its free times plan a block on. None plans nothing.
    pub slots: Option<i64>,
    /// Whether its blocks are wide enough for buttons.
    pub room: bool,
}

pub fn track<'a>(
    pane: u64,
    track: &Track<'a>,
    send: impl Fn(Act) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let Track {
        items,
        first,
        now,
        slots,
        room,
    } = *track;
    let mut grid = column![];
    for at in first..24 {
        grid = grid.push(hour(pane, at, slots, send));
    }
    let (places, groups) = place(items, first);
    let mut blocks = column![].width(Length::Fill);
    let mut used = 0.0;
    for (index, group) in groups.iter().enumerate() {
        let mut across = row![].spacing(space::XXS).height(group.bottom - group.top);
        for lane in 0..group.lanes {
            let mut down_lane = column![].width(Length::Fill);
            let mut used = group.top;
            let mut inside: Vec<(&Item, &Place)> = items.iter().zip(&places).collect();
            inside.retain(|(_, place)| place.group == index && place.lane == lane);
            inside.sort_by(|a, b| a.1.top.total_cmp(&b.1.top));
            for (item, place) in inside {
                down_lane = down_lane
                    .push(Space::new().height(place.top - used))
                    .push(block(item, place.height, room, send));
                used = place.top + place.height;
            }
            across = across.push(down_lane);
        }
        blocks = blocks
            .push(Space::new().height(group.top - used))
            .push(across);
        used = group.bottom;
    }
    let mut layers = stack![grid, blocks];
    if let Some(now) = now.filter(|now| *now >= first * 60) {
        let above = Space::new().height(down(now, first));
        layers = layers.push(column![above, style::now_line()]);
    }
    container(layers).width(Length::Fill).into()
}

/// The names of the hours from the first one, down the side.
pub fn hours<'a>(first: i64) -> Element<'a, Message> {
    let mut names = column![].width(measure::HOUR_NAME);
    for hour in first..24 {
        let name = text(format!("{hour:02}:00"))
            .size(size::TAG)
            .style(style::muted);
        names = names.push(container(name).height(measure::HOUR));
    }
    names.into()
}

/// An event that lasts the whole day, in the strip over the timeline.
pub fn whole_day<'a>(title: &'a str, hue: Hue) -> Element<'a, Message> {
    let words = text(title).size(size::META).wrapping(text::Wrapping::None);
    let words = container(words)
        .padding(Padding::from([space::XXS, space::S]))
        .width(Length::Fill);
    container(row![style::calendar::edge(hue), words].height(Length::Shrink))
        .width(Length::Fill)
        .clip(true)
        .style(style::block(Block::Event(hue)))
        .into()
}

/// What the timeline draws for one day.
pub struct Day<'a> {
    /// Which day it is.
    pub day: i64,
    /// The calendar's events with a time.
    pub events: &'a [Item],
    /// The titles of the events that last the whole day, and the colours
    /// of their calendars.
    pub all_day: &'a [(String, Hue)],
    /// The person's own entries and planned blocks.
    pub mine: &'a [Item],
    /// Minutes from midnight now, when the shown day is today.
    pub now: Option<i64>,
    /// Start at midnight and not at the morning.
    pub whole: bool,
}

pub fn scroll_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("worklog-day-{id}"))
}

pub fn view<'a>(
    id: u64,
    day: &Day<'a>,
    send: impl Fn(Act) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let every: Vec<&Item> = day.events.iter().chain(day.mine).collect();
    let first = first_hour(&every, day.whole);
    let gutter = || Space::new().width(measure::HOUR_NAME);
    let mut strip = column![].spacing(space::XXS).width(Length::Fill);
    for (title, hue) in day.all_day {
        strip = strip.push(whole_day(title, *hue));
    }
    let head = row![
        gutter(),
        column![meta("Calendar"), strip]
            .spacing(space::XS)
            .width(Length::Fill),
        container(meta("Your hours and plan")).width(Length::Fill),
    ]
    .spacing(space::M);
    let side = |items, slots| Track {
        items,
        first,
        now: day.now,
        slots,
        room: true,
    };
    let tracks = row![
        hours(first),
        track(id, &side(day.events, None), send),
        track(id, &side(day.mine, Some(day.day)), send),
    ]
    .spacing(space::M);
    let tracks = scrollable(container(tracks).padding(Padding::default().right(space::XL)))
        .id(scroll_id(id))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill);
    // The names stand over the tracks, which leave room for a scrollbar.
    let head = container(head).padding(Padding::default().right(space::XL));
    column![head, tracks].spacing(space::M).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(start: i64, end: i64) -> Item {
        Item {
            what: What::Event(Hue::Blue),
            title: String::new(),
            note: String::new(),
            start,
            end,
        }
    }

    #[test]
    fn an_item_is_drawn_at_its_time_and_never_shorter_than_a_line() {
        let items = [
            item(9 * 60, 10 * 60),
            item(12 * 60, 12 * 60 + 5),
            item(15 * 60, 15 * 60 + 15),
        ];
        let (places, groups) = place(&items, MORNING);
        // Nothing overlaps: three groups of one, each the whole width.
        assert!(groups.len() == 3 && groups.iter().all(|group| group.lanes == 1));
        // 09:00 is two hours below 07:00, and an hour is one HOUR tall.
        assert_eq!(
            (places[0].top, places[0].height),
            (2.0 * measure::HOUR, measure::HOUR)
        );
        assert_eq!(
            (places[1].top, places[1].height),
            (5.0 * measure::HOUR, measure::BLOCK)
        );
        assert_eq!(
            places[2].height,
            measure::BLOCK,
            "a quarter hour is under a line"
        );
        // From midnight the same item is seven hours further down.
        assert_eq!(place(&items, 0).0[0].top, 9.0 * measure::HOUR);
    }

    #[test]
    fn overlapping_items_share_the_width_and_later_ones_reuse_a_lane() {
        let items = [
            item(9 * 60, 10 * 60),
            item(9 * 60 + 30, 11 * 60),
            item(10 * 60, 10 * 60 + 30),
            // Five minutes, drawn a line tall: the next one starts inside it.
            item(13 * 60, 13 * 60 + 5),
            item(13 * 60 + 10, 14 * 60),
            // Alone in the evening. What an item is does not move it.
            Item {
                what: What::Worked,
                ..item(18 * 60, 19 * 60)
            },
        ];
        let (places, groups) = place(&items, MORNING);
        let at: Vec<(usize, usize)> = places
            .iter()
            .map(|place| (place.group, place.lane))
            .collect();
        assert_eq!(at, [(0, 0), (0, 1), (0, 0), (1, 0), (1, 1), (2, 0)]);
        let lanes: Vec<usize> = groups.iter().map(|group| group.lanes).collect();
        assert_eq!(lanes, [2, 2, 1]);
        // The first group runs from 09:00 to 11:00.
        assert_eq!(
            (groups[0].top, groups[0].bottom),
            (2.0 * measure::HOUR, 4.0 * measure::HOUR)
        );
    }

    #[test]
    fn items_outside_the_day_are_drawn_at_its_edges() {
        // From yesterday 23:00 to 08:00, and from 23:50 into tomorrow.
        let items = [item(-60, 8 * 60), item(23 * 60 + 50, 25 * 60)];
        let (places, _) = place(&items, 0);
        assert_eq!(
            (places[0].top, places[0].height),
            (0.0, 8.0 * measure::HOUR)
        );
        let bottom = 24.0 * measure::HOUR;
        assert_eq!(places[1].top + places[1].height, bottom);
        assert_eq!(places[1].height, measure::BLOCK);
        // The timeline starts at the morning, or earlier when it must.
        assert_eq!(first_hour(&[], false), MORNING);
        assert_eq!(first_hour(&[&item(5 * 60 + 30, 6 * 60)], false), 5);
        assert_eq!(first_hour(&[&items[0]], false), 0);
        assert_eq!(first_hour(&[&item(9 * 60, 10 * 60)], false), MORNING);
        assert_eq!(first_hour(&[&item(9 * 60, 10 * 60)], true), 0);
    }
}
