//! The daily chart's drawing: a column a day, stacked by agent, and the mean
//! of each day and the six before it as a line. Where the marks go comes
//! from `cteic_charts`. This file only paints them.
//!
//! A canvas is one picture. Nothing in it can be focused, copied or read
//! aloud, so every number drawn here is also text beside the chart.

use cteic_charts::bar_line::{
    BarLineBar, BarLineGeometry, BarLineOptions, Margin, bar_line_geometry,
};
use cteic_charts::daily::{DailyCount, DailyMean, trailing_mean};
use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::widget::text;
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, alignment, border, mouse};

use crate::shell::spend::Day;
use crate::style::chart::{COLUMN, GAP, Series, colour};
use crate::style::tokens::{mix, tokens};
use crate::style::{self, size};

use super::chart::{day_label, said};
use super::{count, thousands};

/// How many days the mean covers.
pub const MEAN_DAYS: usize = 7;
/// The days before the first one drawn that the mean needs, so that the
/// first day drawn already has a full window behind it.
pub const LEAD_DAYS: i64 = MEAN_DAYS as i64 - 1;
pub const HEIGHT: f32 = 196.0;

/// Room for the readout over the plot, the dates under it and the values
/// at its left.
const MARGIN: Margin = Margin {
    top: 24.0,
    right: 8.0,
    bottom: 26.0,
    left: 48.0,
};
/// A day with any tokens is drawn at least this tall.
const LEAST: f32 = 1.0;
const SEAM: f32 = 1.0;
const ROUND: f32 = 4.0;
const LINE: f32 = 1.75;
/// The paper-coloured edge that keeps the line apart from the columns.
const HALO: f32 = 4.5;
const DASH: [f32; 2] = [4.0, 3.0];
const DOT: f32 = 3.5;
const LABEL_GAP: f32 = 8.0;
const DATE_GAP: f32 = 9.0;

fn counts(days: &[Day]) -> Vec<DailyCount> {
    let count =
        |day: &Day| DailyCount::new(cteic_charts::Day::from_number(day.day), day.total() as f64);
    days.iter().map(count).collect()
}

/// For each day, the mean tokens a day over it and the six days before it.
/// `since` is the day of the first turn ever counted. A day before it has
/// no mean, and the first six from it are means over the days since.
pub fn means(days: &[Day], since: Option<i64>) -> Vec<Option<DailyMean>> {
    let began = |day: &Day| since.is_none_or(|since| day.day >= since);
    let before = days.iter().position(began).unwrap_or(days.len());
    let means = trailing_mean(&counts(&days[before..]), MEAN_DAYS);
    let none = std::iter::repeat_n(None, before);
    none.chain(means.into_iter().map(Some)).collect()
}

/// A mean in words: "1,900", or "1,900 over 3 days" for a short window.
pub fn mean_words(mean: &DailyMean) -> String {
    let tokens = thousands(mean.mean.round() as u64);
    if mean.is_partial {
        let days = count(mean.observed_days as u64, "day");
        format!("{tokens} over {days}")
    } else {
        tokens
    }
}

/// Where everything goes in a drawing `width` wide: the last `drawn` days
/// as bars, with the earlier days only feeding the mean.
fn geometry(days: &[Day], since: Option<i64>, drawn: usize, width: f32) -> Option<BarLineGeometry> {
    let data = counts(days);
    let first = data.get(data.len().checked_sub(drawn)?)?;
    let mut options = BarLineOptions::new(&data, f64::from(width), f64::from(HEIGHT));
    options.from = Some(first.day);
    options.mean_from = since.map(cteic_charts::Day::from_number);
    options.window_days = MEAN_DAYS;
    options.margin = MARGIN;
    bar_line_geometry(&options).ok().flatten()
}

/// A value on the axis in a few characters: 1500 is "1.5k", 2,000,000 "2M".
pub(super) fn short(value: f64) -> String {
    let (scaled, unit) = match value {
        v if v >= 1e9 => (v / 1e9, "B"),
        v if v >= 1e6 => (v / 1e6, "M"),
        v if v >= 1e3 => (v / 1e3, "k"),
        v => (v, ""),
    };
    let digits = format!("{scaled:.1}");
    format!("{}{unit}", digits.trim_end_matches(".0"))
}

