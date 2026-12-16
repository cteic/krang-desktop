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

/// What decides where an agent's model runs: the variables and settings
/// files that name its endpoint. Tests fill this in by hand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoints {
    /// `OLLAMA_HOST`. Qwen Code is started with a base URL built from it.
    pub ollama_host: Option<String>,
    pub local_program_overridden: bool,
    /// The model Qwen Code is started with.
    pub qwen_model: String,
    /// The text of `~/.qwen/settings.json`, when there is one.
    pub qwen_settings: Option<String>,
    /// The text of OpenCode's global `opencode.json`, when there is one
    /// and no other global config file sits beside it.
    pub opencode_config: Option<String>,
}

impl Endpoints {
    /// Reads the variables and the two settings files as they are now.
    pub fn read() -> Self {
        let home = dirs::home_dir();
        let text = |file: Option<PathBuf>| file.and_then(|file| std::fs::read_to_string(file).ok());
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".config")))
            .map(|dir| dir.join("opencode"));
        // OpenCode merges these two into `opencode.json`. This reads only
        // the one, so with either present the answer is not known.
        let merged = config.as_ref().is_some_and(|dir| {
            ["config.json", "opencode.jsonc"]
                .iter()
                .any(|name| dir.join(name).exists())
        });
        Self {
            ollama_host: std::env::var(super::local::ENV_HOST).ok(),
            local_program_overridden: std::env::var_os(Agent::Local.override_env())
                .is_some_and(|program| !program.is_empty()),
            qwen_model: super::qwen::model(),
            qwen_settings: text(home.map(|home| home.join(".qwen/settings.json"))),
            opencode_config: text(config.map(|dir| dir.join("opencode.json"))).filter(|_| !merged),
        }
    }
}

