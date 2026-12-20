//! Bars with a trailing mean line. Both share one axis that starts at zero.
//! The line is always the mean per day, whatever the bars are bucketed by.

use crate::daily::{
    BucketSize, CountBucket, DailyCount, DailyMean, DailySummary, DateRange, TooManyDays,
    bucket_daily_counts, fill_daily_counts, summarize_daily_counts, trailing_mean,
};
use crate::day::Day;
use crate::number::{round_half_up, round2};
use crate::path::{Point, polyline_to_svg};
use crate::scale::{LinearScale, nice_ticks};
use crate::words::to_fixed;

/// The room around the plot, for the axis labels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margin {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

pub const BAR_LINE_MARGIN: Margin = Margin {
    top: 28.0,
    right: 12.0,
    bottom: 28.0,
    left: 44.0,
};

const NARROW_WIDTH: f64 = 520.0;
const NARROW_DATE_TICKS: usize = 4;
const WIDE_DATE_TICKS: usize = 7;
const VALUE_TICKS: usize = 5;
const BAR_GAP_SHARE: f64 = 0.15;
const MAX_BAR_GAP: f64 = 2.0;
const NARROWEST_BAR: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLineOptions<'a> {
    pub data: &'a [DailyCount],
    /// First day drawn. `None` is the earliest day in the data.
    pub from: Option<Day>,
    /// Last day drawn. `None` is the latest day in the data.
    pub to: Option<Day>,
    /// The day the counting began. Days before it have no mean, and the mean
    /// of the first days from it covers only the days since. `None` means
    /// the earlier of the first day in the data and the first day drawn.
    pub mean_from: Option<Day>,
    pub bucket: BucketSize,
    /// How many days the mean covers.
    pub window_days: usize,
    /// A value on the axis that the reader should compare the bars with.
    pub target: Option<f64>,
    pub width: f64,
    pub height: f64,
    pub margin: Margin,
}