/// One agent's part of a day's column.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    /// The agent's place in `Agent::ALL`.
    slot: usize,
    y: f32,
    height: f32,
}

/// A day's column cut into its agents, stacked up from the baseline in the
/// order of `Agent::ALL`. Empty for a day with no tokens.
fn parts(day: &Day, bar: &BarLineBar) -> Vec<Part> {
    let total = day.total();
    if total == 0 {
        return Vec::new();
    }
    let height = (bar.height as f32).max(LEAST);
    let mut y = (bar.y + bar.height) as f32;
    let mut parts = Vec::new();
    for (slot, tokens) in day.tokens.iter().enumerate() {
        if *tokens > 0 {
            let part = height * (*tokens as f32 / total as f32);
            y -= part;
            parts.push(Part {
                slot,
                y,
                height: part,
            });
        }
    }
    parts
}

/// The bar whose column the pointer is over, at any height.
fn bar_at(geometry: &BarLineGeometry, at: Point) -> Option<usize> {
    let x = f64::from(at.x);
    let inside = |bar: &BarLineBar| x >= bar.slot_x && x < bar.slot_x + bar.slot_width;
    geometry.bars.iter().position(inside)
}

/// The mean of the day under the pointer, as the end of a sentence.
fn readout_mean(mean: &DailyMean) -> String {
    let tokens = thousands(mean.mean.round() as u64);
    if mean.is_partial {
        let days = count(mean.observed_days as u64, "day");
        format!("Mean over {days} {tokens} a day")
    } else {
        format!("{MEAN_DAYS}-day mean {tokens} a day")
    }
}

/// The daily chart. `days` is every day counted, oldest first. The last
/// `drawn` of them get a column, and the last `chosen` are marked as the
/// window the rest of the pane sums over.
pub struct Plot<'a> {
    pub days: &'a [Day],
    /// The day of the first turn ever counted.
    pub since: Option<i64>,
    pub drawn: usize,
    pub chosen: usize,
}

struct Paint<'a> {
    frame: Frame,
    geometry: &'a BarLineGeometry,
    theme: &'a Theme,
    width: f32,
}

