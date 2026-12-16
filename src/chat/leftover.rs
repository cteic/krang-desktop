//! Agents that outlived the app.
//!
//! Quitting stops every agent. An app that is killed, or that crashes,
//! stops none, and they run on with nobody to see or answer them. A chat
//! resumed then would put two agents on one session. So the app keeps a
//! list of the agents it runs, and the next start ends any still there.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::runner;
use crate::shell::ledger::now_seconds;

/// An agent this app started: its process group, whose first process has
/// the same number, and when it began in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub group: i32,
    pub began: u64,
}

/// How far apart two readings of one start time may be. A number is used
/// again after its process has gone, and the time tells the two apart.
const SAME_START: u64 = 3;

/// The list of agents. Another kind of helper keeps a list of its own.
pub const AGENTS: &str = "running-agents";

fn file(dir: &Path, list: &str) -> PathBuf {
    dir.join(format!("{list}.json"))
}

/// Brings a list up to date with the groups that run now. True when that
/// changed it.
pub fn update(agents: &mut Vec<Agent>, groups: &[i32]) -> bool {
    let before = agents.len();
    agents.retain(|agent| groups.contains(&agent.group));
    let kept = agents.len();
    for group in groups {
        if !agents.iter().any(|agent| agent.group == *group) {
            agents.push(Agent {
                group: *group,
                began: now_seconds(),
            });
        }
    }
    before != kept || agents.len() != kept
}

/// Writes the list. An empty one removes the file.
pub fn note(dir: &Path, agents: &[Agent]) -> std::io::Result<()> {
    note_in(dir, AGENTS, agents)
}

/// Writes the list with this name. An empty one removes the file.
pub fn note_in(dir: &Path, list: &str, agents: &[Agent]) -> std::io::Result<()> {
    if agents.is_empty() {
        return match std::fs::remove_file(file(dir, list)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec(agents).map_err(std::io::Error::other)?;
    let temporary = dir.join(format!("{list}.json.tmp"));
    std::fs::write(&temporary, json)?;
    std::fs::rename(temporary, file(dir, list))
}

/// Seconds in what `ps -o etime=` prints: `[[days-]hours:]minutes:seconds`.
fn elapsed(text: &str) -> Option<u64> {
    let (days, clock) = match text.trim().split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, text.trim()),
    };
    let parts = clock.split(':').map(|part| part.parse::<u64>().ok());
    let seconds = parts.collect::<Option<Vec<u64>>>()?;
    let clock = seconds.iter().fold(0, |total, part| total * 60 + part);
    (2..=3)
        .contains(&seconds.len())
        .then_some(days * 86_400 + clock)
}

/// Whether the agent itself still runs, and not another process that has
/// since been given its number.
fn still_runs(agent: &Agent) -> bool {
    let printed = Command::new("/bin/ps")
        .args(["-o", "etime=", "-p", &agent.group.to_string()])
        .output();
    let text = printed.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    let age = text.ok().as_deref().and_then(elapsed);
    age.is_some_and(|age| now_seconds().saturating_sub(age).abs_diff(agent.began) <= SAME_START)
}

/// The groups on the list with this name that an earlier run of the app
/// left running. The list is forgotten: the caller ends them. Call it only
/// while no other app has the folder.
pub fn left_in(dir: &Path, list: &str) -> Vec<i32> {
    let agents: Vec<Agent> = std::fs::read(file(dir, list))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let left = agents
        .iter()
        .filter(|agent| agent.group > 1 && still_runs(agent))
        .map(|agent| agent.group)
        .collect();
    let _ = note_in(dir, list, &[]);
    left
}

/// Ends the agents an earlier run of the app left, and says how many. Call
/// it only while no other app has the folder.
pub fn end(dir: &Path) -> usize {
    let left = left_in(dir, AGENTS);
    for group in &left {
        runner::stop_group(*group);
    }
    runner::end_groups(&left, Instant::now() + Duration::from_secs(1));
    left.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;

    #[test]
    fn the_next_start_ends_what_was_left_and_nothing_that_took_its_number() {
        let dir = std::env::temp_dir().join(format!("krang-left-{}", std::process::id()));
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = i32::try_from(child.id()).unwrap();
        let mut agents = Vec::new();
        assert!(update(&mut agents, &[group]));
        assert!(!update(&mut agents, &[group]));
        // The same number with another start time is another process.
        let stranger = Agent {
            began: agents[0].began - 600,
            ..agents[0]
        };
        note(&dir, &[stranger]).unwrap();
        assert_eq!(end(&dir), 0);
        assert!(child.try_wait().unwrap().is_none());

        note(&dir, &agents).unwrap();
        let waiting = std::thread::spawn(move || child.wait());
        assert_eq!(end(&dir), 1);
        assert!(!waiting.join().unwrap().unwrap().success());
        assert!(!file(&dir, AGENTS).exists());
        assert!(update(&mut agents, &[]));
        assert_eq!(end(&dir), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_age_ps_prints_is_read() {
        assert_eq!(elapsed("   00:07\n"), Some(7));
        assert_eq!(elapsed("02:03:04"), Some(7384));
        assert_eq!(elapsed("2-01:00:00"), Some(176_400));
        for junk in ["", "7", "a:b", "1:2:3:4"] {
            assert_eq!(elapsed(junk), None, "{junk}");
        }
    }
}
