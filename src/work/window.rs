//! The planner's own settings: the hours a plan is for, and the person's
//! limits on them.
//!
//! ```toml
//! [planner]
//! start = "23:00"
//! end = "07:00"
//! at_once = 1
//!
//! [planner.cap_hours]
//! claude = 4
//! ```
//!
//! Every key is optional. With none, the window is 23:00 to 07:00, each
//! agent runs one item at a time and there is no cap. A cap is the most
//! hours the person lets a plan give one agent in one window. It is their
//! own number: the app reads no provider's limit into it.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::fit::Rules;
use crate::chat::Agent;

pub const DEFAULT_START: &str = "23:00";
pub const DEFAULT_END: &str = "07:00";

#[derive(Debug, Default, Deserialize)]
struct Table {
    start: Option<String>,
    end: Option<String>,
    at_once: Option<usize>,
    #[serde(default)]
    cap_hours: BTreeMap<String, f64>,
}

#[derive(Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    planner: Table,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// When the window starts and ends, in seconds into the day.
    pub from: i64,
    pub to: i64,
    pub rules: Rules,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            from: of_day(DEFAULT_START).unwrap_or_default(),
            to: of_day(DEFAULT_END).unwrap_or_default(),
            rules: Rules {
                cap_hours: Vec::new(),
                at_once: 1,
            },
        }
    }
}

/// "23:00" as seconds into the day. None for anything else.
pub fn of_day(time: &str) -> Option<i64> {
    let (hours, minutes) = time.split_once(':')?;
    let two = |part: &str| (part.len() == 2).then(|| part.parse::<i64>().ok())?;
    let (hours, minutes) = (two(hours)?, two(minutes)?);
    ((0..24).contains(&hours) && (0..60).contains(&minutes)).then_some(hours * 3600 + minutes * 60)
}

/// Seconds into the day, or a moment's wall time, as "23:00".
pub fn hhmm(wall: i64) -> String {
    let of_day = wall.rem_euclid(86_400);
    format!("{:02}:{:02}", of_day / 3600, of_day % 3600 / 60)
}

/// The `[planner]` table of `settings.toml`. A time that is not HH:MM, a
/// name that is no agent, a cap of zero or less and `at_once = 0` are
/// errors, so a typo is not silently ignored.
pub fn configured(text: &str) -> Result<Settings, String> {
    let file: File =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    let table = file.planner;
    let mut settings = Settings::default();
    for (key, typed, slot) in [
        ("start", &table.start, &mut settings.from),
        ("end", &table.end, &mut settings.to),
    ] {
        if let Some(typed) = typed {
            *slot = of_day(typed)
                .ok_or_else(|| format!("[planner] {key} is not a time such as 23:00"))?;
        }
    }
    if let Some(at_once) = table.at_once {
        if at_once == 0 {
            return Err(String::from("[planner] at_once is 0: it must be 1 or more"));
        }
        settings.rules.at_once = at_once;
    }
    for (name, hours) in table.cap_hours {
        let agent = Agent::from_name(&name).ok_or_else(|| {
            let known: Vec<&str> = Agent::ALL.iter().map(|agent| agent.name()).collect();
            format!(
                "[planner.cap_hours] has {name}, which is not one of {}",
                known.join(", ")
            )
        })?;
        if hours.is_nan() || hours <= 0.0 {
            return Err(format!("[planner.cap_hours] {name} is not above zero"));
        }
        settings.rules.cap_hours.push((agent, hours));
    }
    Ok(settings)
}

/// The planner's settings in the person's own file, or why the file was
/// not used. A missing file is the defaults.
pub fn load() -> Result<Settings, String> {
    let file =
        crate::shell::store::state_dir().map(|dir| dir.join(crate::chat::harness::SETTINGS_FILE));
    match file.and_then(|file| std::fs::read_to_string(file).ok()) {
        Some(text) => configured(&text),
        None => Ok(Settings::default()),
    }
}

impl Settings {
    /// The window and the limits in one line, for the head of a plan.
    pub fn words(&self) -> String {
        let at_once = match self.rules.at_once {
            0 | 1 => String::from("one item at a time for each agent"),
            many => format!("{many} items at a time for each agent"),
        };
        let caps: Vec<String> = self
            .rules
            .cap_hours
            .iter()
            .map(|(agent, hours)| format!("{} {hours} h", agent.label()))
            .collect();
        let caps = match caps.is_empty() {
            true => String::from("no cap on hours set"),
            false => format!("your cap: {}", caps.join(", ")),
        };
        format!(
            "Window {} to {} · {at_once} · {caps}",
            hhmm(self.from),
            hhmm(self.to)
        )
    }
}