impl Paint<'_> {
    fn words(&mut self, content: String, position: Point, align_x: text::Alignment) {
        let align_y = alignment::Vertical::Center;
        self.frame.fill_text(Text {
            content,
            position,
            color: tokens(self.theme).muted,
            size: size::META.into(),
            font: style::ui(),
            align_x,
            align_y,
            ..Text::default()
        });
    }

    /// A line across the plot at each value on the axis, with the value.
    fn axis(&mut self) {
        let line = tokens(self.theme).line;
        let right = self.width - MARGIN.right as f32;
        for tick in &self.geometry.y_ticks {
            let y = tick.position as f32;
            let across = Path::line(Point::new(MARGIN.left as f32, y), Point::new(right, y));
            let stroke = Stroke::default().with_color(line).with_width(1.0);
            self.frame.stroke(&across, stroke);
            let at = Point::new(MARGIN.left as f32 - LABEL_GAP, y);
            self.words(short(tick.value), at, text::Alignment::Right);
        }
        let under = self.geometry.baseline as f32 + GAP + GAP + DATE_GAP;
        for tick in &self.geometry.x_ticks {
            let at = Point::new(tick.position as f32, under);
            self.words(day_label(tick.day.number()), at, text::Alignment::Center);
        }
    }

    /// The soft band behind the column the pointer is over.
    fn band(&mut self, bar: &BarLineBar) {
        let tokens = tokens(self.theme);
        let top = MARGIN.top as f32;
        let size = Size::new(bar.slot_width as f32, self.geometry.baseline as f32 - top);
        let corner = Point::new(bar.slot_x as f32, top);
        self.frame
            .fill_rectangle(corner, size, mix(tokens.paper, tokens.line, 0.6));
    }

    fn column(&mut self, day: &Day, bar: &BarLineBar) {
        let width = (bar.width as f32).min(COLUMN);
        let x = bar.slot_x as f32 + (bar.slot_width as f32 - width) / 2.0;
        let parts = parts(day, bar);
        let top = parts.len().saturating_sub(1);
        for (place, part) in parts.iter().enumerate() {
            let fill = colour(self.theme, Series::Agent(part.slot));
            if place == top {
                let radius = ROUND.min(width / 2.0).min(part.height);
                let size = Size::new(width, part.height);
                let shape =
                    Path::rounded_rectangle(Point::new(x, part.y), size, border::top(radius));
                self.frame.fill(&shape, fill);
            } else {
                // A seam in the paper's colour between two agents.
                let seam = if part.height > SEAM * 2.0 { SEAM } else { 0.0 };
                let size = Size::new(width, part.height - seam);
                self.frame
                    .fill_rectangle(Point::new(x, part.y + seam), size, fill);
            }
        }
    }

    /// The strip under the columns of the days the pane sums over.
    fn window(&mut self, chosen: usize) {
        let bars = &self.geometry.bars;
        let first = bars.len().saturating_sub(chosen);
        let (Some(from), Some(to)) = (bars.get(first), bars.last()) else {
            return;
        };
        let corner = Point::new(from.slot_x as f32, self.geometry.baseline as f32 + GAP);
        let size = Size::new((to.slot_x + to.slot_width - from.slot_x) as f32, GAP);
        self.frame
            .fill_rectangle(corner, size, colour(self.theme, Series::Plain));
    }

    fn mean_line(&mut self, points: &[cteic_charts::Point], dashed: bool) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let at = |point: &cteic_charts::Point| Point::new(point.x as f32, point.y as f32);
        let line = Path::new(|path| {
            path.move_to(at(first));
            for point in rest {
                path.line_to(at(point));
            }
        });
        let tokens = tokens(self.theme);
        let halo = Stroke::default()
            .with_color(tokens.paper)
            .with_width(HALO)
            .with_line_join(canvas::LineJoin::Round);
        self.frame.stroke(&line, halo);
        let segments: &[f32] = if dashed { &DASH } else { &[] };
        let stroke = Stroke {
            line_dash: LineDash {
                segments,
                offset: 0,
            },
            ..Stroke::default()
                .with_color(tokens.ink)
                .with_width(LINE)
                .with_line_join(canvas::LineJoin::Round)
        };
        self.frame.stroke(&line, stroke);
    }

    /// The day under the pointer in words, and a dot on its mean.
    fn readout(&mut self, day: &Day, bar: &BarLineBar) {
        let tokens = tokens(self.theme);
        let at = Point::new(MARGIN.left as f32, MARGIN.top as f32 / 2.0 - 2.0);
        let (Some(mean), Some(top)) = (bar.mean, self.geometry.y_ticks.last()) else {
            self.words(format!("{}.", said(day)), at, text::Alignment::Left);
            return;
        };
        let centre = bar.slot_x + bar.slot_width / 2.0;
        let rise = (self.geometry.baseline - top.position) * (mean.mean / top.value);
        let y = self.geometry.baseline - rise;
        let dot = Path::circle(Point::new(centre as f32, y as f32), DOT);
        self.frame.fill(&dot, tokens.ink);
        let ring: Color = tokens.paper;
        self.frame
            .stroke(&dot, Stroke::default().with_color(ring).with_width(1.5));
        let words = format!("{}. {}.", said(day), readout_mean(&mean));
        self.words(words, at, text::Alignment::Left);
    }
}

