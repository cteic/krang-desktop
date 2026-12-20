//! How much of an agent's allowance is left, in one line, for the place a
//! person chooses which agent to send to.
//!
//! Nothing here is worked out by the app. A line repeats what a CLI printed
//! and when, or says that a turn ended at a usage limit. An agent whose CLI
//! prints no allowance says so and is never shown as having room.

use super::history::{Hit, Meter, Reading, latest};
use crate::chat::Agent;

/// How close an agent is to a limit. `Unknown` is not `Clear`: it means no
/// CLI said anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Clear,
    Unknown,
    Near,
    Out,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub level: Level,
    /// The tightest limit, or why there is none to show.
    pub text: String,
}

/// A share left at or under this is near. The app's own line, not a
/// provider's.
pub const NEAR_LEFT: f64 = 0.2;

/// A turn that ended at a limit counts against an agent for this long
/// when no later reading says otherwise. Five hours is the shortest
/// window any of these CLIs names.
pub const HIT_HOLDS: u64 = 5 * 60 * 60;

/// "4 min", "3 h", "2 d".
pub fn span(seconds: u64) -> String {
    match seconds {
        0..60 => String::from("under a minute"),
        60..3600 => format!("{} min", seconds / 60),
        3600..172_800 => match (seconds / 3600, seconds % 3600 / 60) {
            (hours, 0) => format!("{hours} h"),
            (hours, minutes) => format!("{hours} h {minutes} min"),
        },
        _ => format!("{} d", seconds / 86_400),
    }
}

/// Reads a time such as "2026-01-08T07:00:00Z", the form `agy` prints, as
/// seconds since 1970. None for any other form.
fn instant(time: &str) -> Option<u64> {
    let digits = |from: usize, to: usize| time.get(from..to)?.parse::<i64>().ok();
    let marks = time.len() == 20 && time.ends_with('Z') && time.get(10..11) == Some("T");
    if !marks {
        return None;
    }
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    let (hour, minute, second) = (digits(11, 13)?, digits(14, 16)?, digits(17, 19)?);
    // Days from 1970 to a date, by Howard Hinnant's civil-days method.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

/// When a limit's window ends, if the CLI said so in a form the app reads.
fn reset_of(meter: &Meter) -> Option<u64> {
    let stamped = meter.resets_at.and_then(|reset| u64::try_from(reset).ok());
    stamped.or_else(|| meter.reset_time.as_deref().and_then(instant))
}

/// The share left, when the agent gave a share: Antigravity what is left,
/// Codex a percentage used.
fn left_of(meter: &Meter) -> Option<f64> {
    let used = meter.used_percent.map(|used| 1.0 - used / 100.0);
    meter.remaining_fraction.or(used)
}

fn level_of(meter: &Meter) -> Level {
    let refused = meter
        .status
        .as_deref()
        .map(|status| status.starts_with("rejected") || status.starts_with("blocked"));
    let warned = meter.status.as_deref().map(|status| status != "allowed");
    match (left_of(meter), refused, warned) {
        (Some(left), _, _) if left <= 0.0 => Level::Out,
        (_, Some(true), _) => Level::Out,
        (Some(left), _, _) if left <= NEAR_LEFT => Level::Near,
        (_, _, Some(true)) => Level::Near,
        (None, _, None) if meter.utilization.is_none() => Level::Unknown,
        _ => Level::Clear,
    }
}

/// How tight a limit is among others of the same level: less left, or
/// more used, sorts later.
fn tightness(meter: &Meter) -> f64 {
    match (left_of(meter), meter.utilization) {
        (Some(left), _) => 1.0 - left,
        (None, Some(used)) => used,
        (None, None) => 0.0,
    }
}

/// One limit in words, with the CLI's own figures.
fn words(meter: &Meter, now: u64) -> String {
    let names = [meter.group.as_str(), meter.window.as_str()];
    let names: Vec<&str> = names.into_iter().filter(|name| !name.is_empty()).collect();
    let mut said = vec![names.join(", ").replace('_', " ")];
    if let Some(left) = meter.remaining_fraction {
        said.push(format!("{:.0}% left", left * 100.0));
    }
    if let Some(used) = meter.used_percent {
        said.push(format!("{used:.0}% used"));
    }
    if let Some(used) = meter.utilization {
        said.push(format!("utilization {used}"));
    }
    if let Some(status) = meter
        .status
        .as_deref()
        .filter(|status| *status != "allowed")
    {
        said.push(format!("status {}", status.replace('_', " ")));
    }
    match (reset_of(meter), &meter.reset_time) {
        (Some(reset), _) if reset > now => said.push(format!("resets in {}", span(reset - now))),
        (None, Some(reset)) => said.push(format!("resets {reset}")),
        _ => {}
    }
    said.join(" · ")
}

/// The tightest limit of an agent as a share used, for a bar. None when its
/// CLI gave no share: nothing is guessed.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub used: f64,
    pub level: Level,
    /// The window's name, as the CLI gives it.
    pub window: String,
    pub resets_in: Option<u64>,
    pub age: u64,
}