/// The window a plan is for: the one `now` is in, or else the next to
/// start. Every figure is wall-clock seconds; `from` and `to` are seconds
/// into a day, and a window whose end is not after its start runs over
/// midnight. A window under way starts at `now`.
pub fn window_at(now: i64, from: i64, to: i64) -> (i64, i64) {
    const DAY: i64 = 86_400;
    let length = match (to - from).rem_euclid(DAY) {
        0 => DAY,
        length => length,
    };
    let today = now.div_euclid(DAY) * DAY + from;
    let start = [today - DAY, today, today + DAY]
        .into_iter()
        .find(|start| start + length > now)
        .unwrap_or(today + DAY);
    (start.max(now), start + length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_table_is_eleven_to_seven_one_at_a_time_and_no_cap() {
        let settings = configured("[subscriptions.claude]\nplan = \"Max\"\n");
        assert_eq!(settings, Ok(Settings::default()));
        let settings = Settings::default();
        assert_eq!((settings.from, settings.to), (23 * 3600, 7 * 3600));
        assert_eq!(
            settings.words(),
            "Window 23:00 to 07:00 · one item at a time for each agent · no cap on hours set"
        );
    }

    #[test]
    fn a_typed_table_sets_the_window_the_cap_and_how_many_at_once() {
        let text = "[planner]\nstart = \"22:30\"\nend = \"06:00\"\nat_once = 2\n\
                    [planner.cap_hours]\nclaude = 4\ncodex = 2.5\n";
        let settings = configured(text).unwrap_or_default();
        assert_eq!((settings.from, settings.to), (22 * 3600 + 1800, 6 * 3600));
        assert_eq!(settings.rules.at_once, 2);
        assert_eq!(settings.rules.cap(Agent::Claude), Some(4.0));
        assert_eq!(settings.rules.cap(Agent::Codex), Some(2.5));
        assert_eq!(settings.rules.cap(Agent::Qwen), None);
        assert_eq!(
            settings.words(),
            "Window 22:30 to 06:00 · 2 items at a time for each agent · your cap: Claude Code 4 h, Codex 2.5 h"
        );
    }

    #[test]
    fn a_typo_is_an_error_and_never_a_silent_default() {
        let refused = [
            (
                "[planner]\nstart = \"11pm\"\n",
                "[planner] start is not a time such as 23:00",
            ),
            (
                "[planner]\nend = \"24:00\"\n",
                "[planner] end is not a time such as 23:00",
            ),
            (
                "[planner]\nat_once = 0\n",
                "[planner] at_once is 0: it must be 1 or more",
            ),
            (
                "[planner.cap_hours]\nclaude = 0\n",
                "[planner.cap_hours] claude is not above zero",
            ),
        ];
        for (text, why) in refused {
            assert_eq!(configured(text), Err(String::from(why)));
        }
        let unknown = configured("[planner.cap_hours]\nclade = 3\n");
        assert!(unknown.is_err_and(|error| error.contains("clade, which is not one of claude")));
        assert_eq!(of_day("7:00"), None);
        assert_eq!(of_day("07:60"), None);
        assert_eq!(hhmm(31 * 3600 + 5 * 60), "07:05");
    }

    #[test]
    fn the_window_is_the_one_under_way_or_the_next() {
        const H: i64 = 3600;
        let (from, to) = (23 * H, 7 * H);
        // 20:00 on day 10: tonight, 23:00 to 07:00.
        let day = 10 * 24 * H;
        assert_eq!(
            window_at(day + 20 * H, from, to),
            (day + 23 * H, day + 31 * H)
        );
        // 02:00: the window began yesterday evening and is under way.
        assert_eq!(window_at(day + 2 * H, from, to), (day + 2 * H, day + 7 * H));
        // 07:00 exactly: that window is over.
        assert_eq!(
            window_at(day + 7 * H, from, to),
            (day + 23 * H, day + 31 * H)
        );
        // A daytime window, before, during and after.
        assert_eq!(
            window_at(day + 8 * H, 9 * H, 17 * H),
            (day + 9 * H, day + 17 * H)
        );
        assert_eq!(
            window_at(day + 12 * H, 9 * H, 17 * H),
            (day + 12 * H, day + 17 * H)
        );
        assert_eq!(
            window_at(day + 18 * H, 9 * H, 17 * H),
            (day + 33 * H, day + 41 * H)
        );
        // The same start and end is a whole day.
        assert_eq!(
            window_at(day + 12 * H, 9 * H, 9 * H),
            (day + 12 * H, day + 33 * H)
        );
    }
}
