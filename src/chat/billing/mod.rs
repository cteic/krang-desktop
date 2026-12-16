//! Who pays for an agent's turns: the person's own login, or an API key.
//!
//! The login is the default for every agent. In that mode the agent starts
//! without any variable that would switch it to paid API billing, so a key
//! exported for other work never bills a chat without the person knowing.
//! In key mode the key saved in the Keychain goes into that agent's own
//! environment for that run, and nowhere else. See `docs/billing.md`.

use std::borrow::Cow;
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::Agent;

mod secret;
mod source;

pub use secret::{HIDDEN, Secret, scrub};
pub use source::{KEY_SOURCES, Verdict, judge, key_source};

/// How an agent's turns are paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Billing {
    /// The person's own login, such as a subscription.
    #[default]
    Login,
    /// An API key saved in the Keychain, billed per token.
    Key,
}

impl Billing {
    pub fn is_login(&self) -> bool {
        *self == Billing::Login
    }
}

/// What the person chose for one agent, kept in `preferences.json`. The
/// key itself is never here: only the Keychain holds it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub billing: Billing,
    /// The most one Claude Code turn may spend in key mode, in US dollars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap_usd: Option<f64>,
}

/// How the chat and the usage page mark a turn billed to a key.
pub const KEY_LABEL: &str = "API key, billed per token";

/// Every variable that moves a hosted agent to paid API billing or to
/// another endpoint. Each is removed from every agent's environment, and
/// only the agent's own key variable is put back, in key mode. A login
/// token such as `CLAUDE_CODE_OAUTH_TOKEN` belongs to the subscription and
/// stays.
pub const PAID_SWITCHES: [&str; 13] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CODEX_API_KEY",
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "DEEPSEEK_API_KEY",
];

/// The variable an agent reads its key from, for the agents that can use
/// one here. Gemini CLI is left out until it can be tried on this Mac.
pub fn key_var(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::Claude => Some("ANTHROPIC_API_KEY"),
        Agent::Codex => Some("CODEX_API_KEY"),
        Agent::Antigravity => Some("GEMINI_API_KEY"),
        Agent::DeepSeek => Some("DEEPSEEK_API_KEY"),
        _ => None,
    }
}

pub fn offers_key(agent: Agent) -> bool {
    key_var(agent).is_some()
}

/// Whose models an agent's key is for, for the free check of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Anthropic,
    OpenAi,
    Google,
    DeepSeek,
}

pub fn provider(agent: Agent) -> Option<Provider> {
    match agent {
        Agent::Claude => Some(Provider::Anthropic),
        Agent::Codex => Some(Provider::OpenAi),
        Agent::Antigravity => Some(Provider::Google),
        Agent::DeepSeek => Some(Provider::DeepSeek),
        _ => None,
    }
}

/// Whether the agent can only run on a key: it has no login of its own.
pub fn key_only(agent: Agent) -> bool {
    agent == Agent::DeepSeek
}

/// One line on who is billed for an agent's turns.
pub fn explain(agent: Agent, billing: Billing) -> &'static str {
    match (agent, billing) {
        (Agent::DeepSeek, _) => {
            "DeepSeek bills your API key for each token. Sends your chat to DeepSeek's servers, in China."
        }
        (Agent::Qwen | Agent::OpenCode | Agent::Local, _) => {
            "Runs on your own models, so nobody bills these turns."
        }
        (Agent::Claude, Billing::Key) => {
            "Anthropic bills your API key for each token. Your subscription is not used."
        }
        (Agent::Codex, Billing::Key) => {
            "OpenAI bills your API key for each token. Your ChatGPT plan is not used."
        }
        (Agent::Antigravity, Billing::Key) => {
            "Google bills your Gemini API key for each token. Your plan is not used."
        }
        (_, Billing::Key) => "Your API key is billed for each token.",
        (_, Billing::Login) => "Uses the account you signed in with in its own app, as before.",
    }
}

/// The variables from [`PAID_SWITCHES`] that are set in an environment.
/// Only names: a value is never read out.
pub fn exported(is_set: impl Fn(&str) -> bool) -> Vec<&'static str> {
    PAID_SWITCHES
        .into_iter()
        .filter(|name| is_set(name))
        .collect()
}

