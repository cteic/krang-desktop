//! A count per calendar day: fill the gaps, take a trailing mean, add up by
//! week or month, and sum the whole series up.

use std::collections::BTreeMap;
use std::fmt;

use crate::day::Day;

/// A count on one calendar day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailyCount {
    pub day: Day,
    pub count: f64,
}

impl DailyCount {
    pub const fn new(day: Day, count: f64) -> Self {
        Self { day, count }
    }
}

/// The mean of the counts on a day and the days before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailyMean {
    pub day: Day,
    pub mean: f64,
    /// How many days the mean covers. Fewer than the window at the start of
    /// a series.
    pub observed_days: usize,
    /// True when the series starts less than a full window before this day.
    pub is_partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucketSize {
    Day,
    /// From Monday.
    Week,
    /// A calendar month.
    Month,
}

/// The counts of one day, one week or one month, added up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CountBucket {
    /// First day in the bucket that the series covers.
    pub start: Day,
    /// Last day in the bucket that the series covers.
    pub end: Day,
    pub count: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DateRange {
    /// First day to include. `None` is the earliest day given.
    pub from: Option<Day>,
    /// Last day to include. `None` is the latest day given.
    pub to: Option<Day>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailySummary {
    pub total: f64,
    /// Calendar days in the series, with or without a count.
    pub days: usize,
    /// Days with a count above zero.
    pub active_days: usize,
    /// `total` over `days`, so a day with nothing counts as zero.
    pub mean_per_day: f64,
    /// The first day with the highest count. `None` when every day is zero.
    pub peak: Option<DailyCount>,
}

/// The most days one series may cover: ten years.
pub const MAX_DAYS: i64 = 3660;
const DAYS_PER_WEEK: i64 = 7;
/// 1 January 1970 was a Thursday, three days after a Monday.
const EPOCH_WEEKDAY: i64 = 3;

/// The range asked for is too long to be a daily series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyDays;

impl fmt::Display for TooManyDays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a daily series covers at most {MAX_DAYS} days")
    }
}

impl std::error::Error for TooManyDays {}

fn sum_by_day(counts: &[DailyCount]) -> BTreeMap<Day, f64> {
    let mut totals = BTreeMap::new();
    for entry in counts {
        if entry.count.is_finite() && entry.count >= 0.0 {
            *totals.entry(entry.day).or_insert(0.0) += entry.count;
        }
    }
    totals
}

/// One entry for every calendar day in the range, in order. A day with no
/// count gets zero, and two counts on one day are added together. A count
/// that is negative or not a number is left out. Empty when there is
/// nothing to set the range from, or the range runs backwards.
pub fn fill_daily_counts(
    counts: &[DailyCount],
    range: DateRange,
) -> Result<Vec<DailyCount>, TooManyDays> {
    let totals = sum_by_day(counts);
    let first = range.from.or_else(|| totals.keys().next().copied());
    let last = range.to.or_else(|| totals.keys().next_back().copied());
    let (Some(first), Some(last)) = (first, last) else {
        return Ok(Vec::new());
    };
    if last < first {
        return Ok(Vec::new());
    }
    if last.number() - first.number() >= MAX_DAYS {
        return Err(TooManyDays);
    }
    let days = (first.number()..=last.number()).map(Day::from_number);
    Ok(days
        .map(|day| DailyCount::new(day, totals.get(&day).copied().unwrap_or(0.0)))
        .collect())
}

/// The mean over each day and the days before it, `window_days` in all. Pass
/// a series with no gaps, as [`fill_daily_counts`] returns. The first days
/// have fewer days behind them: their mean is over the days there are, and
/// `is_partial` says so. Supply six earlier days to get a full 7-day mean
/// from the first day you show.
pub fn trailing_mean(days: &[DailyCount], window_days: usize) -> Vec<DailyMean> {
    let size = window_days.max(1);
    let mut sum = 0.0;
    let mut means = Vec::with_capacity(days.len());
    for (index, entry) in days.iter().enumerate() {
        sum += entry.count;
        if let Some(dropped) = index.checked_sub(size).and_then(|at| days.get(at)) {
            sum -= dropped.count;
        }
        let observed_days = (index + 1).min(size);
        means.push(DailyMean {
            day: entry.day,
            mean: sum / observed_days as f64,
            observed_days,
            is_partial: observed_days < size,
        });
    }
    means
}

fn bucket_key(day: Day, size: BucketSize) -> (i64, u32) {
    match size {
        BucketSize::Day => (day.number(), 0),
        BucketSize::Week => ((day.number() + EPOCH_WEEKDAY).div_euclid(DAYS_PER_WEEK), 0),
        BucketSize::Month => {
            let (year, month, _) = day.ymd();
            (year, month)
        }
    }
}

