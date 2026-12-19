//! A calendar day with no time and no time zone, counted from 1 January 1970.

use std::fmt;
use std::str::FromStr;

/// One calendar day. The number inside is days since 1 January 1970, so the
/// day after is one more, and days sort in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(i64);

const DAYS_PER_ERA: i64 = 146_097;
/// Days from 1 March of year 0 to 1 January 1970.
const EPOCH_SHIFT: i64 = 719_468;
/// The TypeScript reads a year below 100 as one in the 1900s, then refuses
/// it. Refused here too, so both read the same dates.
const FIRST_YEAR: i64 = 100;

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in(year: i64, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 31,
    }
}

impl Day {
    /// The day that many days after 1 January 1970.
    pub const fn from_number(days: i64) -> Self {
        Self(days)
    }

    /// Days since 1 January 1970.
    pub const fn number(self) -> i64 {
        self.0
    }

    /// The day `days` later, or earlier for a number below zero.
    pub const fn plus(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// A day from its year, month and day of the month. `None` when there
    /// is no such day, such as 30 February.
    pub fn from_ymd(year: i64, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > days_in(year, month) {
            return None;
        }
        // Count years from March, so the leap day is the last of its year.
        let year = if month <= 2 { year - 1 } else { year };
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month_from_march = (i64::from(month) + 9) % 12;
        let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        Some(Self(era * DAYS_PER_ERA + day_of_era - EPOCH_SHIFT))
    }

    /// The year, the month from 1 and the day of the month from 1.
    pub fn ymd(self) -> (i64, u32, u32) {
        let shifted = self.0 + EPOCH_SHIFT;
        let era = shifted.div_euclid(DAYS_PER_ERA);
        let day_of_era = shifted.rem_euclid(DAYS_PER_ERA);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = (month_from_march + 2) % 12 + 1;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        (year, month as u32, day as u32)
    }

    /// A day from `YYYY-MM-DD`. `None` when the text is in another form or
    /// names a day that is not real.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let digits = |from: usize, to: usize| -> Option<i64> {
            let part = bytes.get(from..to)?;
            part.iter().try_fold(0i64, |sum, byte| {
                byte.is_ascii_digit()
                    .then(|| sum * 10 + i64::from(byte - b'0'))
            })
        };
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
        if year < FIRST_YEAR {
            return None;
        }
        Self::from_ymd(year, u32::try_from(month).ok()?, u32::try_from(day).ok()?)
    }
}

/// Written as `YYYY-MM-DD`.
impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

/// The text was not a real day in the form `YYYY-MM-DD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotADay;

impl fmt::Display for NotADay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a real day in the form YYYY-MM-DD")
    }
}

impl std::error::Error for NotADay {}

impl FromStr for Day {
    type Err = NotADay;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text).ok_or(NotADay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calendar_date_is_read_and_written_back() {
        assert_eq!(Day::parse("1970-01-01"), Some(Day::from_number(0)));
        assert_eq!(Day::parse("1970-01-02"), Some(Day::from_number(1)));
        assert_eq!(Day::parse("1969-12-31"), Some(Day::from_number(-1)));
        let leap = Day::parse("2024-02-29").expect("a leap day");
        assert_eq!(leap.to_string(), "2024-02-29");
        assert_eq!(leap.plus(1).to_string(), "2024-03-01");
        // Day 20,802 is 15 December 2026.
        assert_eq!(Day::from_number(20_802).to_string(), "2026-12-15");
    }

    #[test]
    fn a_date_that_is_not_real_or_not_in_the_form_is_refused() {
        for text in [
            "2025-02-30",
            "2025-2-3",
            "yesterday",
            "2025-13-01",
            "2025-00-10",
            "2025-01-00",
            "2023-02-29",
            "2025-03-01 ",
            "2025/03/01",
            "٢٠٢٥-03-01",
            "0099-01-01",
            "",
        ] {
            assert_eq!(Day::parse(text), None, "{text}");
        }
        assert_eq!("2025-02-30".parse::<Day>(), Err(NotADay));
    }

    #[test]
    fn every_day_over_eight_centuries_reads_back_and_follows_the_last() {
        let first = Day::parse("1600-01-01").expect("a day");
        let last = Day::parse("2400-12-31").expect("a day");
        let mut before = first.plus(-1).ymd();
        for number in first.number()..=last.number() {
            let day = Day::from_number(number);
            let (year, month, of_month) = day.ymd();
            assert_eq!(Day::from_ymd(year, month, of_month), Some(day));
            let next_day = (year, month, of_month) == (before.0, before.1, before.2 + 1);
            let next_month = of_month == 1 && before.2 == days_in(before.0, before.1);
            assert!(next_day || next_month, "{day} after {before:?}");
            before = (year, month, of_month);
        }
    }
}
