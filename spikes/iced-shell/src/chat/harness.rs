//! Which agents this machine can run, and where their programs are.
//!
//! A program is looked for in three places, in this order: the agent's
//! `KRANG_*_BIN` variable, the `[agents]` table of `settings.toml` in the
//! state folder, then the path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;

use super::Agent;

pub const SETTINGS_FILE: &str = "settings.toml";

#[derive(Debug, Default, Deserialize)]
struct Settings {
    #[serde(default)]
    agents: BTreeMap<String, String>,
}

/// The programs `settings.toml` names, such as `codex = "~/bin/codex"`
/// under `[agents]`. A name that is no agent is an error, so a typo is not
/// silently ignored.
pub fn configured(text: &str) -> Result<Vec<(Agent, PathBuf)>, String> {
    let settings: Settings = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut programs = Vec::new();
    for (name, program) in settings.agents {
        let agent = Agent::from_name(&name).ok_or_else(|| {
            let known: Vec<&str> = Agent::ALL.iter().map(|agent| agent.name()).collect();
            format!(
                "[agents] has {name}, which is not one of {}",
                known.join(", ")
            )
        })?;
        if !program.trim().is_empty() {
            programs.push((agent, crate::shell::layout::expand_home(program.trim())));
        }
    }
    Ok(programs)
}

/// The programs the person's own settings file names, read once.
fn saved() -> &'static [(Agent, PathBuf)] {
    static SAVED: OnceLock<Vec<(Agent, PathBuf)>> = OnceLock::new();
    SAVED.get_or_init(|| {
        let Some(file) = crate::shell::store::state_dir().map(|dir| dir.join(SETTINGS_FILE)) else {
            return Vec::new();
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            return Vec::new();
        };
        configured(&text).unwrap_or_else(|error| {
            eprintln!("krang-shell: {} was not used: {error}", file.display());
            Vec::new()
        })
    })
}

/// The program for an agent: the override when one is given, or the one
/// the settings name, or the first match on the path.
pub fn locate(
    agent: Agent,
    overridden: Option<PathBuf>,
    configured: &[(Agent, PathBuf)],
    path: &str,
) -> Option<PathBuf> {
    let named = configured
        .iter()
        .find(|(known, _)| *known == agent)
        .map(|(_, program)| program.clone());
    overridden.or(named).or_else(|| {
        path.split(':')
            .map(|dir| Path::new(dir).join(agent.program()))
            .find(|candidate| candidate.is_file())
    })
}

/// The program the app would start for an agent now. Local is this app's
/// own binary unless something else is named.
pub fn program(agent: Agent, path: &str) -> Option<PathBuf> {
    let overridden = std::env::var_os(agent.override_env())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    if agent == Agent::Local && overridden.is_none() {
        return std::env::current_exe().ok();
    }
    locate(agent, overridden, saved(), path)
}

/// The agents whose program exists, in the order the app prefers them.
pub fn available() -> Vec<Agent> {
    let path = super::runner::agent_path(
        dirs::home_dir().as_deref(),
        std::env::var("PATH").ok().as_deref(),
    );
    Agent::ALL
        .into_iter()
        .filter(|agent| program(*agent, &path).is_some_and(|program| program.is_file()))
        .collect()
}

/// What to tell the person when an agent's program is not there.
pub fn missing(agent: Agent) -> String {
    format!(
        "{} is not installed: `{}` was not found. Install it, or name its program under [agents] in {SETTINGS_FILE}.",
        agent.label(),
        agent.program()
    )
}

/// The agent a new chat starts on: the first one installed that has
/// tools, or else Local, which needs only Ollama.
pub fn preferred(available: &[Agent]) -> Agent {
    available
        .iter()
        .copied()
        .find(|agent| agent.has_tools())
        .unwrap_or(Agent::Local)
}

/// The agent after `current` among those installed. With none installed
/// the agent does not change.
pub fn next(current: Agent, available: &[Agent]) -> Agent {
    let at = available.iter().position(|agent| *agent == current);
    match (at, available.first()) {
        (Some(at), _) => available[(at + 1) % available.len()],
        (None, Some(first)) => *first,
        (None, None) => current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_name_programs_and_refuse_an_unknown_agent() {
        let text = "[agents]\ncodex = \"/opt/tools/codex\"\ngemini = \"  \"\n";
        assert_eq!(
            configured(text),
            Ok(vec![(Agent::Codex, PathBuf::from("/opt/tools/codex"))])
        );
        assert_eq!(configured(""), Ok(Vec::new()));
        let wrong = configured("[agents]\ncodeks = \"/x\"\n");
        assert!(wrong.is_err_and(|error| error.contains("codeks")));
        assert!(configured("[agents").is_err());
    }

    #[test]
    fn the_override_beats_the_settings_and_the_settings_beat_the_path() {
        let dir = std::env::temp_dir().join(format!("krang-harness-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("codex"), "");
        let path = dir.to_string_lossy().into_owned();
        let on_path = Some(dir.join("codex"));
        assert_eq!(locate(Agent::Codex, None, &[], &path), on_path);
        assert_eq!(locate(Agent::Gemini, None, &[], &path), None);
        let named = [(Agent::Codex, PathBuf::from("/opt/codex"))];
        assert_eq!(
            locate(Agent::Codex, None, &named, &path),
            Some(PathBuf::from("/opt/codex"))
        );
        assert_eq!(
            locate(Agent::Codex, Some(PathBuf::from("/fake")), &named, &path),
            Some(PathBuf::from("/fake"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_chat_prefers_an_agent_with_tools_and_cycles_only_installed_ones() {
        let installed = [Agent::Codex, Agent::Antigravity, Agent::Local];
        assert_eq!(preferred(&installed), Agent::Codex);
        assert_eq!(preferred(&[Agent::Local]), Agent::Local);
        assert_eq!(preferred(&[]), Agent::Local);
        assert_eq!(next(Agent::Codex, &installed), Agent::Antigravity);
        assert_eq!(next(Agent::Local, &installed), Agent::Codex);
        // A chat saved on an agent that has since been removed moves on.
        assert_eq!(next(Agent::Gemini, &installed), Agent::Codex);
        assert_eq!(next(Agent::Gemini, &[]), Agent::Gemini);
    }
}
