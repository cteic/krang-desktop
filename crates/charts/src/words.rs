//! Numbers and days as text, to show beside a chart. A drawing alone cannot
//! be read by everyone, so every chart also says its numbers in words.

use crate::day::Day;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MOST_DECIMALS: usize = 3;
const GROUP: usize = 3;

/// A number with exactly `digits` decimal places. A value half-way between
/// two goes away from zero: 0.25 to one place is "0.3".
pub fn to_fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let magnitude = value.abs();
    // A binary number is half-way exactly when twice its scaled value is an
    // odd whole number. Rust would send that half to the even digit.
    let doubled = magnitude * 2f64.powi(digits as i32 + 1);
    let is_half = doubled.fract() == 0.0 && doubled % 2.0 == 1.0;
    let magnitude = if is_half {
        magnitude.next_up()
    } else {
        magnitude
    };
    let text = format!("{magnitude:.digits$}");
    if value < 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// A count with a comma between thousands and at most three decimal places:
/// 1234567.5 is "1,234,567.5".
pub fn format_count(value: f64) -> String {
    if value.is_nan() {
        return String::from("NaN");
    }
    if value.is_infinite() {
        return String::from(if value > 0.0 { "∞" } else { "-∞" });
    }
    let fixed = to_fixed(value, MOST_DECIMALS);
    let (sign, digits) = match fixed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", fixed.as_str()),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let part = part.trim_end_matches('0');
    let mut out = String::from(sign);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % GROUP == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// A day as a short month and the day of the month, such as "Mar 7".
pub fn format_short_date(day: Day) -> String {
    let (_, month, of_month) = day.ymd();
    format!("{} {of_month}", MONTHS[(month as usize + 11) % 12])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_goes_away_from_zero_and_nothing_else_moves() {
        assert_eq!(to_fixed(0.25, 1), "0.3");
        assert_eq!(to_fixed(0.75, 1), "0.8");
        assert_eq!(to_fixed(4.25, 1), "4.3");
        assert_eq!(to_fixed(-4.25, 1), "-4.3");
        assert_eq!(to_fixed(2.5, 0), "3");
        // 0.35 is stored just under 0.35, so it is not a half.
        assert_eq!(to_fixed(0.35, 1), "0.3");
        assert_eq!(to_fixed(2.666_666_666_666_666_5, 1), "2.7");
        assert_eq!(to_fixed(3.0, 1), "3.0");
        assert_eq!(to_fixed(0.0, 1), "0.0");
        assert_eq!(to_fixed(1_204_299.733_333, 1), "1204299.7");
    }

    #[test]
    fn a_count_gets_commas_and_no_empty_decimals() {
        assert_eq!(format_count(0.0), "0");
        assert_eq!(format_count(999.0), "999");
        assert_eq!(format_count(1000.0), "1,000");
        assert_eq!(format_count(36_128_992.0), "36,128,992");
        assert_eq!(format_count(3910.75), "3,910.75");
        assert_eq!(format_count(4686.5), "4,686.5");
        assert_eq!(format_count(0.45), "0.45");
        assert_eq!(format_count(1.234_56), "1.235");
        assert_eq!(format_count(-1234.5), "-1,234.5");
        assert_eq!(format_count(f64::NAN), "NaN");
    }

    #[test]
    fn a_day_reads_as_a_short_month_and_day() {
        assert_eq!(format_short_date(Day::from_number(0)), "Jan 1");
        let day = Day::parse("2025-03-07").expect("a day");
        assert_eq!(format_short_date(day), "Mar 7");
    }
}
