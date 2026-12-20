//! The chat pane's model: agents, their stream formats and the transcript.

pub mod antigravity;
pub mod attach;
pub mod billing;
pub mod claude;
pub mod codex;
pub mod deepseek;
pub mod event;
pub mod failure;
pub mod gemini;
pub mod guard;
pub mod handoff;
pub mod harness;
pub mod keycheck;
pub mod leftover;
pub mod local;
pub mod note;
pub mod opencode;
pub mod permit;
pub mod quota;
pub mod qwen;
pub mod runner;
pub mod state;
pub mod stay;
pub mod transcript;
pub mod wall;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    #[default]
    Claude,
    Codex,
    Gemini,
    /// The Antigravity CLI, `agy`.
    Antigravity,
    /// Qwen Code, an agent with tools, driving a model on the local Ollama.
    Qwen,
    /// OpenCode, an agent with tools. Its own config names the model.
    OpenCode,
    /// OpenCode on DeepSeek's hosted models, paid with the person's own
    /// DeepSeek API key. Its own choice, so it is never taken for local.
    DeepSeek,
    /// A model on the local Ollama, run by this app's own binary.
    Local,
}

impl Agent {
    pub const ALL: [Agent; 8] = [
        Agent::Claude,
        Agent::Codex,
        Agent::Gemini,
        Agent::Antigravity,
        Agent::Qwen,
        Agent::OpenCode,
        Agent::DeepSeek,
        Agent::Local,
    ];

