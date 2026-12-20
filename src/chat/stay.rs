//! What makes sure a chat held to this Mac talks to a model on this Mac.
//!
//! An address on this machine is not enough. Ollama offers hosted models
//! beside its local ones, and passes what it is sent on to their host. So a
//! model counts as local only when three things hold: Ollama's address is on
//! this machine, the model's tag is not one of Ollama's cloud names, and
//! Ollama's own list names no remote host for it. Anything that cannot be
//! read is a no.
//!
//! The tag and the address are checked when a model is picked. The list is
//! asked for at each send, by this program started with [`GUARD_FLAG`] in
//! the agent's place: it asks Ollama, then becomes the agent. So the window
//! never waits, and nothing is sent before the answer.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::harness::{Endpoints, is_loopback};
use super::local::{self, Host, Installed};
use super::{Agent, qwen};

/// The flag that starts the check instead of the window. After it come the
/// agent's name, the model asked for or an empty word, and the command.
pub const GUARD_FLAG: &str = "--on-this-mac";

/// How long Ollama has to give its list before a message.
const LIST_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether a tag is one of Ollama's hosted models by its name, such as
/// `gpt-oss:120b-cloud` or `glm-4.6:cloud`.
pub fn cloud_tag(tag: &str) -> bool {
    let tag = tag.trim().to_ascii_lowercase();
    tag.ends_with("-cloud") || tag.ends_with(":cloud") || tag == "cloud"
}

/// Why a model may not be used by a chat that stays on this Mac, going by
/// its name alone.
pub fn named_hosted(tag: &str) -> Option<String> {
    cloud_tag(tag).then(|| format!("{tag} is one of Ollama's cloud models."))
}

/// Why Ollama's list does not show `tag` to be a model on this Mac.
pub fn not_shown_local(tag: &str, installed: &[Installed]) -> Option<String> {
    // Ollama reads a name with no tag as `latest`.
    let whole = |tag: &str| match tag.rsplit('/').next().unwrap_or(tag).contains(':') {
        true => tag.to_ascii_lowercase(),
        false => format!("{}:latest", tag.to_ascii_lowercase()),
    };
    match installed
        .iter()
        .find(|known| whole(&known.tag) == whole(tag))
    {
        None => Some(format!(
            "Ollama does not list {tag}, so nothing shows that it runs on this Mac."
        )),
        Some(Installed {
            remote: Some(remote),
            ..
        }) => Some(format!("Ollama passes {tag} on to {remote}.")),
        Some(_) => None,
    }
}

/// Each model an agent may call, with the address it is called at.
fn calls(agent: Agent, model: Option<&str>, endpoints: &Endpoints) -> Vec<(String, String)> {
    let ollama = qwen::base_url_for(endpoints.ollama_host.as_deref());
    let json = |text: &Option<String>| {
        let text = text.as_deref().unwrap_or_default();
        serde_json::from_str::<Value>(text).unwrap_or(Value::Null)
    };
    match agent {
        Agent::Local => {
            let model = model.map_or_else(local::configured_model, String::from);
            vec![(ollama, model)]
        }
        Agent::Qwen => {
            // An entry in its settings with the model's id gives the address.
            let settings = json(&endpoints.qwen_settings);
            let providers = settings.get("modelProviders").and_then(Value::as_object);
            let entries = providers
                .into_iter()
                .flat_map(|providers| providers.values())
                .filter_map(Value::as_array)
                .flatten()
                .filter(|entry| {
                    entry.get("id").and_then(Value::as_str) == Some(&endpoints.qwen_model)
                });
            let named = entries.filter_map(|entry| entry.get("baseUrl")?.as_str());
            let mut calls: Vec<(String, String)> = named
                .map(|url| (String::from(url), endpoints.qwen_model.clone()))
                .collect();
            if calls.is_empty() {
                calls.push((ollama, endpoints.qwen_model.clone()));
            }
            calls
        }
        Agent::OpenCode => {
            let config = json(&endpoints.opencode_config);
            let mut models = opencode_models(&config);
            models.extend(model.map(String::from));
            let call = |named: String| {
                let (provider, model) = named.split_once('/').unwrap_or(("", &named));
                let provider = config.get("provider").and_then(|all| all.get(provider));
                let at = |path: &str| provider?.pointer(path)?.as_str().map(String::from);
                let url = at("/options/baseURL").unwrap_or_default();
                // A model may have a short name that stands for a tag.
                let alias = provider
                    .and_then(|provider| provider.get("models")?.get(model)?.get("id")?.as_str());
                (url, String::from(alias.unwrap_or(model)))
            };
            models.into_iter().map(call).collect()
        }
        _ => Vec::new(),
    }
}

