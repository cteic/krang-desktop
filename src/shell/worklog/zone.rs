//! Local time for the worklog: which day a moment falls in, and which
//! moment a time on the wall clock is.
//!
//! A "wall" time is what a clock on the wall shows, counted in seconds as
//! if it were UTC. The app carries no zone database. `Rules::System` asks
//! the Mac through `localtime_r` and `mktime`, so summer time is right for
//! the Mac's own zone and for no other zone.

use crate::shell::spend::{date, day_of};

pub const DAY: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rules {
    /// The zone this Mac is set to.
    System,
    /// A zone that is always this many seconds ahead of UTC. Tests use it.
    Fixed(i64),
    /// A zone that moves its clocks once, at a moment: seconds ahead of
    /// UTC before it and after it.
    #[cfg(test)]
    Change { at: i64, before: i64, after: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    /// The zone's name as a calendar writes it, such as `Europe/Dublin`.
    pub name: Option<String>,
    pub rules: Rules,
}

impl Zone {
    /// The Mac's zone. Its name is `TZ` when that is set, or else where
    /// `/etc/localtime` points.
    pub fn system() -> Self {
        let set = std::env::var("TZ").ok().filter(|name| !name.is_empty());
        let name = set
            .map(|name| name.trim_start_matches(':').to_string())
            .or_else(|| {
                let link = std::fs::read_link("/etc/localtime").ok()?;
                let link = link.to_string_lossy().into_owned();
                let (_, name) = link.split_once("zoneinfo/")?;
                Some(name.to_string())
            });
        Self {
            name,
            rules: Rules::System,
        }
    }

    pub fn fixed(name: &str, offset: i64) -> Self {
        Self {
            name: Some(name.to_string()),
            rules: Rules::Fixed(offset),
        }
    }

    /// Whether a calendar's zone name is this zone.
    pub fn is(&self, name: &str) -> bool {
        self.name.as_deref() == Some(name)
    }

    /// The wall time at a moment.
    pub fn wall(&self, moment: i64) -> i64 {
        match self.rules {
            Rules::Fixed(offset) => moment + offset,
            #[cfg(test)]
            Rules::Change { at, before, after } => {
                moment + if moment < at { before } else { after }
            }
            Rules::System => {
                let mut parts = std::mem::MaybeUninit::<libc::tm>::zeroed();
                let seconds = moment as libc::time_t;
                // SAFETY: both pointers are valid for the call, and
                // `localtime_r` fills the struct before it returns a
                // pointer that is not null.
                let offset = unsafe {
                    if libc::localtime_r(&seconds, parts.as_mut_ptr()).is_null() {
                        0
                    } else {
                        parts.assume_init().tm_gmtoff
                    }
                };
                moment + offset
            }
        }
    }

    /// The moment a wall time names. A time the clocks skip in spring is
    /// moved on by `mktime`, and of a time that comes twice in autumn
    /// `mktime` picks one.
    pub fn moment(&self, wall: i64) -> i64 {
        match self.rules {
            Rules::Fixed(offset) => wall - offset,
            // A time that is skipped is moved on, and of one that comes
            // twice this is the first.
            #[cfg(test)]
            Rules::Change { at, before, after } => match wall - before {
                moment if moment < at => moment,
                _ if wall - after < at => wall - before,
                _ => wall - after,
            },
            Rules::System => {
                let (year, month, day) = date(wall.div_euclid(DAY));
                let of_day = wall.rem_euclid(DAY);
                // SAFETY: a `tm` of zeroes is a valid value.
                let mut parts: libc::tm = unsafe { std::mem::zeroed() };
                parts.tm_year = (year - 1900) as libc::c_int;
                parts.tm_mon = month as libc::c_int - 1;
                parts.tm_mday = day as libc::c_int;
                parts.tm_hour = (of_day / 3600) as libc::c_int;
                parts.tm_min = (of_day % 3600 / 60) as libc::c_int;
                parts.tm_sec = (of_day % 60) as libc::c_int;
                parts.tm_isdst = -1;
                // SAFETY: the pointer is valid for the call.
                unsafe { libc::mktime(&mut parts) as i64 }
            }
        }
    }

    /// The local day a moment falls in, counted from 1 January 1970.
    pub fn day(&self, moment: i64) -> i64 {
        self.wall(moment).div_euclid(DAY)
    }

    /// The moment a local day starts.
    pub fn day_start(&self, day: i64) -> i64 {
        self.moment(day * DAY)
    }
}

/// The day of the week of a day count: 0 is Monday and 6 is Sunday.
pub fn weekday(day: i64) -> u32 {
    // 1 January 1970 was a Thursday.
    (day + 3).rem_euclid(7) as u32
}

/// The Monday of a day's week.
pub fn week_start(day: i64) -> i64 {
    day - i64::from(weekday(day))
}

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A day as a heading shows it: `Mon 2 Mar 2026`.
pub fn day_label(day: i64) -> String {
    let (year, month, date) = date(day);
    let name = DAYS[weekday(day) as usize];
    let month = MONTHS[(month as usize + 11) % 12];
    format!("{name} {date} {month} {year}")
}

/// A day as a column of a week is headed: `Mon 2`.
pub fn weekday_label(day: i64) -> String {
    format!("{} {}", DAYS[weekday(day) as usize], date(day).2)
}

/// The week from a Monday as a heading shows it: `2 to 8 Mar 2026`. The
/// month and the year are written twice only when they change.
pub fn week_label(monday: i64) -> String {
    let (from, to) = (date(monday), date(monday + 6));
    let name = |month: u32| MONTHS[(month as usize + 11) % 12];
    let start = match (from.0 == to.0, from.1 == to.1) {
        (false, _) => format!("{} {} {}", from.2, name(from.1), from.0),
        (true, false) => format!("{} {}", from.2, name(from.1)),
        (true, true) => from.2.to_string(),
    };
    format!("{start} to {} {} {}", to.2, name(to.1), to.0)
}

/// A day as the entry form reads and writes it: `2026-03-02`.
pub fn day_text(day: i64) -> String {
    let (year, month, date) = date(day);
    format!("{year:04}-{month:02}-{date:02}")
}

/// The reverse of [`day_text`]. None when the text is no real date.
pub fn day_from(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-').map(str::parse::<i64>);
    let (year, month, date) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    let day = day_of(year, month as u32, date as u32);
    // 31 February counts on into March, so it does not read back the same.
    (day_text(day) == format!("{year:04}-{month:02}-{date:02}")).then_some(day)
}

/// The time of day of a wall time: `09:05`.
pub fn clock_text(wall: i64) -> String {
    let of_day = wall.rem_euclid(DAY);
    format!("{:02}:{:02}", of_day / 3600, of_day % 3600 / 60)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// 09:00 UTC on Monday 2 March 2026.
    const MONDAY: i64 = 1_772_442_000;

    #[test]
    fn a_fixed_zone_moves_the_day_and_the_clock() {
        let dublin = Zone::fixed("Europe/Dublin", 0);
        let tokyo = Zone::fixed("Asia/Tokyo", 9 * 3600);
        assert_eq!(day_label(dublin.day(MONDAY)), "Mon 2 Mar 2026");
        assert_eq!(clock_text(dublin.wall(MONDAY)), "09:00");
        assert_eq!(clock_text(tokyo.wall(MONDAY)), "18:00");
        // 20:00 UTC is already Tuesday in Tokyo.
        let late = MONDAY + 11 * 3600;
        assert_eq!(tokyo.day(late), dublin.day(late) + 1);
        assert_eq!(tokyo.day_start(tokyo.day(late)), MONDAY + 6 * 3600);
        assert!(tokyo.is("Asia/Tokyo") && !tokyo.is("Europe/Dublin"));
    }

    #[test]
    fn the_system_zone_reads_back_a_midday_it_wrote() {
        // Midday is never a time the clocks skip or repeat.
        let zone = Zone::system();
        let midday = day_of(2026, 7, 14) * DAY + 12 * 3600;
        assert_eq!(zone.wall(zone.moment(midday)), midday);
        assert_eq!(zone.day(zone.day_start(20_000)), 20_000);
    }

    /// Dublin around the last Sunday of March 2026, when 01:00 became 02:00.
    pub fn dublin_in_spring() -> Zone {
        let at = day_of(2026, 3, 29) * DAY + 3600;
        let rules = Rules::Change {
            at,
            before: 0,
            after: 3600,
        };
        Zone {
            name: Some(String::from("Europe/Dublin")),
            rules,
        }
    }

    #[test]
    fn a_week_is_seven_days_over_a_month_end_and_a_clock_change() {
        let zone = dublin_in_spring();
        let sunday = day_of(2026, 3, 29);
        let monday = week_start(sunday);
        assert_eq!(day_label(monday), "Mon 23 Mar 2026");
        assert_eq!((week_start(monday), monday + 6), (monday, sunday));
        // The Sunday is an hour short, and each day still starts at its
        // own midnight and the next week on a Monday.
        let long = |day: i64| zone.day_start(day + 1) - zone.day_start(day);
        assert_eq!((long(sunday - 1), long(sunday)), (DAY, DAY - 3600));
        for day in monday..monday + 14 {
            let start = zone.day_start(day);
            assert_eq!((zone.day(start), zone.day(start - 1)), (day, day - 1));
            assert_eq!(zone.wall(zone.moment(day * DAY + 36_000)) % DAY, 36_000);
        }
        // 01:30 was skipped: it is the moment an hour after 00:30.
        let skipped = zone.moment(sunday * DAY + 5400);
        assert_eq!(clock_text(zone.wall(skipped)), "02:30");

        assert_eq!(week_label(monday), "23 to 29 Mar 2026");
        assert_eq!(week_label(monday + 7), "30 Mar to 5 Apr 2026");
        let new_year = week_start(day_of(2027, 1, 1));
        assert_eq!(week_label(new_year), "28 Dec 2026 to 3 Jan 2027");
        assert_eq!(weekday_label(new_year + 4), "Fri 1");
    }

    #[test]
    fn days_are_named_and_read_back() {
        assert_eq!(weekday(0), 3);
        assert_eq!(weekday(day_of(2026, 3, 1)), 6);
        let day = day_of(2026, 12, 31);
        assert_eq!(day_label(day), "Thu 31 Dec 2026");
        assert_eq!(day_text(day), "2026-12-31");
        assert_eq!(day_from("2026-12-31"), Some(day));
        assert_eq!(day_from(" 2026-03-02 "), Some(day_of(2026, 3, 2)));
        for wrong in [
            "2026-02-31",
            "2026-13-01",
            "2026-3",
            "today",
            "2026-03-02-1",
        ] {
            assert_eq!(day_from(wrong), None, "{wrong}");
        }
    }
}