pub fn share(agent: Agent, readings: &[Reading], now: u64) -> Option<Share> {
    let reading = latest(readings, agent)?;
    share_of(tightest(reading, now)?, reading, now)
}

fn share_of(meter: &Meter, reading: &Reading, now: u64) -> Option<Share> {
    // Claude Code's `utilization` has no stated unit, so it is not a share.
    let used = 1.0 - left_of(meter)?;
    (0.0..=1.0).contains(&used).then(|| Share {
        used,
        level: level_of(meter),
        window: meter.window.replace('_', " "),
        resets_in: reset_of(meter).map(|reset| reset.saturating_sub(now)),
        age: now.saturating_sub(reading.at),
    })
}

/// Every limit of an agent's newest reading that came with a share and
/// has not reset since, in the order the CLI printed them.
pub fn shares(agent: Agent, readings: &[Reading], now: u64) -> Vec<Share> {
    let Some(reading) = latest(readings, agent) else {
        return Vec::new();
    };
    let live = reading
        .meters
        .iter()
        .filter(|meter| reset_of(meter).is_none_or(|reset| reset > now));
    live.filter_map(|meter| share_of(meter, reading, now))
        .collect()
}

/// When the limits a refused turn ran into end, if the CLI printed that.
/// Claude Code prints its limits and then the refusal, so the reading just
/// before the hit names them. None when one of them has no time.
fn end_of_hit(reading: &Reading, hit: u64) -> Option<u64> {
    let ends = reading
        .meters
        .iter()
        .filter(|meter| level_of(meter) == Level::Out)
        .map(reset_of)
        .filter(|end| end.is_none_or(|end| end > hit));
    ends.collect::<Option<Vec<u64>>>()?.into_iter().max()
}

/// When the newest turn that ended at a limit was, if it still counts:
/// under [`HIT_HOLDS`] old, newer than the agent's last reading, and not
/// past the reset that reading printed for the limit.
fn hit_in_force(agent: Agent, reading: Option<&Reading>, hits: &[Hit], now: u64) -> Option<u64> {
    hits.iter()
        .filter(|hit| hit.agent == agent && hit.at <= now)
        .map(|hit| hit.at)
        .max()
        .filter(|at| now - at < HIT_HOLDS)
        .filter(|at| reading.is_none_or(|reading| reading.at < *at))
        .filter(|at| {
            let end = reading.and_then(|reading| end_of_hit(reading, *at));
            end.is_none_or(|end| end > now)
        })
}