    /// The program to look for on the path. Local runs this app's own
    /// binary instead, see `runner::find_agent`.
    pub fn program(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Gemini => "gemini",
            Agent::Antigravity => "agy",
            Agent::Qwen => "qwen",
            Agent::OpenCode | Agent::DeepSeek => "opencode",
            Agent::Local => "krang-desktop",
        }
    }

    /// The variable that names another program to run, such as a fake agent.
    pub fn override_env(self) -> &'static str {
        match self {
            Agent::Claude => "KRANG_CLAUDE_BIN",
            Agent::Codex => "KRANG_CODEX_BIN",
            Agent::Gemini => "KRANG_GEMINI_BIN",
            Agent::Antigravity => "KRANG_ANTIGRAVITY_BIN",
            Agent::Qwen => "KRANG_QWEN_BIN",
            Agent::OpenCode => "KRANG_OPENCODE_BIN",
            Agent::DeepSeek => "KRANG_DEEPSEEK_BIN",
            Agent::Local => "KRANG_LOCAL_BIN",
        }
    }

    pub fn args(self, request: &RunRequest) -> Vec<String> {
        match self {
            Agent::Claude => claude::args(request),
            Agent::Codex => codex::args(request),
            Agent::Gemini => gemini::args(request),
            Agent::Antigravity => antigravity::args(request),
            Agent::Qwen => qwen::args(request),
            Agent::OpenCode => opencode::args(request),
            Agent::DeepSeek => deepseek::args(request),
            Agent::Local => local::args(request),
        }
    }

    pub fn parse_line(self, line: &str) -> Vec<event::AgentEvent> {
        match self {
            Agent::Claude => claude::parse_line(line),
            Agent::Codex => codex::parse_line(line),
            Agent::Gemini => gemini::parse_line(line),
            Agent::Antigravity => antigravity::parse_line(line),
            Agent::Qwen => qwen::parse_line(line),
            Agent::OpenCode | Agent::DeepSeek => opencode::parse_line(line),
            Agent::Local => local::parse_line(line),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Gemini => "Gemini",
            Agent::Antigravity => "Antigravity",
            Agent::Qwen => "Qwen Code (local)",
            Agent::OpenCode => "OpenCode",
            Agent::DeepSeek => "OpenCode on DeepSeek",
            Agent::Local => "Local (text only)",
        }
    }

    /// The name layouts, saved workspaces and `kd chat --agent` use.
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Gemini => "gemini",
            Agent::Antigravity => "antigravity",
            Agent::Qwen => "qwen",
            Agent::OpenCode => "opencode",
            Agent::DeepSeek => "deepseek",
            Agent::Local => "local",
        }
    }

    pub fn from_name(name: &str) -> Option<Agent> {
        Agent::ALL.into_iter().find(|agent| agent.name() == name)
    }

    /// The agent after this one, for the chat pane's switcher.
    pub fn next(self) -> Agent {
        let at = Agent::ALL
            .iter()
            .position(|agent| *agent == self)
            .unwrap_or(0);
        Agent::ALL[(at + 1) % Agent::ALL.len()]
    }

    /// Whether the agent reads a directory's own settings, and so waits on
    /// the person's trust first.
    pub fn asks_trust(self) -> bool {
        matches!(self, Agent::Claude | Agent::Gemini | Agent::Qwen)
    }

    /// Whether the agent has tools, so read only and edit mean something.
    /// Local only writes text.
    pub fn has_tools(self) -> bool {
        self != Agent::Local
    }

    /// The variable that lists the models the chat pane's picker offers.
    pub fn models_env(self) -> Option<&'static str> {
        match self {
            Agent::Claude => Some("KRANG_CLAUDE_MODELS"),
            Agent::Codex => Some("KRANG_CODEX_MODELS"),
            // `agy models` prints the ids. They change, so none is fixed here.
            Agent::Antigravity => Some("KRANG_ANTIGRAVITY_MODELS"),
            // `opencode models` prints the `provider/model` names it takes.
            Agent::OpenCode => Some("KRANG_OPENCODE_MODELS"),
            Agent::DeepSeek => Some("KRANG_DEEPSEEK_MODELS"),
            // Gemini has no picker yet; Qwen Code and Local take their
            // Ollama model from `KRANG_QWEN_MODEL` and `KRANG_LOCAL_MODEL`.
            Agent::Gemini | Agent::Qwen | Agent::Local => None,
        }
    }

    /// The models the picker offers when the variable is not set. Claude
    /// Code takes these aliases and maps them to its current models. Codex
    /// model names change too often to fix here, so it offers none.
    pub fn default_models(self) -> &'static [&'static str] {
        match self {
            Agent::Claude => &["haiku", "sonnet", "opus"],
            Agent::DeepSeek => &deepseek::MODELS,
            _ => &[],
        }
    }

    /// The models the picker offers, read from the agent's variable.
    pub fn models(self) -> Vec<String> {
        let listed = self.models_env().and_then(|name| std::env::var(name).ok());
        models_from(listed.as_deref(), self.default_models())
    }

    /// Whether the model runs on this machine, so nothing the agent is
    /// given leaves it. Qwen Code and Local both use the local Ollama.
    pub fn runs_locally(self) -> bool {
        matches!(self, Agent::Qwen | Agent::Local)
    }

    /// The name the agent claims an issue under in Krang Work.
    pub fn actor(self) -> &'static str {
        match self {
            Agent::Claude => "claude-code",
            Agent::Qwen => "qwen-code",
            other => other.name(),
        }
    }

    /// Variables the agent needs for a run, beside `kd`'s. None is a key.
    pub fn env(self, request: &RunRequest) -> Vec<(String, String)> {
        match self {
            Agent::DeepSeek => deepseek::env(request),
            _ => Vec::new(),
        }
    }

    /// A line for the agent picker when the agent sends chats somewhere
    /// the person may not expect.
    pub fn caution(self) -> Option<&'static str> {
        (self == Agent::DeepSeek).then_some(deepseek::CAUTION)
    }

    /// The prompt as an argument, for an agent that does not read it on
    /// standard input.
    pub fn prompt_arg(self, prompt: &str) -> Option<String> {
        (self == Agent::Antigravity).then(|| antigravity::prompt_arg(prompt))
    }

    /// Whether the agent can ask the person, through `kd_permit`, before
    /// a tool call its mode would refuse. Only Claude Code has a flag for
    /// it, see `docs/permission-requests.md`.
    pub fn asks_permission(self) -> bool {
        self == Agent::Claude
    }

    /// Whether the app hands the agent the `kd` MCP server. Gemini CLI has
    /// no flag for a server, only its settings files, so it gets none yet.
    /// The Antigravity CLI is the same: `agy mcp add` writes its settings.
    /// So is OpenCode: `opencode mcp add` writes its config.
    pub fn takes_kd(self) -> bool {
        matches!(self, Agent::Claude | Agent::Codex | Agent::Qwen)
    }
}

/// The models a picker offers: a comma-separated list when one is given
/// and not empty, else the fallback.
pub fn models_from(listed: Option<&str>, fallback: &[&str]) -> Vec<String> {
    let listed: Vec<String> = listed
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if listed.is_empty() {
        fallback.iter().map(|name| String::from(*name)).collect()
    } else {
        listed
    }
}

/// The model after `current` in `choices`. The agent's own default comes
/// before the first choice and after the last, and a model that is not in
/// the list moves to the default.
pub fn next_model(current: Option<&str>, choices: &[String]) -> Option<String> {
    match current {
        None => choices.first().cloned(),
        Some(model) => choices
            .iter()
            .position(|choice| choice == model)
            .and_then(|at| choices.get(at + 1))
            .cloned(),
    }
}