/// Every model OpenCode's config names: the default, the small one and the
/// one any of its agents or commands asks for.
fn opencode_models(config: &Value) -> Vec<String> {
    match config {
        Value::Object(fields) => fields
            .iter()
            .flat_map(|(key, value)| match value {
                Value::String(model) if key == "model" || key == "small_model" => {
                    vec![model.clone()]
                }
                other => opencode_models(other),
            })
            .collect(),
        Value::Array(items) => items.iter().flat_map(opencode_models).collect(),
        _ => Vec::new(),
    }
}

/// Why an agent on `model` may not take a message from a chat that stays on
/// this Mac, from its settings and the model's name. It asks nothing over
/// the network, so the window can call it. None still needs [`GUARD_FLAG`].
pub fn refusal(agent: Agent, model: Option<&str>, endpoints: &Endpoints) -> Option<String> {
    if !super::harness::runs_here(agent, endpoints) {
        return Some(match agent {
            Agent::Local | Agent::Qwen | Agent::OpenCode => format!(
                "{}'s settings send it to another machine, or could not be read.",
                agent.label()
            ),
            _ => format!("{} is not a model on this Mac.", agent.label()),
        });
    }
    let calls = calls(agent, model, endpoints);
    calls
        .iter()
        .find_map(|(url, model)| match is_loopback(url) {
            true => named_hosted(model),
            false => Some(format!("{model} is not at an address on this Mac.")),
        })
}

/// Why an agent is not offered to a chat that stays on this Mac. The Local
/// agent's model is picked apart from it, so only its address counts here.
pub fn not_offered(agent: Agent, endpoints: &Endpoints) -> Option<String> {
    let here = super::harness::runs_here(agent, endpoints);
    match agent {
        Agent::Local if here => None,
        _ => refusal(agent, None, endpoints),
    }
}

/// A file or folder with settings of its own for the agent, in the chat's
/// folder or one above it in the same repository. Those settings join the
/// person's, and this app does not read them, so they are a no.
fn own_settings(agent: Agent, folder: &Path, home: Option<&Path>) -> Option<String> {
    let names: &[&str] = match agent {
        Agent::Qwen => &[".qwen/settings.json"],
        Agent::OpenCode => &["opencode.json", "opencode.jsonc", ".opencode"],
        _ => return None,
    };
    for folder in folder.ancestors().filter(|folder| Some(*folder) != home) {
        if let Some(name) = names.iter().find(|name| folder.join(name).exists()) {
            return Some(format!(
                "This project has its own {name}, which may name another model."
            ));
        }
        if folder.join(".git").exists() {
            return None;
        }
    }
    None
}

/// What the settings say against a turn in `folder`, with nothing asked
/// over the network.
pub fn refusal_in(
    agent: Agent,
    model: Option<&str>,
    endpoints: &Endpoints,
    folder: &Path,
) -> Option<String> {
    if let Some(why) = refusal(agent, model, endpoints) {
        return Some(why);
    }
    if agent == Agent::OpenCode
        && let Some(name) = [
            "OPENCODE_CONFIG",
            "OPENCODE_CONFIG_DIR",
            "OPENCODE_CONFIG_CONTENT",
        ]
        .into_iter()
        .find(|name| std::env::var_os(name).is_some())
    {
        return Some(format!("{name} is set, and it may name another model."));
    }
    own_settings(agent, folder, dirs::home_dir().as_deref())
}

/// The whole check, as it is made just before a message goes.
fn check(agent: Agent, model: Option<&str>, endpoints: &Endpoints) -> Option<String> {
    let folder = std::env::current_dir().unwrap_or_default();
    if let Some(why) = refusal_in(agent, model, endpoints, &folder) {
        return Some(why);
    }
    for (url, model) in calls(agent, model, endpoints) {
        let listed = Host::parse(Some(&url))
            .and_then(|host| local::installed_models_within(&host, LIST_TIMEOUT));
        let why = match listed {
            Ok(installed) => not_shown_local(&model, &installed),
            Err(error) => Some(error),
        };
        if why.is_some() {
            return why;
        }
    }
    None
}

