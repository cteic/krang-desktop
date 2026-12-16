//! DeepSeek's hosted models, through OpenCode's own `deepseek` provider.
//!
//! DeepSeek has no CLI of its own. OpenCode 1.19.6 ships a `deepseek`
//! provider that reads `DEEPSEEK_API_KEY` and calls `https://api.deepseek.com`.
//! The app starts `opencode run` with that key in the run's environment and
//! an inline config in `OPENCODE_CONFIG_CONTENT` that enables only that
//! provider, so the person's own OpenCode config, which may point at local
//! models, is never written to. Tried on 16 December 2026 with a made-up
//! key and `opencode models`, which lists models and sends no prompt.

use super::{RunRequest, opencode};

/// The models `opencode models deepseek` listed on 16 December 2026, in
/// OpenCode's `provider/model` form. `KRANG_DEEPSEEK_MODELS` replaces them.
pub const MODELS: [&str; 2] = ["deepseek/deepseek-flash", "deepseek/deepseek-v4-pro"];

/// What the agent picker and Settings say about where chats go.
pub const CAUTION: &str = "Sends your chat to DeepSeek's servers, a hosted service in China. Never used for a local-only chat or a sensitive issue.";

/// The model a run asks for: the one chosen, else the first listed. A name
/// without a provider is taken as a DeepSeek model, so a run never falls
/// back to the default model of the person's own OpenCode config.
pub fn model(request: &RunRequest) -> String {
    let chosen = request
        .model
        .clone()
        .or_else(|| super::Agent::DeepSeek.models().into_iter().next())
        .unwrap_or_else(|| String::from(MODELS[0]));
    match chosen.strip_prefix("deepseek/") {
        Some(_) => chosen,
        None => format!("deepseek/{}", chosen.rsplit('/').next().unwrap_or(&chosen)),
    }
}

pub fn args(request: &RunRequest) -> Vec<String> {
    let request = RunRequest {
        model: Some(model(request)),
        ..request.clone()
    };
    opencode::args(&request)
}

/// The inline config for one run. It holds no key.
pub fn env(request: &RunRequest) -> Vec<(String, String)> {
    let model = model(request);
    let config = serde_json::json!({
        "enabled_providers": ["deepseek"],
        "model": model,
        "small_model": model,
    });
    vec![(String::from("OPENCODE_CONFIG_CONTENT"), config.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::{Agent, Mode, harness, stay};

    fn request(model: Option<&str>) -> RunRequest {
        RunRequest {
            mode: Mode::Edit,
            directory: None,
            session_id: None,
            trusted: true,
            kd: None,
            model: model.map(String::from),
        }
    }

    #[test]
    fn a_run_always_names_a_deepseek_model() {
        let at = |args: Vec<String>| {
            let at = args.iter().position(|arg| arg == "--model");
            at.and_then(|at| args.get(at + 1)).cloned()
        };
        assert_eq!(
            at(args(&request(Some("deepseek/deepseek-v4-pro")))).as_deref(),
            Some("deepseek/deepseek-v4-pro")
        );
        assert_eq!(
            at(args(&request(Some("deepseek-flash")))).as_deref(),
            Some("deepseek/deepseek-flash")
        );
        // A model of another provider is never passed on.
        assert_eq!(
            at(args(&request(Some("ollama/small")))).as_deref(),
            Some("deepseek/small")
        );
        assert!(at(args(&request(None))).is_some_and(|model| model.starts_with("deepseek/")));
        assert_eq!(args(&request(None))[0], "run");
    }

    #[test]
    fn the_inline_config_enables_only_deepseek_and_holds_no_key() {
        let env = env(&request(Some("deepseek/deepseek-flash")));
        assert_eq!(env.len(), 1);
        assert_eq!(env[0].0, "OPENCODE_CONFIG_CONTENT");
        let config: serde_json::Value = serde_json::from_str(&env[0].1).unwrap();
        assert_eq!(config["enabled_providers"], serde_json::json!(["deepseek"]));
        assert_eq!(config["small_model"], "deepseek/deepseek-flash");
        assert!(!env[0].1.to_ascii_lowercase().contains("key"));
    }

    #[test]
    fn deepseek_is_hosted_everywhere_the_app_decides() {
        // The same program as OpenCode, never taken for it.
        let local = r#"{"model":"ollama/m","enabled_providers":["ollama"],
            "provider":{"ollama":{"options":{"baseURL":"http://127.0.0.1:11434/v1"}}}}"#;
        let endpoints = harness::Endpoints {
            opencode_config: Some(String::from(local)),
            ..harness::Endpoints::default()
        };
        assert!(harness::runs_here(Agent::OpenCode, &endpoints));
        assert!(!harness::runs_here(Agent::DeepSeek, &endpoints));
        assert!(!Agent::DeepSeek.runs_locally());
        // A local-only chat refuses it before anything starts.
        assert!(stay::refusal(Agent::DeepSeek, None, &endpoints).is_some());
        assert!(stay::not_offered(Agent::DeepSeek, &endpoints).is_some());
        assert!(
            Agent::DeepSeek
                .caution()
                .is_some_and(|why| why.contains("China"))
        );
    }
}