/// What a chat may do to the machine. No mode turns off an agent's own
/// permission checks or its sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    ReadOnly,
    Edit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub mode: Mode,
    pub directory: Option<String>,
    pub session_id: Option<String>,
    /// Whether the person trusted the directory. Until then its own agent
    /// settings must not load.
    pub trusted: bool,
    /// How the agent reaches this window's `kd` tools, when it may.
    pub kd: Option<KdLink>,
    /// The model to ask for. None leaves the agent on its own default,
    /// which its settings file sets.
    pub model: Option<String>,
}

/// The `kd` MCP server an agent is given: the program to run as
/// `<cli> mcp`, and whether its secret covers only the safe commands. The
/// secret itself reaches the server through the agent's environment, never
/// its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KdLink {
    pub cli: String,
    pub safe: bool,
}

/// The tools that only show things. A read-only chat gets just these.
pub const KD_SAFE_TOOLS: [&str; 6] = [
    "kd_view",
    "kd_web",
    "kd_panes",
    "kd_title",
    "kd_sessions",
    "kd_note",
];
/// Every tool `kd mcp` serves.
pub const KD_ALL_TOOLS: [&str; 8] = [
    "kd_view",
    "kd_web",
    "kd_panes",
    "kd_title",
    "kd_sessions",
    "kd_note",
    "kd_term",
    "kd_chat",
];
/// The name agents know the server by, so Claude's tools are `mcp__kd__kd_view`.
pub const KD_SERVER: &str = "kd";

impl KdLink {
    /// The tools this link's secret may use.
    pub fn tools(&self) -> &'static [&'static str] {
        if self.safe {
            &KD_SAFE_TOOLS
        } else {
            &KD_ALL_TOOLS
        }
    }

    /// The `{"mcpServers": ...}` config Claude Code and Qwen Code take.
    pub fn mcp_config(&self) -> String {
        serde_json::json!({
            "mcpServers": {
                KD_SERVER: { "command": self.cli, "args": ["mcp"] }
            }
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_match_what_is_saved() {
        for agent in Agent::ALL {
            assert_eq!(Agent::from_name(agent.name()), Some(agent));
            assert_eq!(
                serde_json::to_string(&agent).ok(),
                Some(format!("\"{}\"", agent.name()))
            );
        }
        assert_eq!(Agent::from_name("gpt"), None);
        assert_eq!(Agent::Codex.next(), Agent::Gemini);
        assert_eq!(Agent::Gemini.next(), Agent::Antigravity);
        assert_eq!(
            Agent::Antigravity.prompt_arg("hi").as_deref(),
            Some("-p=hi")
        );
        assert_eq!(Agent::Codex.prompt_arg("hi"), None);
        assert_eq!(Agent::Qwen.next(), Agent::OpenCode);
        assert_eq!(Agent::OpenCode.next(), Agent::DeepSeek);
        assert_eq!(Agent::DeepSeek.next(), Agent::Local);
        assert_eq!(Agent::DeepSeek.program(), "opencode");
        assert_eq!(Agent::from_name("opencode"), Some(Agent::OpenCode));
        assert_eq!(Agent::OpenCode.override_env(), "KRANG_OPENCODE_BIN");
        assert_eq!(Agent::Local.next(), Agent::Claude);
    }

    #[test]
    fn a_listed_model_set_replaces_the_fallback() {
        let fallback = ["haiku", "sonnet"];
        assert_eq!(models_from(None, &fallback), ["haiku", "sonnet"]);
        assert_eq!(models_from(Some(" , "), &fallback), ["haiku", "sonnet"]);
        assert_eq!(
            models_from(Some("gpt-a, gpt-b ,"), &fallback),
            ["gpt-a", "gpt-b"]
        );
    }

    #[test]
    fn the_picker_cycles_through_the_default_and_each_model() {
        let choices = models_from(None, &["haiku", "sonnet", "opus"]);
        let mut seen = Vec::new();
        let mut model = None;
        for _ in 0..4 {
            model = next_model(model.as_deref(), &choices);
            seen.push(model.clone().unwrap_or_default());
        }
        assert_eq!(seen, ["haiku", "sonnet", "opus", ""]);
        assert_eq!(next_model(Some("retired"), &choices), None);
        assert_eq!(next_model(None, &[]), None);
    }
}