/// Runs `<agent> <model> <program> [args]` once the model is shown to be on
/// this Mac. The check becomes the agent, so the process id, its group and
/// what is typed to it stay the same. Comes back only with a refusal.
pub fn run_guard(args: &[String]) -> i32 {
    let [agent, model, program, args @ ..] = args else {
        eprintln!("{GUARD_FLAG} takes <agent> <model> <program> [args]");
        return 2;
    };
    let Some(agent) = Agent::from_name(agent) else {
        eprintln!("{GUARD_FLAG}: no agent is called {agent}");
        return 2;
    };
    let model = Some(model.as_str()).filter(|model| !model.is_empty());
    if let Some(why) = check(agent, model, &Endpoints::read()) {
        eprintln!("This chat stays on models on this Mac. {why} Nothing was sent.");
        return 1;
    }
    let error = std::process::Command::new(program).args(args).exec();
    eprintln!("start {program}: {error}");
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoints(host: Option<&str>, qwen: &str, opencode: Option<&str>) -> Endpoints {
        Endpoints {
            ollama_host: host.map(String::from),
            local_overridden: false,
            qwen_model: String::from(qwen),
            qwen_settings: None,
            opencode_config: opencode.map(String::from),
        }
    }

    #[test]
    fn a_cloud_name_is_hosted_and_a_name_that_only_mentions_one_is_not() {
        for tag in ["gpt-oss:120b-cloud", "glm-4.6:cloud", " Kimi-K2:1T-Cloud "] {
            assert!(cloud_tag(tag), "{tag}");
        }
        for tag in ["qwen3.5:9b-q8_0", "cloudy:7b", "cloud-helper:latest", ""] {
            assert!(!cloud_tag(tag), "{tag}");
        }
    }

    #[test]
    fn only_a_listed_model_with_no_remote_host_is_local() {
        let body = r#"{"models":[{"name":"small:latest"},
            {"name":"mine:1b","remote_model":"gpt-oss:120b","remote_host":"https://ollama.com:443"},
            {"name":"half:1b","remote_model":"gpt-oss:120b"}]}"#;
        let installed = local::read_tags(body).unwrap();
        assert_eq!(not_shown_local("small", &installed), None);
        assert_eq!(not_shown_local("small:latest", &installed), None);
        // A model made from a hosted one has a plain name.
        let passed_on = not_shown_local("mine:1b", &installed).unwrap();
        assert!(passed_on.contains("https://ollama.com:443"), "{passed_on}");
        assert!(not_shown_local("half:1b", &installed).is_some());
        assert!(not_shown_local("small:7b", &installed).is_some());
        assert!(not_shown_local("small", &[]).is_some());
    }

    #[test]
    fn the_settings_and_the_name_refuse_before_anything_is_asked() {
        let here = endpoints(None, "demo-coder:7b", None);
        assert_eq!(refusal(Agent::Local, Some("small:1b"), &here), None);
        assert_eq!(refusal(Agent::Qwen, None, &here), None);
        assert!(refusal(Agent::Local, Some("gpt-oss:20b-cloud"), &here).is_some());
        assert!(refusal(Agent::Claude, None, &here).is_some());
        let away = endpoints(Some("models.example.com:11434"), "demo-coder:7b", None);
        for agent in [Agent::Local, Agent::Qwen] {
            assert!(refusal(agent, Some("small:1b"), &away).is_some());
            assert!(not_offered(agent, &away).is_some());
        }
        let cloud = endpoints(None, "qwen3-coder:480b-cloud", None);
        assert!(not_offered(Agent::Qwen, &cloud).is_some());
    }

    #[test]
    fn every_model_opencode_may_call_is_checked() {
        let config = |small: &str, agents: &str| {
            format!(
                r#"{{"model":"ollama/big","small_model":"ollama/{small}",
                "enabled_providers":["ollama"],"agent":{{{agents}}},
                "provider":{{"ollama":{{"options":{{"baseURL":"http://127.0.0.1:11434/v1"}},
                "models":{{"big":{{"id":"big:30b"}}}}}}}}}}"#
            )
        };
        let refused =
            |text: &str, model| refusal(Agent::OpenCode, model, &endpoints(None, "", Some(text)));
        let plain = config("s:1b", "");
        assert_eq!(refused(&plain, None), None);
        let called = calls(Agent::OpenCode, None, &endpoints(None, "", Some(&plain)));
        let models: Vec<&str> = called.iter().map(|(_, model)| model.as_str()).collect();
        assert_eq!(models, ["big:30b", "s:1b"]);
        assert!(refused(&config("s:1b-cloud", ""), None).is_some());
        assert!(
            refused(
                &config("s:1b", r#""plan":{"model":"ollama/x:cloud"}"#),
                None
            )
            .is_some()
        );
        assert!(refused(&plain, Some("ollama/gpt-oss:120b-cloud")).is_some());
        assert!(refused(&plain, Some("hosted/thing")).is_some());
    }
}
