//! Runs the CLIs: each read and each action is a child process with a time
//! limit, started away from the window's thread by the caller.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::act::Planned;
use super::{Plugin, parse, plain};
use crate::chat::Agent;

/// How long a list command may take.
pub const LIST_LIMIT: Duration = Duration::from_secs(20);
/// How long Claude Code's details of one plugin may take.
pub const DETAIL_LIMIT: Duration = Duration::from_secs(15);
/// How long an action may take: an update may fetch from the network.
pub const ACT_LIMIT: Duration = Duration::from_secs(120);
/// The most a CLI's output is shown, in characters.
const SAID_MOST: usize = 2000;
/// The most of a stream kept, in bytes.
const KEPT_MOST: u64 = 4 << 20;

/// What a program printed, and whether it ended well.
#[derive(Debug, Clone, Default)]
pub struct Printed {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

impl Printed {
    /// What it said, error output first, made plain line by line.
    pub fn said(&self) -> String {
        let lines = self.err.lines().chain(self.out.lines());
        let lines: Vec<String> = lines
            .map(|line| plain(line, SAID_MOST))
            .filter(|line| !line.is_empty())
            .collect();
        plain_lines(&lines.join("\n"))
    }
}

fn plain_lines(text: &str) -> String {
    match text.char_indices().nth(SAID_MOST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

/// Runs a program with no input and waits no longer than `limit`, then
/// stops it. An error is a program that did not start or did not end.
pub fn run(program: &Path, args: &[String], limit: Duration) -> Result<Printed, String> {
    let home = dirs::home_dir();
    let path =
        crate::chat::runner::agent_path(home.as_deref(), std::env::var("PATH").ok().as_deref());
    let shown = format!("{} {}", program.display(), args.join(" "));
    let mut child = Command::new(program)
        .args(args)
        .env("PATH", path)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{shown} did not start: {error}"))?;
    let take = |stream: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(stream) = stream {
                let _ = stream.take(KEPT_MOST).read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = take(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let err = take(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{shown} did not answer in {} s", limit.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => return Err(format!("{shown}: {error}")),
        }
    };
    Ok(Printed {
        ok: status.success(),
        out: out.join().unwrap_or_default(),
        err: err.join().unwrap_or_default(),
    })
}

/// How reading one agent went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Read,
    NotInstalled,
    /// The CLI has no command that lists its plugins.
    NoListCommand,
    /// What the CLI said when it failed, or why it did not answer.
    Failed(String),
}

/// One agent's plugins, as its CLI listed them now.
#[derive(Debug, Clone)]
pub struct AgentRead {
    pub agent: Agent,
    pub status: Status,
    pub plugins: Vec<Plugin>,
    /// What could not be read about single plugins.
    pub notes: Vec<String>,
}

fn program(agent: Agent) -> Option<PathBuf> {
    let home = dirs::home_dir();
    let path =
        crate::chat::runner::agent_path(home.as_deref(), std::env::var("PATH").ok().as_deref());
    crate::chat::harness::program(agent, &path).filter(|program| program.is_file())
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| word.to_string()).collect()
}

/// Lists one agent's plugins through its CLI. This blocks for up to the
/// time limits, so call it away from the window's thread.
pub fn read_agent(agent: Agent) -> AgentRead {
    let mut read = AgentRead {
        agent,
        status: Status::Read,
        plugins: Vec::new(),
        notes: Vec::new(),
    };
    let list: &[&str] = match agent {
        Agent::Claude | Agent::Codex => &["plugin", "list", "--json"],
        Agent::Antigravity => &["plugin", "list", "--json"],
        Agent::Qwen => &["extensions", "list"],
        _ => {
            read.status = Status::NoListCommand;
            return read;
        }
    };
    let Some(program) = program(agent) else {
        read.status = Status::NotInstalled;
        return read;
    };
    let printed = match run(&program, &words(list), LIST_LIMIT) {
        Ok(printed) if printed.ok => printed,
        Ok(printed) => {
            read.status = Status::Failed(printed.said());
            return read;
        }
        Err(error) => {
            read.status = Status::Failed(plain(&error, SAID_MOST));
            return read;
        }
    };
    let parsed = match agent {
        Agent::Claude => parse::claude_list(&printed.out),
        Agent::Codex => parse::codex_list(&printed.out),
        Agent::Antigravity => parse::agy_list(&printed.out),
        _ => Ok(parse::qwen_list(&printed.out)),
    };
    read.plugins = match parsed {
        Ok(plugins) => plugins,
        Err(error) => {
            read.status = Status::Failed(error);
            return read;
        }
    };
    if agent == Agent::Claude {
        read.notes = details(&program, &mut read.plugins);
    }
    for plugin in &mut read.plugins {
        if let Some(path) = &plugin.path {
            plugin.grants = super::skill::grants(path);
        }
    }
    read
}

/// Asks Claude Code for each plugin's details, four at a time. Gives what
/// could not be read.
fn details(program: &Path, plugins: &mut [Plugin]) -> Vec<String> {
    let mut notes = Vec::new();
    for group in plugins.chunks_mut(4) {
        let answers: Vec<Result<Printed, String>> = thread::scope(|scope| {
            let asked: Vec<_> = group
                .iter()
                .map(|plugin| {
                    let args = super::argument(&plugin.id)
                        .map(|id| words(&["plugin", "details", "--", id]));
                    scope.spawn(move || run(program, &args?, DETAIL_LIMIT))
                })
                .collect();
            asked
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err(String::from("stopped")))
                })
                .collect()
        });
        for (plugin, answer) in group.iter_mut().zip(answers) {
            let read = answer.and_then(|printed| match printed.ok {
                true => parse::claude_details(&printed.out, plugin),
                false => Err(printed.said()),
            });
            if let Err(error) = read {
                notes.push(format!(
                    "Details of {}: {}",
                    plugin.name,
                    plain(&error, 300)
                ));
            }
        }
    }
    notes
}

/// Runs a command the person said yes to. Gives what the CLI printed, or
/// what it said when it failed.
pub fn act(planned: &Planned) -> Result<String, String> {
    let program =
        program(planned.agent).ok_or_else(|| crate::chat::harness::missing(planned.agent))?;
    let printed = run(&program, &planned.args, ACT_LIMIT)?;
    match printed.ok {
        true => Ok(printed.said()),
        false if printed.said().is_empty() => Err(String::from("The CLI failed and said nothing.")),
        false => Err(printed.said()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str, limit: Duration) -> Result<Printed, String> {
        let args = vec![String::from("-c"), script.to_string()];
        run(Path::new("/bin/sh"), &args, limit)
    }

    #[test]
    fn a_failed_command_shows_what_it_said_plainly() {
        let printed = sh(
            "echo 'it printed'; printf 'refused\\342\\200\\213\\n' >&2; exit 3",
            ACT_LIMIT,
        )
        .unwrap();
        assert!(!printed.ok);
        assert_eq!(printed.said(), "refused[U+200B]\nit printed");
    }

    #[test]
    fn a_slow_command_is_stopped_at_its_limit() {
        let started = Instant::now();
        let said = sh("sleep 10", Duration::from_millis(300)).unwrap_err();
        assert!(said.contains("did not answer"), "{said}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