/// [`exported`] for this app's own environment now.
pub fn exported_here() -> Vec<&'static str> {
    exported(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Removes every paid switch from a child's environment.
pub fn strip(command: &mut Command) {
    for name in PAID_SWITCHES {
        command.env_remove(name);
    }
}

/// How one run is paid for, worked out just before the agent starts.
#[derive(Debug, Clone, Default)]
pub struct Pay {
    pub billing: Billing,
    pub key: Option<Secret>,
    pub cap_usd: Option<f64>,
}

impl Pay {
    /// Removes every paid switch from the child's environment, then in key
    /// mode puts back the agent's own key variable. The app's own
    /// environment is never changed.
    pub fn apply(&self, agent: Agent, command: &mut Command) {
        strip(command);
        if let (Billing::Key, Some(key), Some(name)) = (self.billing, &self.key, key_var(agent)) {
            command.env(name, key.expose());
        }
    }

    /// Arguments the agent needs in key mode. None carries the key.
    pub fn args(&self, agent: Agent) -> Vec<String> {
        if self.billing != Billing::Key {
            return Vec::new();
        }
        match agent {
            Agent::Claude => self
                .cap_usd
                .filter(|cap| *cap > 0.0)
                .map(|cap| vec![String::from("--max-budget-usd"), format!("{cap:.2}")])
                .unwrap_or_default(),
            // The key alone does nothing: the provider must be Gemini's
            // API. `--settings` is for this session only and never saved.
            Agent::Antigravity => vec![
                String::from("--settings"),
                String::from(r#"{"modelProvider":"gemini"}"#),
            ],
            _ => Vec::new(),
        }
    }

    /// Text from the agent with the key taken out.
    pub fn scrub<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match &self.key {
            Some(key) => scrub(text, key.expose()),
            None => Cow::Borrowed(text),
        }
    }

    /// The note the chat shows at the start of a key-billed turn.
    pub fn note(&self) -> Option<String> {
        if self.billing != Billing::Key {
            return None;
        }
        Some(match self.cap_usd.filter(|cap| *cap > 0.0) {
            Some(cap) => format!("{KEY_LABEL}. At most ${cap:.2} this turn."),
            None => format!("{KEY_LABEL}."),
        })
    }
}

/// How a run is paid for, from the person's choice and the saved key. A
/// chat held to this Mac never gets a hosted key. Key mode with no key
/// saved is a refusal, never a quiet fall back to the login.
pub fn pay_for(
    agent: Agent,
    local_only: bool,
    choice: Choice,
    load: impl FnOnce(Agent) -> Result<Option<Secret>, String>,
) -> Result<Pay, String> {
    let wanted = key_only(agent) || choice.billing == Billing::Key;
    if local_only || !wanted || !offers_key(agent) {
        return Ok(Pay::default());
    }
    let missing = || {
        format!(
            "{} is set to use an API key, and none is saved. Add one in Settings, under Billing, or choose Your login there. Nothing was sent.",
            agent.label()
        )
    };
    let key = load(agent)
        .map_err(|error| {
            format!(
                "The API key for {} could not be read: {error}",
                agent.label()
            )
        })?
        .ok_or_else(missing)?;
    Ok(Pay {
        billing: Billing::Key,
        key: Some(key),
        cap_usd: if agent == Agent::Claude {
            choice.cap_usd
        } else {
            None
        },
    })
}

/// The choice kept for an agent in the preferences.
pub fn choice(prefs: &crate::shell::prefs::Prefs, agent: Agent) -> Choice {
    prefs.billing.get(agent.name()).copied().unwrap_or_default()
}

/// [`pay_for`] with the preferences and the Keychain as they are now.
pub fn pay_now(agent: Agent, local_only: bool) -> Result<Pay, String> {
    let prefs = crate::shell::store::state_dir()
        .map(|dir| crate::shell::prefs::Prefs::load(&dir))
        .unwrap_or_default();
    pay_for(agent, local_only, choice(&prefs, agent), |agent| {
        crate::shell::keychain::load(&crate::shell::keychain::service(), agent.name())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "sk-test-0000-made-up-key-1234";

    fn changes(command: &Command) -> Vec<(String, Option<String>)> {
        command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect()
    }

    #[test]
    fn the_login_removes_every_paid_switch_and_adds_nothing() {
        for agent in Agent::ALL {
            let mut command = Command::new("/usr/bin/true");
            Pay::default().apply(agent, &mut command);
            let changed = changes(&command);
            assert_eq!(changed.len(), PAID_SWITCHES.len(), "{agent:?}");
            assert!(changed.iter().all(|(_, value)| value.is_none()));
            for name in PAID_SWITCHES {
                assert!(changed.iter().any(|(changed, _)| changed == name));
            }
            assert!(Pay::default().args(agent).is_empty());
        }
        // OpenCode and Qwen Code on local models lose a DeepSeek key too.
        assert!(PAID_SWITCHES.contains(&"DEEPSEEK_API_KEY"));
        // A subscription token, a proxy and the path are never touched.
        for kept in ["CLAUDE_CODE_OAUTH_TOKEN", "HTTPS_PROXY", "PATH", "HOME"] {
            assert!(!PAID_SWITCHES.contains(&kept));
        }
    }

    fn keyed(cap: Option<f64>) -> Pay {
        Pay {
            billing: Billing::Key,
            key: Secret::new(KEY),
            cap_usd: cap,
        }
    }

    #[test]
    fn a_key_goes_only_into_its_own_agents_variable() {
        let mut command = Command::new("/usr/bin/true");
        keyed(None).apply(Agent::Claude, &mut command);
        let set: Vec<_> = changes(&command)
            .into_iter()
            .filter(|(_, value)| value.is_some())
            .collect();
        assert_eq!(
            set,
            [(String::from("ANTHROPIC_API_KEY"), Some(String::from(KEY)))]
        );
        let mut codex = Command::new("/usr/bin/true");
        keyed(None).apply(Agent::Codex, &mut codex);
        let set: Vec<_> = changes(&codex)
            .into_iter()
            .filter_map(|(name, value)| value.map(|_| name))
            .collect();
        assert_eq!(set, ["CODEX_API_KEY"]);
        // An agent with no key variable gets none, even when handed one.
        let mut local = Command::new("/usr/bin/true");
        keyed(None).apply(Agent::Qwen, &mut local);
        assert!(changes(&local).iter().all(|(_, value)| value.is_none()));
        // No argument ever carries it.
        for agent in Agent::ALL {
            let args = keyed(Some(2.0)).args(agent);
            assert!(!args.iter().any(|arg| arg.contains("sk-test")), "{agent:?}");
        }
    }

    #[test]
    fn key_mode_asks_for_a_cap_and_the_provider() {
        assert_eq!(
            keyed(Some(1.5)).args(Agent::Claude),
            ["--max-budget-usd", "1.50"]
        );
        assert!(keyed(None).args(Agent::Claude).is_empty());
        assert!(keyed(Some(0.0)).args(Agent::Claude).is_empty());
        assert_eq!(keyed(None).args(Agent::Antigravity)[0], "--settings");
        assert!(keyed(None).args(Agent::Codex).is_empty());
        assert_eq!(
            keyed(Some(1.5)).note().as_deref(),
            Some("API key, billed per token. At most $1.50 this turn.")
        );
        assert_eq!(Pay::default().note(), None);
    }

    #[test]
    fn a_local_chat_never_gets_a_key_and_a_missing_key_is_refused() {
        let key_mode = Choice {
            billing: Billing::Key,
            cap_usd: Some(1.0),
        };
        let saved = |_| Ok(Secret::new(KEY));
        let local = pay_for(Agent::Claude, true, key_mode, saved).unwrap();
        assert!(local.key.is_none() && local.billing == Billing::Login);
        let paid = pay_for(Agent::Claude, false, key_mode, saved).unwrap();
        assert_eq!(paid.billing, Billing::Key);
        assert_eq!(paid.cap_usd, Some(1.0));
        let codex = pay_for(Agent::Codex, false, key_mode, saved).unwrap();
        assert_eq!(codex.cap_usd, None);
        let none = pay_for(Agent::Claude, false, key_mode, |_| Ok(None));
        assert!(none.is_err_and(|why| why.contains("none is saved")));
        let login = pay_for(Agent::Claude, false, Choice::default(), |_| {
            panic!("the Keychain is not asked in login mode")
        });
        assert!(login.is_ok_and(|pay| pay.key.is_none()));
        // Qwen Code runs on local models and has no key mode.
        let qwen = pay_for(Agent::Qwen, false, key_mode, saved).unwrap();
        assert!(qwen.key.is_none());
        // DeepSeek has no login: it needs a key whatever is chosen, and a
        // local-only chat still never gets one.
        let deepseek = pay_for(Agent::DeepSeek, false, Choice::default(), saved).unwrap();
        assert_eq!(deepseek.billing, Billing::Key);
        let mut command = Command::new("/usr/bin/true");
        deepseek.apply(Agent::DeepSeek, &mut command);
        assert!(
            changes(&command)
                .contains(&(String::from("DEEPSEEK_API_KEY"), Some(String::from(KEY))))
        );
        assert!(
            pay_for(Agent::DeepSeek, true, key_mode, saved)
                .unwrap()
                .key
                .is_none()
        );
        assert!(pay_for(Agent::DeepSeek, false, Choice::default(), |_| Ok(None)).is_err());
    }

    #[test]
    fn a_runs_pay_hides_its_key_in_text_and_in_debug_output() {
        assert_eq!(format!("{:?}", keyed(None)).matches("sk-test").count(), 0);
        assert_eq!(keyed(None).scrub(KEY), HIDDEN);
        assert_eq!(Pay::default().scrub(KEY), KEY);
    }

    #[test]
    fn only_the_names_of_exported_switches_are_listed() {
        let set = ["OPENAI_API_KEY", "ANTHROPIC_BASE_URL"];
        assert_eq!(
            exported(|name| set.contains(&name)),
            ["ANTHROPIC_BASE_URL", "OPENAI_API_KEY"]
        );
        assert!(exported(|_| false).is_empty());
    }

    #[test]
    fn every_agent_has_a_plain_line_on_who_bills() {
        for agent in Agent::ALL {
            for billing in [Billing::Login, Billing::Key] {
                let line = explain(agent, billing);
                assert!(line.ends_with('.') && !line.contains('\u{2014}'));
            }
        }
        assert!(offers_key(Agent::Claude) && offers_key(Agent::Codex));
        assert!(!offers_key(Agent::Qwen) && !offers_key(Agent::OpenCode));
        assert!(offers_key(Agent::DeepSeek) && key_only(Agent::DeepSeek));
        assert!(!offers_key(Agent::Gemini) && !offers_key(Agent::Local));
    }
}
