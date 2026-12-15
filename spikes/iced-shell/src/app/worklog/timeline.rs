//! The shown day as a timeline: hours down the side, the calendar's events
//! in one track and the person's own hours in the other, and a line at the
//! time now.

use crate::style::measure;

/// The hour the timeline starts at unless something is earlier.
pub const MORNING: i64 = 7;
const DAY_MINUTES: i64 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Event,
    /// An entry of the worklog. A running timer ends now.
    Worked,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn item(start: i64, end: i64) -> Item {
        Item {
            what: What::Event,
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
