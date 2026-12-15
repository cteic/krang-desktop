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

fn level_of(meter: &Meter) -> Level {
    let refused = meter
        .status
        .as_deref()
        .map(|status| status.starts_with("rejected") || status.starts_with("blocked"));
    let warned = meter.status.as_deref().map(|status| status != "allowed");
    match (meter.remaining_fraction, refused, warned) {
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
    match (meter.remaining_fraction, meter.utilization) {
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
    match (&meter.reset_time, meter.resets_at) {
        (_, Some(reset)) if reset as u64 > now => {
            said.push(format!("resets in {}", span(reset as u64 - now)));
        }
        (Some(reset), None) => said.push(format!("resets {reset}")),
        _ => {}
    }
    said.join(" · ")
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
    let hit = hits
        .iter()
        .filter(|hit| hit.agent == agent && hit.at <= now)
        .map(|hit| hit.at)
        .max()
        .filter(|at| now - at < HIT_HOLDS)
        .filter(|at| reading.is_none_or(|reading| reading.at < *at));
    if let Some(at) = hit {
        return Standing {
            level: Level::Out,
            text: format!("A turn ended at a usage limit {} ago.", span(now - at)),
        };
    }
    let Some(reading) = reading else {
        let text = match agent {
            Agent::Claude => "No reading yet. Claude Code prints its limits with each reply.",
            Agent::Antigravity => "No reading yet.",
            _ => "Its CLI prints no allowance. Only a refused turn shows a limit.",
        };
        return Standing {
            level: Level::Unknown,
            text: String::from(text),
        };
    };
    // A window that has since reset says nothing about now.
    let live = reading
        .meters
        .iter()
        .filter(|meter| meter.resets_at.is_none_or(|reset| reset as u64 > now));
    let tightest = live.max_by(|a, b| {
        (level_of(a), tightness(a))
            .partial_cmp(&(level_of(b), tightness(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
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
    fn a_model_on_this_mac_has_nothing_to_spend() {
        let standing = of(Agent::Qwen, &[], &[], NOW, true);
        assert_eq!(standing.level, Level::Clear);
    }
}