/// Add a series with no gaps up by day, by week from Monday, or by calendar
/// month. A bucket cut short by the start or end of the series reports the
/// days it does cover.
pub fn bucket_daily_counts(days: &[DailyCount], size: BucketSize) -> Vec<CountBucket> {
    let mut buckets: Vec<CountBucket> = Vec::new();
    let mut current_key = None;
    for entry in days {
        let key = Some(bucket_key(entry.day, size));
        match buckets.last_mut() {
            Some(current) if key == current_key => {
                current.end = entry.day;
                current.count += entry.count;
            }
            _ => {
                buckets.push(CountBucket {
                    start: entry.day,
                    end: entry.day,
                    count: entry.count,
                });
                current_key = key;
            }
        }
    }
    buckets
}

/// The total, the peak day, the mean per calendar day and the number of days
/// with a count.
pub fn summarize_daily_counts(days: &[DailyCount]) -> DailySummary {
    let mut total = 0.0;
    let mut active_days = 0;
    let mut peak: Option<DailyCount> = None;
    for entry in days {
        total += entry.count;
        if entry.count > 0.0 {
            active_days += 1;
        }
        if entry.count > peak.map_or(0.0, |peak| peak.count) {
            peak = Some(*entry);
        }
    }
    let mean_per_day = if days.is_empty() {
        0.0
    } else {
        total / days.len() as f64
    };
    DailySummary {
        total,
        days: days.len(),
        active_days,
        mean_per_day,
        peak,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        Day::parse(text).expect("a real day")
    }

    fn on(text: &str, count: f64) -> DailyCount {
        DailyCount::new(day(text), count)
    }

    fn series(start: &str, counts: &[f64]) -> Vec<DailyCount> {
        let first = day(start);
        let numbered = counts.iter().enumerate();
        numbered
            .map(|(index, count)| DailyCount::new(first.plus(index as i64), *count))
            .collect()
    }

    fn filled(counts: &[DailyCount], from: Option<&str>, to: Option<&str>) -> Vec<DailyCount> {
        let range = DateRange {
            from: from.map(day),
            to: to.map(day),
        };
        fill_daily_counts(counts, range).expect("a short range")
    }

    #[test]
    fn a_missing_day_gets_a_count_of_zero() {
        let days = filled(&[on("2025-03-01", 4.0), on("2025-03-04", 2.0)], None, None);
        let expected = series("2025-03-01", &[4.0, 0.0, 0.0, 2.0]);
        assert_eq!(days, expected);
    }

    #[test]
    fn days_are_sorted_and_two_counts_on_one_day_are_added() {
        let counts = [
            on("2025-03-02", 1.0),
            on("2025-03-01", 4.0),
            on("2025-03-02", 5.0),
        ];
        assert_eq!(
            filled(&counts, None, None),
            series("2025-03-01", &[4.0, 6.0])
        );
    }

    #[test]
    fn a_series_stretches_to_the_range_asked_for_and_is_cut_to_it() {
        let counts = [on("2025-03-02", 3.0), on("2025-03-09", 8.0)];
        let days = filled(&counts, Some("2025-03-01"), Some("2025-03-03"));
        assert_eq!(days, series("2025-03-01", &[0.0, 3.0, 0.0]));
    }

    #[test]
    fn a_series_crosses_a_leap_day_and_a_year_end() {
        let days = filled(&[], Some("2024-02-28"), Some("2024-03-01"));
        let dates: Vec<String> = days.iter().map(|entry| entry.day.to_string()).collect();
        assert_eq!(dates, ["2024-02-28", "2024-02-29", "2024-03-01"]);
        assert_eq!(filled(&[], Some("2024-12-31"), Some("2025-01-01")).len(), 2);
    }

    #[test]
    fn a_count_it_cannot_use_is_left_out() {
        let counts = [
            on("2025-03-01", 1.0),
            on("2025-03-02", f64::NAN),
            on("2025-03-02", -3.0),
            on("2025-03-03", f64::INFINITY),
        ];
        assert_eq!(filled(&counts, None, None), [on("2025-03-01", 1.0)]);
    }

    #[test]
    fn nothing_to_set_the_range_from_or_a_backwards_range_is_empty() {
        assert!(filled(&[], None, None).is_empty());
        assert!(filled(&[], Some("2025-03-01"), None).is_empty());
        assert!(filled(&[], Some("2025-03-05"), Some("2025-03-01")).is_empty());
    }

    #[test]
    fn a_range_too_long_to_be_a_daily_series_is_refused() {
        let range = DateRange {
            from: Some(day("1900-01-01")),
            to: Some(day("2025-01-01")),
        };
        assert_eq!(fill_daily_counts(&[], range), Err(TooManyDays));
        let longest = DateRange {
            from: Some(Day::from_number(0)),
            to: Some(Day::from_number(MAX_DAYS - 1)),
        };
        assert_eq!(
            fill_daily_counts(&[], longest).map(|days| days.len()),
            Ok(3660)
        );
    }

    #[test]
    fn the_mean_uses_the_full_window_once_six_earlier_days_are_there() {
        let days = series("2025-03-01", &[7.0, 0.0, 7.0, 0.0, 7.0, 0.0, 7.0, 14.0]);
        let means = trailing_mean(&days, 7);
        let seventh = DailyMean {
            day: day("2025-03-07"),
            mean: 4.0,
            observed_days: 7,
            is_partial: false,
        };
        assert_eq!(means[6], seventh);
        assert_eq!(means[7].mean, 5.0);
        assert!(!means[7].is_partial);
    }

    #[test]
    fn an_early_day_is_flagged_and_divided_by_the_days_it_has() {
        let means = trailing_mean(&series("2025-03-01", &[6.0, 0.0, 3.0]), 7);
        let read: Vec<(f64, usize, bool)> = means
            .iter()
            .map(|entry| (entry.mean, entry.observed_days, entry.is_partial))
            .collect();
        assert_eq!(read, [(6.0, 1, true), (3.0, 2, true), (3.0, 3, true)]);
    }

    #[test]
    fn a_filled_in_zero_day_counts_in_the_mean() {
        let days = filled(&[on("2025-03-01", 6.0), on("2025-03-03", 0.0)], None, None);
        assert_eq!(trailing_mean(&days, 3)[2].mean, 2.0);
    }

    #[test]
    fn the_mean_takes_another_window_length() {
        let means = trailing_mean(&series("2025-03-01", &[2.0, 4.0, 6.0, 8.0]), 2);
        let values: Vec<f64> = means.iter().map(|entry| entry.mean).collect();
        let partial: Vec<bool> = means.iter().map(|entry| entry.is_partial).collect();
        assert_eq!(values, [2.0, 3.0, 5.0, 7.0]);
        assert_eq!(partial, [true, false, false, false]);
        // A window of nothing is a window of one day.
        assert_eq!(
            trailing_mean(&series("2025-03-01", &[2.0, 4.0]), 0)[1].mean,
            4.0
        );
        assert!(trailing_mean(&[], 7).is_empty());
    }

    // 2025-03-01 is a Saturday.
    const TEN: [f64; 10] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];

    fn bucket(start: &str, end: &str, count: f64) -> CountBucket {
        CountBucket {
            start: day(start),
            end: day(end),
            count,
        }
    }

    #[test]
    fn a_day_bucket_keeps_one_bucket_a_day() {
        let buckets = bucket_daily_counts(&series("2025-03-01", &TEN), BucketSize::Day);
        assert_eq!(buckets.len(), 10);
        assert_eq!(buckets[0], bucket("2025-03-01", "2025-03-01", 1.0));
    }

    #[test]
    fn weeks_run_from_monday_and_a_cut_week_reports_the_days_it_covers() {
        let buckets = bucket_daily_counts(&series("2025-03-01", &TEN), BucketSize::Week);
        let expected = [
            bucket("2025-03-01", "2025-03-02", 3.0),
            bucket("2025-03-03", "2025-03-09", 42.0),
            bucket("2025-03-10", "2025-03-10", 10.0),
        ];
        assert_eq!(buckets, expected);
        // Before 1970 the week still starts on Monday. 29 December 1969 was one.
        let old = bucket_daily_counts(
            &series("1969-12-27", &[1.0, 1.0, 1.0, 1.0]),
            BucketSize::Week,
        );
        assert_eq!(old[1].start, day("1969-12-29"));
    }

    #[test]
    fn calendar_months_are_added_up() {
        let across = series("2025-01-30", &[1.0, 2.0, 4.0, 8.0]);
        let expected = [
            bucket("2025-01-30", "2025-01-31", 3.0),
            bucket("2025-02-01", "2025-02-02", 12.0),
        ];
        assert_eq!(bucket_daily_counts(&across, BucketSize::Month), expected);
    }

    #[test]
    fn the_total_is_the_same_whatever_the_bucket() {
        for size in [BucketSize::Day, BucketSize::Week, BucketSize::Month] {
            let buckets = bucket_daily_counts(&series("2025-03-01", &TEN), size);
            let total: f64 = buckets.iter().map(|bucket| bucket.count).sum();
            assert_eq!(total, 55.0);
        }
    }

    #[test]
    fn a_summary_has_the_total_the_first_peak_the_mean_and_the_active_days() {
        let days = series("2025-03-01", &[0.0, 5.0, 9.0, 0.0, 9.0, 1.0]);
        let expected = DailySummary {
            total: 24.0,
            days: 6,
            active_days: 4,
            mean_per_day: 4.0,
            peak: Some(on("2025-03-03", 9.0)),
        };
        assert_eq!(summarize_daily_counts(&days), expected);
    }

    #[test]
    fn there_is_no_peak_when_every_day_is_zero_and_no_mean_of_nothing() {
        let summary = summarize_daily_counts(&series("2025-03-01", &[0.0, 0.0, 0.0]));
        assert_eq!(summary.peak, None);
        assert_eq!(
            (summary.total, summary.days, summary.active_days),
            (0.0, 3, 0)
        );
        assert_eq!(summarize_daily_counts(&[]).mean_per_day, 0.0);
    }
}
