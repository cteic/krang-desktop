//! What the CLIs printed about allowance, kept over time, and the turns that
//! ended at a usage limit.
//!
//! `quota-history.jsonl` in the state folder has one line per reading, with
//! every field as the CLI printed it and the time the app read it. A trend
//! in the usage pane is then a trend in real readings. `limit-hits.jsonl`
//! has one line per turn a CLI ended with a usage-limit message. A line
//! that does not parse is skipped.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::day_of;
use crate::chat::Agent;
use crate::chat::quota::{Limit, Quota};

/// One limit of a reading. The fields are those of [`Limit`], unchanged.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Meter {
    pub group: String,
    pub name: String,
    pub window: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_fraction: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utilization: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

impl From<&Limit> for Meter {
    fn from(limit: &Limit) -> Self {
        Self {
            group: limit.group.clone(),
            name: limit.name.clone(),
            window: limit.window.clone(),
            remaining_fraction: limit.remaining_fraction,
            utilization: limit.utilization,
            reset_time: limit.reset_time.clone(),
            resets_at: limit.resets_at,
            status: limit.status.clone(),
        }
    }
}

impl Meter {
    /// When the limit resets, in seconds since 1970: Claude Code's number,
    /// or Antigravity's text when it is a UTC time such as
    /// `2026-01-08T07:00:00Z`. None when the CLI printed neither.
    pub fn resets(&self) -> Option<i64> {
        self.resets_at
            .or_else(|| self.reset_time.as_deref().and_then(utc_seconds))
    }

    /// Whether the limit covers about a week, by the CLI's own name for it.
    pub fn is_weekly(&self) -> bool {
        matches!(self.window.as_str(), "weekly" | "seven_day")
    }
}

/// Reads `YYYY-MM-DDTHH:MM:SSZ`, with or without a fraction of a second.
fn utc_seconds(text: &str) -> Option<i64> {
    let text = text.trim().strip_suffix('Z')?;
    let (day, time) = text.split_once('T')?;
    let mut day = day.split('-').map(str::parse::<i64>);
    let (year, month, date) = (day.next()?.ok()?, day.next()?.ok()?, day.next()?.ok()?);
    let mut time = time.split('.').next()?.split(':').map(str::parse::<i64>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    let in_range = (1..=12).contains(&month)
        && (1..=31).contains(&date)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    in_range.then(|| {
        day_of(year, month as u32, date as u32) * 86_400 + hour * 3600 + minute * 60 + second
    })
}

/// What one CLI printed at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Seconds since 1970, when the app read it.
    pub at: u64,
    pub agent: Agent,
    pub meters: Vec<Meter>,
}

impl Reading {
    pub fn of(agent: Agent, quota: &Quota, at: u64) -> Self {
        Self {
            at,
            agent,
            meters: quota.limits.iter().map(Meter::from).collect(),
        }
    }
}

/// A turn a CLI ended with a usage-limit message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub at: u64,
    pub agent: Agent,
}

pub fn readings_file(dir: &Path) -> PathBuf {
    dir.join("quota-history.jsonl")
}

pub fn hits_file(dir: &Path) -> PathBuf {
    dir.join("limit-hits.jsonl")
}

fn append_line<T: Serialize>(file: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_vec(value).map_err(std::io::Error::other)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    file.write_all(&line)
}

fn read_lines<T: for<'a> Deserialize<'a>>(file: &Path) -> Vec<T> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Every reading kept, oldest first. A missing file is no readings.
pub fn read(dir: &Path) -> Vec<Reading> {
    read_lines(&readings_file(dir))
}

pub fn append(dir: &Path, reading: &Reading) -> std::io::Result<()> {
    append_line(&readings_file(dir), reading)
}

/// How long the same figures are not written again. Claude Code prints its
/// limits after every reply, and most lines repeat the one before.
const REPEAT_SECONDS: u64 = 60 * 60;

/// Keeps what a CLI printed, unless the agent's last kept reading says the
/// same and is under an hour old. Says whether a line was written.
pub fn record(dir: &Path, agent: Agent, quota: &Quota, now: u64) -> std::io::Result<bool> {
    let reading = Reading::of(agent, quota, now);
    if reading.meters.is_empty() {
        return Ok(false);
    }
    let kept = read(dir);
    let repeat = latest(&kept, agent).is_some_and(|last| {
        last.meters == reading.meters && now.saturating_sub(last.at) < REPEAT_SECONDS
    });
    if repeat {
        return Ok(false);
    }
    append(dir, &reading).map(|()| true)
}

/// The newest reading of an agent.
pub fn latest(readings: &[Reading], agent: Agent) -> Option<&Reading> {
    readings
        .iter()
        .filter(|reading| reading.agent == agent)
        .max_by_key(|reading| reading.at)
}

pub fn read_hits(dir: &Path) -> Vec<Hit> {
    read_lines(&hits_file(dir))
}