impl<'a> BarLineOptions<'a> {
    /// One bar a day with a 7-day mean, over every day in the data.
    pub const fn new(data: &'a [DailyCount], width: f64, height: f64) -> Self {
        Self {
            data,
            from: None,
            to: None,
            mean_from: None,
            bucket: BucketSize::Day,
            window_days: 7,
            target: None,
            width,
            height,
            margin: BAR_LINE_MARGIN,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLineBar {
    pub bucket: CountBucket,
    /// The whole column the bar stands in, from the top of the plot to the axis.
    pub slot_x: f64,
    pub slot_width: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The trailing mean on the bar's last day.
    pub mean: Option<DailyMean>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLineTick {
    pub value: f64,
    pub position: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLineDateTick {
    pub day: Day,
    pub position: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarLineGeometry {
    pub bars: Vec<BarLineBar>,
    /// The mean over a full window, one point a day. Empty under two points.
    pub line: Vec<Point>,
    /// The mean over the first days, which have less than a full window
    /// behind them. It ends where `line` starts.
    pub partial_line: Vec<Point>,
    pub y_ticks: Vec<BarLineTick>,
    pub x_ticks: Vec<BarLineDateTick>,
    /// Where the target line goes. `None` when there is no target.
    pub target_y: Option<f64>,
    /// The y position of zero.
    pub baseline: f64,
    pub summary: DailySummary,
}

impl BarLineGeometry {
    /// `line` as SVG path text.
    pub fn line_path(&self) -> String {
        polyline_to_svg(&self.line)
    }

    /// `partial_line` as SVG path text.
    pub fn partial_line_path(&self) -> String {
        polyline_to_svg(&self.partial_line)
    }
}

struct Scales {
    x: LinearScale,
    y: LinearScale,
}

fn x_of(day: Day) -> f64 {
    day.number() as f64
}

fn trace(means: &[DailyMean], scales: &Scales) -> Vec<Point> {
    if means.len() < 2 {
        return Vec::new();
    }
    let point = |entry: &DailyMean| {
        Point::new(
            round2(scales.x.at(x_of(entry.day))),
            round2(scales.y.at(entry.mean)),
        )
    };
    means.iter().map(point).collect()
}

fn place_bars(buckets: &[CountBucket], means: &[DailyMean], scales: &Scales) -> Vec<BarLineBar> {
    let baseline = scales.y.at(0.0);
    let place = |bucket: &CountBucket| {
        let slot_x = scales.x.at(x_of(bucket.start) - 0.5);
        let slot_width = (scales.x.at(x_of(bucket.end) + 0.5) - slot_x).max(0.0);
        let gap = MAX_BAR_GAP.min(slot_width * BAR_GAP_SHARE);
        let y = scales.y.at(bucket.count);
        BarLineBar {
            bucket: *bucket,
            slot_x: round2(slot_x),
            slot_width: round2(slot_width),
            x: round2(slot_x + gap),
            y: round2(y),
            width: round2((slot_width - gap * 2.0).max(NARROWEST_BAR)),
            height: round2((baseline - y).max(0.0)),
            mean: means.iter().find(|entry| entry.day == bucket.end).copied(),
        }
    };
    buckets.iter().map(place).collect()
}

/// A few days spread evenly from the first to the last, fewer when narrow.
fn pick_date_ticks(days: &[DailyCount], x: &LinearScale, width: f64) -> Vec<BarLineDateTick> {
    let most = if width < NARROW_WIDTH {
        NARROW_DATE_TICKS
    } else {
        WIDE_DATE_TICKS
    };
    let wanted = days.len().min(most);
    let mut ticks: Vec<BarLineDateTick> = Vec::with_capacity(wanted);
    for step in 0..wanted {
        let index = if wanted == 1 {
            0.0
        } else {
            round_half_up((step * (days.len() - 1)) as f64 / (wanted - 1) as f64)
        };
        let Some(entry) = days.get(index as usize) else {
            continue;
        };
        if ticks.iter().all(|tick| tick.day != entry.day) {
            ticks.push(BarLineDateTick {
                day: entry.day,
                position: round2(x.at(x_of(entry.day))),
            });
        }
    }
    ticks
}

/// The trailing mean for each day drawn. Counts dated before the first day
/// drawn go into the mean, so a chart that starts part-way through its data
/// has a full window from its first day. With `mean_from`, days before it
/// are left out and have no mean.
fn means_for(
    days: &[DailyCount],
    options: &BarLineOptions<'_>,
) -> Result<Vec<DailyMean>, TooManyDays> {
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok(Vec::new());
    };
    let all = fill_daily_counts(options.data, DateRange::default())?;
    let earliest = all.first().map_or(first.day, |entry| entry.day);
    let start = earliest.min(first.day);
    let start = options.mean_from.map_or(start, |began| began.max(start));
    if start > last.day {
        return Ok(Vec::new());
    }
    let range = DateRange {
        from: Some(start),
        to: Some(last.day),
    };
    let history = fill_daily_counts(options.data, range)?;
    let means = trailing_mean(&history, options.window_days);
    Ok(means
        .into_iter()
        .filter(|entry| entry.day >= first.day)
        .collect())
}

/// The values on the axis: round numbers from zero to at or above
/// everything drawn.
fn axis_values(highest: f64) -> Vec<f64> {
    let top = if highest > 0.0 { highest } else { 1.0 };
    let mut ticks = nice_ticks(0.0, top, VALUE_TICKS);
    ticks.retain(|value| *value >= 0.0);
    if ticks.len() > 1 {
        ticks
    } else {
        vec![0.0, 1.0]
    }
}

/// Everything the drawing needs. `None` when there are no days to draw, or
/// when the counts are too large to add up. An error when the data or the
/// range covers more days than a daily series may.
///
/// A target that is negative or not a number is left out. In a drawing
/// smaller than its margins the plot closes to nothing: no bar gets a
/// negative size.
pub fn bar_line_geometry(
    options: &BarLineOptions<'_>,
) -> Result<Option<BarLineGeometry>, TooManyDays> {
    let range = DateRange {
        from: options.from,
        to: options.to,
    };
    let days = fill_daily_counts(options.data, range)?;
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok(None);
    };
    let buckets = bucket_daily_counts(&days, options.bucket);
    let means = means_for(&days, options)?;
    let counts = buckets.iter().map(|bucket| bucket.count);
    let drawn = counts.chain(means.iter().map(|entry| entry.mean));
    let target = options
        .target
        .filter(|value| value.is_finite() && *value >= 0.0);
    let highest = drawn.fold(target.unwrap_or(0.0), f64::max);
    if !highest.is_finite() {
        return Ok(None);
    }
    let values = axis_values(highest);
    let margin = options.margin;
    let right = margin.left.max(options.width - margin.right);
    let bottom = margin.top.max(options.height - margin.bottom);
    let scales = Scales {
        x: LinearScale::new(
            [x_of(first.day) - 0.5, x_of(last.day) + 0.5],
            [margin.left, right],
        ),
        y: LinearScale::new(
            [0.0, values.last().copied().unwrap_or(1.0)],
            [bottom, margin.top],
        ),
    };
    let first_full = means.iter().position(|entry| !entry.is_partial);
    let full_from = first_full.unwrap_or(means.len());
    let partial_to = (full_from + 1).min(means.len());
    let tick = |value: &f64| BarLineTick {
        value: *value,
        position: round2(scales.y.at(*value)),
    };
    Ok(Some(BarLineGeometry {
        bars: place_bars(&buckets, &means, &scales),
        line: trace(&means[full_from..], &scales),
        partial_line: trace(&means[..partial_to], &scales),
        y_ticks: values.iter().map(tick).collect(),
        x_ticks: pick_date_ticks(&days, &scales.x, options.width),
        target_y: target.map(|value| round2(scales.y.at(value))),
        baseline: round2(scales.y.at(0.0)),
        summary: summarize_daily_counts(&days),
    }))
}

/// How the sentences beside a chart write a value and a day, and what they
/// call the line.
#[derive(Clone, Copy)]
pub struct BarLineWords<'a> {
    pub format_value: &'a dyn Fn(f64) -> String,
    pub format_day: &'a dyn Fn(Day) -> String,
    pub line_label: &'a str,
}

/// Shown where a bar has no mean.
pub const NO_MEAN: &str = "–";

fn mean_text(mean: f64) -> String {
    to_fixed(mean, 1)
}

/// A bar's mean as text, saying so when it covers less than the full window.
pub fn describe_bar_mean(mean: Option<&DailyMean>) -> String {
    match mean {
        None => String::from(NO_MEAN),
        Some(mean) if mean.is_partial => {
            format!("{} over {} days", mean_text(mean.mean), mean.observed_days)
        }
        Some(mean) => mean_text(mean.mean),
    }
}

/// One bar as a sentence: its day or its days, its count and the mean on its
/// last day.
pub fn describe_bar(bar: &BarLineBar, words: &BarLineWords<'_>) -> String {
    let (start, end) = (bar.bucket.start, bar.bucket.end);
    let when = if start == end {
        (words.format_day)(start)
    } else {
        format!(
            "{} to {}",
            (words.format_day)(start),
            (words.format_day)(end)
        )
    };
    format!(
        "{when}: {}. {}: {}.",
        (words.format_value)(bar.bucket.count),
        words.line_label,
        describe_bar_mean(bar.mean.as_ref())
    )
}

/// The whole series as a sentence: total, peak day, mean per day and active
/// days.
pub fn describe_summary(summary: &DailySummary, words: &BarLineWords<'_>) -> String {
    let peak = match summary.peak {
        None => String::from("No peak"),
        Some(peak) => format!(
            "Peak {} on {}",
            (words.format_value)(peak.count),
            (words.format_day)(peak.day)
        ),
    };
    format!(
        "Total {}. {peak}. Mean {} a day. {} active of {} days.",
        (words.format_value)(summary.total),
        mean_text(summary.mean_per_day),
        summary.active_days,
        summary.days
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{format_count, format_short_date};

    fn series(start: &str, counts: &[f64]) -> Vec<DailyCount> {
        let first = Day::parse(start).expect("a real day");
        let numbered = counts.iter().enumerate();
        numbered
            .map(|(index, count)| DailyCount::new(first.plus(index as i64), *count))
            .collect()
    }

    fn drawn(options: &BarLineOptions<'_>) -> BarLineGeometry {
        let geometry = bar_line_geometry(options).expect("a short range");
        geometry.expect("days to draw")
    }

    #[test]
    fn one_day_fills_the_plot_and_has_no_line() {
        let data = series("2025-03-01", &[5.0]);
        let geometry = drawn(&BarLineOptions::new(&data, 300.0, 160.0));
        let bar = geometry.bars[0];
        assert_eq!((bar.slot_x, bar.slot_width), (44.0, 244.0));
        assert_eq!(
            (bar.x, bar.y, bar.width, bar.height),
            (46.0, 28.0, 240.0, 104.0)
        );
        assert_eq!(geometry.baseline, 132.0);
        assert_eq!(geometry.line_path(), "");
        assert_eq!(geometry.partial_line_path(), "");
        assert_eq!(geometry.x_ticks.len(), 1);
        assert_eq!(geometry.y_ticks.len(), 6);
    }

    #[test]
    fn the_axis_starts_at_zero_and_ends_at_or_above_everything_drawn() {
        let data = series("2025-03-01", &[3.0, 5.0, 0.0, 2.0, 8.0]);
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        let plain = drawn(&options);
        assert_eq!(plain.y_ticks.first().map(|tick| tick.value), Some(0.0));
        assert_eq!(plain.y_ticks.last().map(|tick| tick.value), Some(8.0));
        assert_eq!(plain.target_y, None);

        options.target = Some(12.0);
        let aimed = drawn(&options);
        let top = aimed.y_ticks.last().expect("a tick");
        assert!(top.value >= 12.0);
        let target_y = aimed.target_y.expect("a target line");
        assert!(target_y >= top.position && target_y < aimed.baseline);
    }

    #[test]
    fn the_partial_line_ends_where_the_full_line_starts() {
        let data = series("2025-03-01", &[3.0, 5.0, 0.0, 2.0, 8.0, 1.0]);
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        options.window_days = 3;
        let geometry = drawn(&options);
        assert_eq!(geometry.partial_line.len(), 3);
        assert_eq!(geometry.line.len(), 4);
        assert_eq!(geometry.partial_line.last(), geometry.line.first());
    }

    #[test]
    fn earlier_counts_give_a_full_mean_from_the_first_day_drawn() {
        let data = series("2025-03-01", &[7.0; 10]);
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        options.from = Day::parse("2025-03-08");
        let geometry = drawn(&options);
        assert_eq!(geometry.bars.len(), 3);
        assert!(geometry.partial_line.is_empty());
        let mean = geometry.bars[0].mean.expect("a mean");
        assert_eq!((mean.mean, mean.is_partial), (7.0, false));
    }

    #[test]
    fn a_tiny_drawing_and_a_bad_target_give_no_negative_sizes() {
        let data = series("2025-03-01", &[3.0, 5.0, 0.0, 2.0, 8.0]);
        let tiny = drawn(&BarLineOptions::new(&data, 40.0, 40.0));
        for bar in &tiny.bars {
            assert_eq!((bar.slot_width, bar.height), (0.0, 0.0));
            assert!(bar.width > 0.0);
        }
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        let plain = drawn(&options);
        for bad in [-3.0, f64::NAN, f64::INFINITY] {
            options.target = Some(bad);
            assert_eq!(drawn(&options), plain, "{bad}");
        }
        // Counts too large to add up are nothing to draw.
        let huge = series("2025-03-01", &[f64::MAX, f64::MAX]);
        let options = BarLineOptions::new(&huge, 480.0, 200.0);
        assert_eq!(bar_line_geometry(&options), Ok(None));
    }

    #[test]
    fn a_mean_starts_on_the_day_the_counting_began() {
        // Three empty days, then counting begins: 6, 6, 9, 3.
        let data = series("2025-03-04", &[6.0, 6.0, 9.0, 3.0]);
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        options.from = Day::parse("2025-03-01");
        options.window_days = 3;
        let diluted = drawn(&options);
        let mean = diluted.bars[3].mean.expect("a mean");
        assert_eq!((mean.mean, mean.is_partial), (2.0, false));

        options.mean_from = Day::parse("2025-03-04");
        let geometry = drawn(&options);
        assert_eq!(geometry.bars.len(), 7);
        assert!(geometry.bars[..3].iter().all(|bar| bar.mean.is_none()));
        let first = geometry.bars[3].mean.expect("a mean");
        assert_eq!((first.mean, first.observed_days), (6.0, 1));
        assert!(first.is_partial);
        let full = geometry.bars[5].mean.expect("a mean");
        assert_eq!((full.mean, full.is_partial), (7.0, false));
        // Dashed over the first two days, solid from the third.
        assert_eq!(geometry.partial_line.len(), 3);
        assert_eq!(geometry.line.len(), 2);
        assert_eq!(geometry.partial_line.last(), geometry.line.first());

        // A start before the data changes nothing, and one after the last
        // day drawn leaves no line.
        options.mean_from = Day::parse("2025-02-01");
        assert_eq!(drawn(&options), diluted);
        options.mean_from = Day::parse("2025-04-01");
        let none = drawn(&options);
        assert!(none.line.is_empty() && none.partial_line.is_empty());
        assert!(none.bars.iter().all(|bar| bar.mean.is_none()));
    }

    #[test]
    fn a_week_of_bars_carries_the_mean_of_its_last_day() {
        let data = series("2025-03-03", &[1.0; 14]);
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        options.bucket = BucketSize::Week;
        let geometry = drawn(&options);
        assert_eq!(geometry.bars.len(), 2);
        assert_eq!(geometry.bars[0].bucket.count, 7.0);
        let mean = geometry.bars[1].mean.expect("a mean");
        assert_eq!(mean.day, Day::parse("2025-03-16").expect("a day"));
        // The slots of two whole weeks are equally wide and touch.
        let [first, second] = [geometry.bars[0], geometry.bars[1]];
        assert_eq!(first.slot_width, second.slot_width);
        assert_eq!(first.slot_x + first.slot_width, second.slot_x);
    }

    #[test]
    fn no_days_is_nothing_to_draw_and_too_many_is_an_error() {
        assert_eq!(
            bar_line_geometry(&BarLineOptions::new(&[], 300.0, 160.0)),
            Ok(None)
        );
        let far = [
            DailyCount::new(Day::from_number(0), 1.0),
            DailyCount::new(Day::from_number(9000), 1.0),
        ];
        let options = BarLineOptions::new(&far, 300.0, 160.0);
        assert_eq!(bar_line_geometry(&options), Err(TooManyDays));
    }

    #[test]
    fn the_same_input_gives_the_same_geometry() {
        let data = series("2025-03-01", &[3.0, 5.0, 0.0, 2.0, 8.0, 1.0, 4.0, 6.0]);
        let options = BarLineOptions::new(&data, 640.0, 220.0);
        assert_eq!(bar_line_geometry(&options), bar_line_geometry(&options));
    }

    #[test]
    fn a_bar_and_a_summary_read_as_sentences() {
        let data = series(
            "2025-03-01",
            &[3.0, 5.0, 0.0, 2.0, 8.0, 1.0, 4.0, 6.0, 2.0, 0.0],
        );
        let mut options = BarLineOptions::new(&data, 480.0, 200.0);
        options.window_days = 3;
        let geometry = drawn(&options);
        let words = BarLineWords {
            format_value: &format_count,
            format_day: &format_short_date,
            line_label: "3-day mean",
        };
        assert_eq!(
            describe_bar(&geometry.bars[0], &words),
            "Mar 1: 3. 3-day mean: 3.0 over 1 days."
        );
        assert_eq!(
            describe_bar(&geometry.bars[2], &words),
            "Mar 3: 0. 3-day mean: 2.7."
        );
        assert_eq!(
            describe_summary(&geometry.summary, &words),
            "Total 31. Peak 8 on Mar 5. Mean 3.1 a day. 8 active of 10 days."
        );
        assert_eq!(describe_bar_mean(None), "–");
    }
}
