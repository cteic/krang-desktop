//! The plugins each agent CLI has installed, read only through the CLI's
//! own commands, and the commands that switch one off, on, update it or
//! remove it.
//!
//! Every figure is the CLI's own. A CLI that gives none shows "not given".
//! Names and descriptions come from plugin authors, so they are untrusted
//! text: see [`plain`] and [`argument`].

pub mod act;
pub mod parse;
pub mod read;
pub mod rows;
pub mod skill;
pub mod text;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use crate::chat::Agent;

pub use rows::{Row, Sum, rows, sums};
pub use text::{argument, plain, thousands};

/// The agents whose CLI has plugin commands, in the order they are shown.
/// OpenCode is shown with no command to list its plugins.
pub const AGENTS: [Agent; 5] = [
    Agent::Claude,
    Agent::Codex,
    Agent::Antigravity,
    Agent::Qwen,
    Agent::OpenCode,
];

/// The longest name kept, in characters.
pub const NAME_MOST: usize = 80;
/// The longest description kept, in characters.
pub const DESCRIPTION_MOST: usize = 400;

/// What a plugin adds. None is "the CLI does not say".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub skills: Option<Vec<String>>,
    pub commands: Option<Vec<String>>,
    pub agents: Option<Vec<String>>,
    /// The events its hooks run on, such as `PreToolUse`.
    pub hooks: Option<Vec<String>>,
    pub mcp: Option<Vec<String>>,
}

/// One plugin as one agent's CLI listed it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plugin {
    pub agent: Agent,
    /// What the CLI calls it in its own commands, such as `name@market`.
    /// Kept as printed, and only passed on through [`argument`].
    pub id: String,
    /// The name shown, made plain by [`plain`].
    pub name: String,
    pub version: Option<String>,
    /// The marketplace or kind of source the CLI names.
    pub source: Option<String>,
    pub author: Option<String>,
    pub enabled: Option<bool>,
    pub description: Option<String>,
    pub parts: Parts,
    /// Tokens loaded into every session and carried by each turn, by the
    /// CLI's own figure.
    pub always_on: Option<u64>,
    /// The CLI's own cost lines: a part, its always-on and on-use figures,
    /// as printed.
    pub costs: Vec<[String; 3]>,
    /// The tools each skill asks for, by skill.
    pub grants: Vec<(String, Vec<String>)>,
    /// Where the CLI says it is installed.
    pub path: Option<PathBuf>,
}

impl Plugin {
    /// The marketplace in an id such as `name@market`, or the named source.
    pub fn marketplace(&self) -> Option<&str> {
        self.id
            .split_once('@')
            .map(|(_, market)| market)
            .or(self.source.as_deref())
    }

    /// Whether this plugin belongs to the owner's own set: its marketplace
    /// or author is one of `own`, or begins with one and a hyphen.
    pub fn is_own(&self, own: &[String]) -> bool {
        let matches = |text: &str| {
            let text = text.to_lowercase();
            own.iter().map(|own| own.to_lowercase()).any(|own| {
                !own.is_empty()
                    && (text == own
                        || text
                            .strip_prefix(&own)
                            .is_some_and(|rest| rest.starts_with('-')))
            })
        };
        self.marketplace().is_some_and(matches) || self.author.as_deref().is_some_and(matches)
    }

    /// What deserves a look, as facts. It is never a verdict of "safe".
    pub fn flags(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if let Some(hooks) = self.parts.hooks.as_ref().filter(|hooks| !hooks.is_empty()) {
            flags.push(format!(
                "Has hooks that run on {}. A hook runs a program without asking.",
                hooks.join(", ")
            ));
        }
        if let Some(servers) = self.parts.mcp.as_ref().filter(|mcp| !mcp.is_empty()) {
            let counted = match self.agent {
                Agent::Claude => " Claude Code does not count their tools in its token figure.",
                _ => "",
            };
            flags.push(format!(
                "Starts MCP servers: {}. Each is a program that gives the agent tools.{counted}",
                servers.join(", ")
            ));
        }
        for (skill, tools) in &self.grants {
            for tool in tools.iter().filter(|tool| is_broad(tool)) {
                flags.push(format!("Skill {skill} asks for {tool}, with no limit."));
            }
        }
        flags
    }
}

/// A tool grant with no limit on what it may do: a bare `Bash`, a `*`, or
/// a pattern of only `*`.
pub fn is_broad(tool: &str) -> bool {
    let tool = tool.trim();
    if tool == "*" || tool == "Bash" {
        return true;
    }
    tool.split_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .is_some_and(|inside| inside.chars().all(|c| c == '*' || c == ':'))
}

/// The owner's own marketplaces or authors, from `[plugins] own` in
/// `settings.toml`. With none named it is `cteic`.
pub fn own_from(settings: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize, Default)]
    struct Settings {
        #[serde(default)]
        plugins: Section,
    }
    #[derive(serde::Deserialize, Default)]
    struct Section {
        own: Option<Vec<String>>,
    }
    let settings: Settings =
        toml::from_str(settings).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    Ok(settings
        .plugins
        .own
        .unwrap_or_else(|| vec![String::from("cteic")]))
}

/// [`own_from`] for the settings file in the state folder.
pub fn own() -> (Vec<String>, Option<String>) {
    let text = crate::shell::store::state_dir()
        .map(|dir| dir.join(crate::chat::harness::SETTINGS_FILE))
        .and_then(|file| std::fs::read_to_string(file).ok())
        .unwrap_or_default();
    match own_from(&text) {
        Ok(own) => (own, None),
        Err(refused) => (vec![String::from("cteic")], Some(refused)),
    }
}