/// Notes that a turn of this agent ended at a usage limit.
pub fn record_hit(dir: &Path, agent: Agent, now: u64) -> std::io::Result<()> {
    append_line(&hits_file(dir), &Hit { at: now, agent })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-quota-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn weekly(remaining: f64, reset: &str) -> Quota {
        Quota {
            limits: vec![Limit {
                group: "Gemini Models".into(),
                name: "Weekly Limit Remaining".into(),
                window: "weekly".into(),
                remaining_fraction: Some(remaining),
                reset_time: Some(reset.into()),
                ..Limit::default()
            }],
        }
    }

    #[test]
    fn a_reading_is_kept_as_printed_and_reads_back() {
        let dir = scratch("roundtrip");
        let quota = weekly(0.75, "2026-01-08T07:00:00Z");
        assert_eq!(
            record(&dir, Agent::Antigravity, &quota, 100).ok(),
            Some(true)
        );
        let kept = read(&dir);
        assert_eq!(kept, [Reading::of(Agent::Antigravity, &quota, 100)]);
        assert_eq!(kept[0].meters[0].remaining_fraction, Some(0.75));
        assert_eq!(
            kept[0].meters[0].reset_time.as_deref(),
            Some("2026-01-08T07:00:00Z")
        );
        assert_eq!(kept[0].meters[0].utilization, None);
        assert!(read(&scratch("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repeat_inside_the_hour_is_not_written_twice() {
        let dir = scratch("repeat");
        let quota = weekly(0.75, "2026-01-08T07:00:00Z");
        let wrote = |agent, quota: &Quota, now| record(&dir, agent, quota, now).ok();
        assert_eq!(wrote(Agent::Antigravity, &quota, 100), Some(true));
        assert_eq!(wrote(Agent::Antigravity, &quota, 200), Some(false));
        // Another agent, changed figures and a later hour are all news.
        assert_eq!(wrote(Agent::Claude, &quota, 200), Some(true));
        let less = weekly(0.5, "2026-01-08T07:00:00Z");
        assert_eq!(wrote(Agent::Antigravity, &less, 300), Some(true));
        assert_eq!(
            wrote(Agent::Antigravity, &less, 300 + REPEAT_SECONDS),
            Some(true)
        );
        assert_eq!(wrote(Agent::Codex, &Quota::default(), 400), Some(false));
        let kept = read(&dir);
        assert_eq!(kept.len(), 4);
        assert_eq!(
            latest(&kept, Agent::Antigravity).map(|last| last.at),
            Some(3900)
        );
        assert_eq!(latest(&kept, Agent::Codex), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_line_costs_only_itself_and_hits_are_kept() {
        let dir = scratch("broken");
        let quota = weekly(1.0, "2026-01-08T07:00:00Z");
        append(&dir, &Reading::of(Agent::Antigravity, &quota, 1)).unwrap_or_default();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(readings_file(&dir))
            .ok();
        if let Some(file) = &mut file {
            let _ = file.write_all(b"{\"at\": 2, \"agent\"\n");
        }
        append(&dir, &Reading::of(Agent::Antigravity, &quota, 3)).unwrap_or_default();
        assert_eq!(read(&dir).len(), 2);
        assert!(read_hits(&dir).is_empty());
        record_hit(&dir, Agent::Claude, 50).unwrap_or_default();
        let hit = Hit {
            at: 50,
            agent: Agent::Claude,
        };
        assert_eq!(read_hits(&dir), [hit]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reset_time_is_read_from_either_form() {
        let meter = |reset_time: Option<&str>, resets_at| Meter {
            reset_time: reset_time.map(String::from),
            resets_at,
            ..Meter::default()
        };
        assert_eq!(
            meter(Some("2026-01-08T07:00:00Z"), None).resets(),
            Some(1_767_855_600)
        );
        assert_eq!(
            meter(Some("2026-01-08T07:00:00.250Z"), None).resets(),
            Some(1_767_855_600)
        );
        assert_eq!(
            meter(None, Some(1_767_268_800)).resets(),
            Some(1_767_268_800)
        );
        // Text that is not a UTC time is left alone, never guessed at.
        assert_eq!(meter(Some("in 6 days"), None).resets(), None);
        assert_eq!(meter(Some("2026-13-08T07:00:00Z"), None).resets(), None);
        assert_eq!(meter(None, None).resets(), None);
        let named = |window: &str| Meter {
            window: window.into(),
            ..Meter::default()
        };
        assert!(named("weekly").is_weekly() && named("seven_day").is_weekly());
        assert!(!named("5h").is_weekly() && !named("five_hour").is_weekly());
    }
}

/// Made-up readings for the tests of this module's neighbours.
#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;

    pub fn weekly(remaining: f64, reset: Option<&str>) -> Meter {
        Meter {
            group: "Gemini Models".into(),
            name: "Weekly Limit Remaining".into(),
            window: "weekly".into(),
            remaining_fraction: Some(remaining),
            reset_time: reset.map(String::from),
            ..Meter::default()
        }
    }

    pub fn reading(agent: Agent, at: u64, meter: Meter) -> Reading {
        Reading {
            at,
            agent,
            meters: vec![meter],
        }
    }
}