impl<Message> canvas::Program<Message> for Plot<'_> {
    /// The column the pointer was over when the chart was last drawn.
    type State = Option<usize>;

    fn update(
        &self,
        over: &mut Option<usize>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if !matches!(event, Event::Mouse(_)) {
            return None;
        }
        let geometry = geometry(self.days, self.since, self.drawn, bounds.width)?;
        let now = cursor
            .position_in(bounds)
            .and_then(|at| bar_at(&geometry, at));
        if now == *over {
            return None;
        }
        *over = now;
        Some(canvas::Action::request_redraw())
    }

    fn draw(
        &self,
        _over: &Option<usize>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let frame = Frame::new(renderer, bounds.size());
        let Some(geometry) = geometry(self.days, self.since, self.drawn, bounds.width) else {
            return vec![frame.into_geometry()];
        };
        let shown = &self.days[self.days.len().saturating_sub(geometry.bars.len())..];
        let over = cursor
            .position_in(bounds)
            .and_then(|at| bar_at(&geometry, at));
        let mut paint = Paint {
            frame,
            geometry: &geometry,
            theme,
            width: bounds.width,
        };
        paint.axis();
        if let Some(bar) = over.and_then(|at| geometry.bars.get(at)) {
            paint.band(bar);
        }
        for (day, bar) in shown.iter().zip(&geometry.bars) {
            paint.column(day, bar);
        }
        paint.window(self.chosen);
        paint.mean_line(&geometry.partial_line, true);
        paint.mean_line(&geometry.line, false);
        let pointed = over.and_then(|at| Some((shown.get(at)?, geometry.bars.get(at)?)));
        if let Some((day, bar)) = pointed {
            paint.readout(day, bar);
        }
        vec![paint.frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Agent;

    const FIRST: i64 = 20_767;

    /// 36 days: six that only feed the mean, then 30 to draw. Each day has
    /// `tokens` from the first agent and half as many from the last.
    fn month(tokens: u64) -> Vec<Day> {
        let day = |index: i64| {
            let mut by_agent = [0; Agent::ALL.len()];
            by_agent[0] = tokens;
            by_agent[Agent::ALL.len() - 1] = tokens / 2;
            Day {
                day: FIRST + index,
                turns: 1,
                tokens: by_agent,
            }
        };
        (0..36).map(day).collect()
    }

    #[test]
    fn the_last_thirty_days_get_a_column_and_a_full_mean_from_the_first() {
        let days = month(1000);
        let geometry = geometry(&days, None, 30, 900.0).expect("days to draw");
        assert_eq!(geometry.bars.len(), 30);
        assert_eq!(geometry.bars[0].bucket.start.number(), FIRST + 6);
        // Six earlier days are behind the first column, so no part of the
        // line is over a short window.
        assert!(geometry.partial_line.is_empty());
        assert_eq!(geometry.line.len(), 30);
        let mean = geometry.bars[0].mean.expect("a mean");
        assert_eq!((mean.mean, mean.is_partial), (1500.0, false));
        // The axis starts at zero and ends at or above the tallest day.
        assert_eq!(geometry.y_ticks[0].value, 0.0);
        assert!(geometry.y_ticks.last().expect("a tick").value >= 1500.0);
    }

    #[test]
    fn the_mean_beside_the_chart_is_the_mean_on_the_line() {
        let mut days = month(700);
        days[35].tokens = [7000, 0, 0, 0, 0, 0, 0, 0];
        let read = means(&days, None);
        assert_eq!(read.len(), 36);
        assert_eq!(read[0].map(|mean| mean.mean), Some(1050.0));
        // Six days of 1,050 and one of 7,000.
        assert_eq!(read[35].map(|mean| mean.mean), Some(1900.0));
        let geometry = geometry(&days, None, 30, 900.0).expect("days to draw");
        assert_eq!(geometry.bars[29].mean, read[35]);
    }

    #[test]
    fn a_young_ledger_has_no_mean_before_it_and_a_dashed_start() {
        // The first turn ever was on the tenth day drawn.
        let mut days = month(1000);
        for day in &mut days[..16] {
            day.turns = 0;
            day.tokens = [0; Agent::ALL.len()];
        }
        let since = Some(FIRST + 16);
        let read = means(&days, since);
        assert!(read[..16].iter().all(Option::is_none));
        let first = read[16].expect("a mean");
        // Not thinned by the empty days before the ledger began.
        assert_eq!((first.mean, first.observed_days), (1500.0, 1));
        assert_eq!(mean_words(&first), "1,500 over 1 day");
        assert_eq!(readout_mean(&first), "Mean over 1 day 1,500 a day");
        let full = read[22].expect("a mean");
        assert!(!full.is_partial);
        assert_eq!(mean_words(&full), "1,500");
        assert_eq!(readout_mean(&full), "7-day mean 1,500 a day");

        let geometry = geometry(&days, since, 30, 900.0).expect("days to draw");
        let drawn: Vec<Option<DailyMean>> = geometry.bars.iter().map(|bar| bar.mean).collect();
        assert_eq!(drawn, read[6..]);
        // Dashed over the ledger's first six days, solid from the seventh.
        assert_eq!(geometry.partial_line.len(), 7);
        assert_eq!(geometry.line.len(), 14);
        let tenth = &geometry.bars[10];
        let centre = tenth.slot_x + tenth.slot_width / 2.0;
        assert!((geometry.partial_line[0].x - centre).abs() < 0.02);

        // Without the day it began, the empty days thin the first means.
        let thinned = means(&days, None);
        assert!(thinned[16].expect("a mean").mean < 1500.0);
    }

    #[test]
    fn a_column_is_cut_into_its_agents_from_the_baseline_up() {
        let days = month(1000);
        let geometry = geometry(&days, None, 30, 900.0).expect("days to draw");
        let bar = &geometry.bars[0];
        let cut = parts(&days[6], bar);
        assert_eq!(cut.len(), 2);
        assert_eq!((cut[0].slot, cut[1].slot), (0, Agent::ALL.len() - 1));
        let baseline = (bar.y + bar.height) as f32;
        assert!((cut[0].y + cut[0].height - baseline).abs() < 0.01);
        assert!((cut[1].y - bar.y as f32).abs() < 0.01);
        assert!((cut[0].height - 2.0 * cut[1].height).abs() < 0.01);

        let mut idle = days[6].clone();
        idle.tokens = [0; Agent::ALL.len()];
        assert!(parts(&idle, bar).is_empty());
        // One token among millions still leaves a mark.
        let mut days = month(4_000_000);
        days[6].tokens = [1, 0, 0, 0, 0, 0, 0, 0];
        let geometry = super::geometry(&days, None, 30, 900.0).expect("days to draw");
        let small = parts(&days[6], &geometry.bars[0]);
        assert_eq!(small[0].height, LEAST);
    }

    #[test]
    fn the_pointer_finds_the_column_it_is_over() {
        let days = month(1000);
        let geometry = geometry(&days, None, 30, 900.0).expect("days to draw");
        let third = &geometry.bars[2];
        let inside = Point::new((third.slot_x + third.slot_width / 2.0) as f32, 5.0);
        assert_eq!(bar_at(&geometry, inside), Some(2));
        assert_eq!(bar_at(&geometry, Point::new(10.0, 60.0)), None);
        assert_eq!(bar_at(&geometry, Point::new(899.0, 60.0)), None);
    }

    #[test]
    fn moving_the_pointer_redraws_only_when_the_column_changes() {
        let days = month(1000);
        let bounds = Rectangle {
            x: 40.0,
            y: 100.0,
            width: 900.0,
            height: HEIGHT,
        };
        let geometry = geometry(&days, None, 30, bounds.width).expect("days to draw");
        let plot = Plot {
            days: &days,
            since: None,
            drawn: 30,
            chosen: 7,
        };
        let centre = |bar: usize| {
            let bar = &geometry.bars[bar];
            (bar.slot_x + bar.slot_width / 2.0) as f32
        };
        let mut over = None;
        let mut move_to = |x: f32, y: f32| {
            let position = Point::new(bounds.x + x, bounds.y + y);
            let event = Event::Mouse(mouse::Event::CursorMoved { position });
            let cursor = mouse::Cursor::Available(position);
            let action: Option<canvas::Action<()>> =
                canvas::Program::update(&plot, &mut over, &event, bounds, cursor);
            (action.is_some(), over)
        };
        assert_eq!(move_to(centre(2), 60.0), (true, Some(2)));
        // Elsewhere in the same column, at any height.
        assert_eq!(move_to(centre(2) + 3.0, 150.0), (false, Some(2)));
        assert_eq!(move_to(centre(3), 60.0), (true, Some(3)));
        assert_eq!(move_to(10.0, 60.0), (true, None));
        assert_eq!(move_to(centre(3), -20.0), (false, None));
    }

    #[test]
    fn nothing_is_drawn_with_fewer_days_than_asked_for() {
        assert!(geometry(&month(10)[..5], None, 30, 900.0).is_none());
        assert!(geometry(&[], None, 30, 900.0).is_none());
    }

    #[test]
    fn an_axis_value_is_a_few_characters() {
        assert_eq!(short(0.0), "0");
        assert_eq!(short(500.0), "500");
        assert_eq!(short(1500.0), "1.5k");
        assert_eq!(short(20_000.0), "20k");
        assert_eq!(short(2_000_000.0), "2M");
        assert_eq!(short(1_300_000_000.0), "1.3B");
    }
}