/// The tightest limit of a reading that has not reset since.
fn tightest(reading: &Reading, now: u64) -> Option<&Meter> {
    // A window that has since reset says nothing about now.
    let live = reading
        .meters
        .iter()
        .filter(|meter| reset_of(meter).is_none_or(|reset| reset > now));
    live.max_by(|a, b| {
        (level_of(a), tightness(a))
            .partial_cmp(&(level_of(b), tightness(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

/// When an agent that is out of allowance may work again, if its CLI
/// printed that. None when the agent is not out and when the limit came
/// with no reset time. A refusal names no time of its own, so a turn
/// refused since the reading has one only if the reading gave it.
pub fn out_until(agent: Agent, readings: &[Reading], hits: &[Hit], now: u64) -> Option<u64> {
    let reading = latest(readings, agent)?;
    if let Some(hit) = hit_in_force(agent, Some(reading), hits, now) {
        return end_of_hit(reading, hit);
    }
    let meter = tightest(reading, now).filter(|meter| level_of(meter) == Level::Out)?;
    reset_of(meter)
}

/// What is known of one agent's allowance at `now`. `local` is whether
/// its model runs on this machine.
pub fn of(agent: Agent, readings: &[Reading], hits: &[Hit], now: u64, local: bool) -> Standing {
    if local {
        return Standing {
            level: Level::Clear,
            text: String::from("Runs on this Mac. No allowance to spend."),
        };
    }
    let reading = latest(readings, agent);
    if let Some(at) = hit_in_force(agent, reading, hits, now) {
        let ended = format!("A turn ended at a usage limit {} ago.", span(now - at));
        let end = reading.and_then(|reading| end_of_hit(reading, at));
        return Standing {
            level: Level::Out,
            text: match end {
                Some(end) => format!("{ended} It resets in {}.", span(end - now)),
                None => ended,
            },
        };
    }
    let Some(reading) = reading else {
        let text = match agent {
            Agent::Claude => "No reading yet. Claude Code prints its limits with each reply.",
            Agent::Antigravity => "No reading yet.",
            Agent::Codex => "No reading yet. Codex writes its limits in its own records.",
            _ => "Its CLI prints no allowance. Only a refused turn shows a limit.",
        };
        return Standing {
            level: Level::Unknown,
            text: String::from(text),
        };
    };
    let tightest = tightest(reading, now);
    let age = span(now.saturating_sub(reading.at));
    match tightest {
        Some(meter) => Standing {
            level: level_of(meter),
            text: format!("{} · read {age} ago", words(meter, now)),
        },
        None => Standing {
            level: Level::Unknown,
            text: format!("Every window read {age} ago has reset since. No newer reading."),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn meter(window: &str, left: Option<f64>, used: Option<f64>, status: Option<&str>) -> Meter {
        Meter {
            window: window.into(),
            remaining_fraction: left,
            utilization: used,
            status: status.map(String::from),
            resets_at: Some(NOW as i64 + 7200),
            ..Meter::default()
        }
    }

    fn read(agent: Agent, ago: u64, meters: Vec<Meter>) -> Reading {
        Reading {
            at: NOW - ago,
            agent,
            meters,
        }
    }

    #[test]
    fn a_share_is_given_only_when_the_cli_printed_one() {
        let readings = [
            read(
                Agent::Claude,
                60,
                vec![
                    meter("five_hour", Some(0.75), None, Some("allowed")),
                    meter("seven_day", Some(0.5), None, Some("allowed")),
                ],
            ),
            read(
                Agent::Codex,
                60,
                vec![meter("weekly", None, Some(0.5), Some("allowed"))],
            ),
        ];
        let shown = share(Agent::Claude, &readings, NOW).unwrap();
        assert_eq!((shown.used, shown.window.as_str()), (0.5, "seven day"));
        assert_eq!((shown.resets_in, shown.age), (Some(7200), 60));
        assert_eq!(share(Agent::Codex, &readings, NOW), None);
        assert_eq!(share(Agent::Qwen, &readings, NOW), None);
    }

    #[test]
    fn every_live_limit_with_a_share_is_listed_in_the_order_printed() {
        let gone = Meter {
            resets_at: Some(NOW as i64 - 60),
            ..meter("one_hour", Some(0.1), None, None)
        };
        let readings = [read(
            Agent::Claude,
            60,
            vec![
                meter("five_hour", Some(0.75), None, Some("allowed")),
                gone,
                meter("seven_day", Some(0.5), None, Some("allowed")),
                meter("opus", None, Some(0.4), Some("allowed")),
            ],
        )];
        let listed: Vec<(f64, String)> = shares(Agent::Claude, &readings, NOW)
            .into_iter()
            .map(|share| (share.used, share.window))
            .collect();
        assert_eq!(
            listed,
            [
                (0.25, String::from("five hour")),
                (0.5, String::from("seven day"))
            ]
        );
        assert!(shares(Agent::Codex, &readings, NOW).is_empty());
    }

    #[test]
    fn the_tightest_limit_is_the_one_shown() {
        let readings = [read(
            Agent::Antigravity,
            600,
            vec![
                meter("weekly", Some(0.75), None, None),
                meter("5h", Some(0.1), None, None),
            ],
        )];
        let standing = of(Agent::Antigravity, &readings, &[], NOW, false);
        assert_eq!(standing.level, Level::Near);
        assert_eq!(
            standing.text,
            "5h · 10% left · resets in 2 h · read 10 min ago"
        );
    }

    #[test]
    fn a_status_the_cli_did_not_call_allowed_is_near_and_a_refusal_is_out() {
        let warned = [read(
            Agent::Claude,
            60,
            vec![meter("five_hour", None, Some(0.9), Some("allowed_warning"))],
        )];
        let standing = of(Agent::Claude, &warned, &[], NOW, false);
        assert_eq!(standing.level, Level::Near);
        assert_eq!(
            standing.text,
            "five hour · utilization 0.9 · status allowed warning · resets in 2 h · read 1 min ago"
        );
        let refused = [read(
            Agent::Claude,
            60,
            vec![meter("five_hour", None, Some(1.0), Some("rejected"))],
        )];
        assert_eq!(
            of(Agent::Claude, &refused, &[], NOW, false).level,
            Level::Out
        );
    }

    #[test]
    fn a_turn_that_ended_at_a_limit_counts_until_a_newer_reading_or_five_hours() {
        let hit = [Hit {
            at: NOW - 1800,
            agent: Agent::Codex,
        }];
        let standing = of(Agent::Codex, &[], &hit, NOW, false);
        assert_eq!(standing.level, Level::Out);
        assert_eq!(standing.text, "A turn ended at a usage limit 30 min ago.");
        // Six hours on, nothing is known again.
        let later = of(Agent::Codex, &[], &hit, NOW + 6 * 3600, false);
        assert_eq!(later.level, Level::Unknown);
        // A reading taken after the hit is the newer word.
        let hit = [Hit {
            at: NOW - 1800,
            agent: Agent::Claude,
        }];
        let newer = [read(
            Agent::Claude,
            60,
            vec![meter("five_hour", None, Some(0.1), Some("allowed"))],
        )];
        assert_eq!(
            of(Agent::Claude, &newer, &hit, NOW, false).level,
            Level::Clear
        );
    }

    #[test]
    fn a_refused_turn_takes_the_reset_its_cli_printed_just_before() {
        let out = |window: &str, reset: Option<i64>| Meter {
            resets_at: reset,
            ..meter(window, None, Some(1.0), Some("rejected"))
        };
        let reset = NOW + 600;
        let hits = [Hit {
            at: NOW - 8,
            agent: Agent::Claude,
        }];
        let known = [read(
            Agent::Claude,
            10,
            vec![out("five_hour", Some(reset as i64))],
        )];
        assert_eq!(out_until(Agent::Claude, &known, &hits, NOW), Some(reset));
        let standing = of(Agent::Claude, &known, &hits, NOW, false);
        assert_eq!(standing.level, Level::Out);
        let text = "A turn ended at a usage limit under a minute ago. It resets in 10 min.";
        assert_eq!(standing.text, text);
        // Past the reset the refusal no longer counts.
        let later = of(Agent::Claude, &known, &hits, reset + 1, false);
        assert_eq!(later.level, Level::Unknown);
        assert_eq!(out_until(Agent::Claude, &known, &hits, reset + 1), None);
        // With a second limit that names no time, nothing is known.
        let both = vec![out("five_hour", Some(reset as i64)), out("seven_day", None)];
        let unsure = [read(Agent::Claude, 10, both)];
        assert_eq!(out_until(Agent::Claude, &unsure, &hits, NOW), None);
        let still = of(Agent::Claude, &unsure, &hits, reset + 1, false);
        assert_eq!(still.level, Level::Out);
    }

    #[test]
    fn no_reading_is_unknown_and_never_clear() {
        for agent in [Agent::Claude, Agent::Codex, Agent::Antigravity] {
            assert_eq!(of(agent, &[], &[], NOW, false).level, Level::Unknown);
        }
        // A window that reset since it was read says nothing about now.
        let mut old = meter("5h", Some(0.0), None, None);
        old.resets_at = Some(NOW as i64 - 60);
        let stale = [read(Agent::Antigravity, 7200, vec![old])];
        assert_eq!(
            of(Agent::Antigravity, &stale, &[], NOW, false).level,
            Level::Unknown
        );
    }

    #[test]
    fn a_reset_time_in_words_is_read_and_a_window_past_it_is_dropped() {
        assert_eq!(instant("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(instant("2027-01-15T08:00:00Z"), Some(NOW));
        assert_eq!(instant("next Tuesday"), None);
        let mut weekly = meter("weekly", Some(0.05), None, None);
        weekly.resets_at = None;
        weekly.reset_time = Some(String::from("2027-01-15T07:00:00Z"));
        let stale = [read(Agent::Antigravity, 7200, vec![weekly.clone()])];
        assert_eq!(
            of(Agent::Antigravity, &stale, &[], NOW, false).level,
            Level::Unknown
        );
        weekly.reset_time = Some(String::from("2027-01-15T11:00:00Z"));
        let live = [read(Agent::Antigravity, 60, vec![weekly])];
        assert_eq!(
            of(Agent::Antigravity, &live, &[], NOW, false).text,
            "weekly · 5% left · resets in 3 h · read 1 min ago"
        );
    }

    #[test]
    fn a_model_on_this_mac_has_nothing_to_spend() {
        let standing = of(Agent::Qwen, &[], &[], NOW, true);
        assert_eq!(standing.level, Level::Clear);
    }
}