/// Whether a URL names this machine: `localhost`, `127.x.x.x` or `::1`.
pub fn is_loopback(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None if host.matches(':').count() > 1 => host,
        None => host.split(':').next().unwrap_or_default(),
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// Qwen Code is started with `--openai-base-url` on Ollama. Its settings
/// can still send the model elsewhere: a `modelProviders` entry with the
/// model's id outranks the flag. So every such entry must be on this
/// machine too. Settings that do not parse give no answer, which is a no.
fn qwen_runs_here(endpoints: &Endpoints) -> bool {
    let flag = super::qwen::base_url_for(endpoints.ollama_host.as_deref());
    if !is_loopback(&flag) {
        return false;
    }
    let Some(text) = &endpoints.qwen_settings else {
        return true;
    };
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let providers = settings
        .get("modelProviders")
        .and_then(serde_json::Value::as_object);
    providers
        .into_iter()
        .flat_map(|providers| providers.values())
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter(|entry| {
            entry.get("id").and_then(serde_json::Value::as_str) == Some(&endpoints.qwen_model)
        })
        .all(|entry| {
            entry
                .get("baseUrl")
                .and_then(serde_json::Value::as_str)
                .is_some_and(is_loopback)
        })
}

/// OpenCode takes its providers from its config. It runs here only when
/// `enabled_providers` lists the providers it may use, each of those has
/// a `baseURL` on this machine, the default model and the small model
/// belong to one of them, and sessions are not shared automatically.
fn opencode_runs_here(endpoints: &Endpoints) -> bool {
    let Some(config) = endpoints
        .opencode_config
        .as_deref()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
    else {
        return false;
    };
    let enabled: Vec<&str> = config
        .get("enabled_providers")
        .and_then(serde_json::Value::as_array)
        .map(|ids| ids.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    let local = |id: &&str| {
        config
            .pointer(&format!(
                "/provider/{}/options/baseURL",
                id.replace('~', "~0").replace('/', "~1")
            ))
            .and_then(serde_json::Value::as_str)
            .is_some_and(is_loopback)
    };
    let enabled_model = |key: &str, needed: bool| match config.get(key) {
        None => !needed,
        Some(model) => model
            .as_str()
            .and_then(|model| model.split_once('/'))
            .is_some_and(|(provider, _)| enabled.contains(&provider)),
    };
    !enabled.is_empty()
        && enabled.iter().all(local)
        && enabled_model("model", true)
        && enabled_model("small_model", false)
        && config.get("share").and_then(serde_json::Value::as_str) != Some("auto")
}

/// Whether the agent's model endpoint is on this machine, so nothing it
/// is given leaves it. A hosted agent never is. An agent whose endpoint
/// cannot be read is treated as hosted.
pub fn runs_here(agent: Agent, endpoints: &Endpoints) -> bool {
    match agent {
        Agent::Local => {
            !endpoints.local_program_overridden
                && super::local::Host::parse(endpoints.ollama_host.as_deref())
                    .ok()
                    .and_then(|host| host.host.parse::<std::net::IpAddr>().ok())
                    .is_some_and(|address| address.is_loopback())
        }
        Agent::Qwen => qwen_runs_here(endpoints),
        Agent::OpenCode => opencode_runs_here(endpoints),
        Agent::Claude | Agent::Codex | Agent::Gemini | Agent::Antigravity => false,
    }
}

/// [`runs_here`] for the settings on this machine now. It reads two small
/// files each time, so a change to them counts at once.
pub fn runs_on_this_machine(agent: Agent) -> bool {
    runs_here(agent, &Endpoints::read())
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

    fn endpoints(qwen: Option<&str>, opencode: Option<&str>) -> Endpoints {
        Endpoints {
            ollama_host: None,
            local_program_overridden: false,
            qwen_model: String::from("demo-coder:7b"),
            qwen_settings: qwen.map(String::from),
            opencode_config: opencode.map(String::from),
        }
    }

    #[test]
    fn a_url_is_on_this_machine_only_by_its_host() {
        for local in [
            "http://127.0.0.1:11434/v1",
            "http://localhost:11434",
            "LOCALHOST",
            "http://[::1]:11434/v1",
            "::1",
            "127.0.0.2:80",
            "http://user:secret@127.0.0.1/v1",
        ] {
            assert!(is_loopback(local), "{local}");
        }
        for remote in [
            "https://api.example.com/v1",
            "http://localhost.example.com/v1",
            "http://127.0.0.1.example.com",
            "http://example.com/?next=http://127.0.0.1",
            "http://127.0.0.1@example.com/v1",
            "http://192.168.1.20:11434",
            "",
        ] {
            assert!(!is_loopback(remote), "{remote}");
        }
    }

    #[test]
    fn the_local_helper_runs_here_and_a_hosted_agent_never_does() {
        let local = r#"{"model":"ollama/m","enabled_providers":["ollama"],
            "provider":{"ollama":{"options":{"baseURL":"http://127.0.0.1:11434/v1"}}}}"#;
        let all_local = endpoints(Some("{}"), Some(local));
        assert!(runs_here(Agent::Local, &Endpoints::default()));
        for hosted in [
            Agent::Claude,
            Agent::Codex,
            Agent::Gemini,
            Agent::Antigravity,
        ] {
            assert!(!runs_here(hosted, &all_local), "{hosted:?}");
        }
        assert!(runs_here(Agent::Qwen, &all_local));
        assert!(runs_here(Agent::OpenCode, &all_local));
    }

    #[test]
    fn local_helper_requires_a_builtin_program_and_literal_loopback_endpoint() {
        for (host, expected) in [
            (None, true),
            (Some("127.0.0.1:11434"), true),
            (Some("http://[::1]:11434"), true),
            (Some("http://models.example.com:11434"), false),
            (Some("http://127.0.0.1:invalid"), false),
            (Some("http://localhost:11434"), false),
        ] {
            let config = Endpoints {
                ollama_host: host.map(String::from),
                ..Endpoints::default()
            };
            assert_eq!(runs_here(Agent::Local, &config), expected);
        }
        let custom = Endpoints {
            local_program_overridden: true,
            ..Endpoints::default()
        };
        assert!(!runs_here(Agent::Local, &custom));
    }

    #[test]
    fn qwen_code_runs_here_unless_the_host_or_its_settings_point_away() {
        // No settings file: the base URL the app passes decides.
        assert!(runs_here(Agent::Qwen, &endpoints(None, None)));
        let away = Endpoints {
            ollama_host: Some(String::from("http://models.example.com:11434")),
            ..endpoints(None, None)
        };
        assert!(!runs_here(Agent::Qwen, &away));
        let entry = |id: &str, url: &str| {
            format!(r#"{{"modelProviders":{{"openai":[{{"id":"{id}","baseUrl":"{url}"}}]}}}}"#)
        };
        let here = entry("demo-coder:7b", "http://localhost:11434/v1");
        assert!(runs_here(Agent::Qwen, &endpoints(Some(&here), None)));
        // An entry for the model outranks the flag, so a hosted one is a no.
        let hosted = entry("demo-coder:7b", "https://api.example.com/v1");
        assert!(!runs_here(Agent::Qwen, &endpoints(Some(&hosted), None)));
        // An entry for some other model is never used for this one.
        let other = entry("big-hosted", "https://api.example.com/v1");
        assert!(runs_here(Agent::Qwen, &endpoints(Some(&other), None)));
        let no_url = r#"{"modelProviders":{"openai":[{"id":"demo-coder:7b"}]}}"#;
        assert!(!runs_here(Agent::Qwen, &endpoints(Some(no_url), None)));
        assert!(!runs_here(
            Agent::Qwen,
            &endpoints(Some("{ not json"), None)
        ));
    }

    #[test]
    fn opencode_runs_here_only_when_every_enabled_provider_is_local() {
        let config = |enabled: &str, url: &str, rest: &str| {
            format!(
                r#"{{"model":"ollama/m","enabled_providers":{enabled},
                "provider":{{"ollama":{{"options":{{"baseURL":"{url}"}}}}}}{rest}}}"#
            )
        };
        let here = "http://127.0.0.1:11434/v1";
        let runs = |text: &str| runs_here(Agent::OpenCode, &endpoints(None, Some(text)));
        assert!(runs(&config(r#"["ollama"]"#, here, "")));
        assert!(runs(&config(
            r#"["ollama"]"#,
            here,
            r#","small_model":"ollama/s""#
        )));
        // Unknown is a no: no config, one that does not parse, or one that
        // leaves every built-in hosted provider enabled.
        assert!(!runs_here(Agent::OpenCode, &endpoints(None, None)));
        assert!(!runs("// a comment\n{}"));
        assert!(!runs(r#"{"model":"ollama/m"}"#));
        assert!(!runs(&config("[]", here, "")));
        assert!(!runs(&config(
            r#"["ollama"]"#,
            "https://api.example.com/v1",
            ""
        )));
        assert!(!runs(&config(r#"["ollama","hosted"]"#, here, "")));
        assert!(!runs(&config(
            r#"["ollama"]"#,
            here,
            r#","small_model":"hosted/s""#
        )));
        assert!(!runs(&config(r#"["ollama"]"#, here, r#","share":"auto""#)));
        let elsewhere = config(r#"["ollama"]"#, here, "").replace("ollama/m", "hosted/m");
        assert!(!runs(&elsewhere));
    }
}
