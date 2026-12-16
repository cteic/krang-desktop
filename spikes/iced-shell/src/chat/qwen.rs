//! Qwen Code, headless, pointed at the local Ollama. It is an agent with
//! tools, like Claude Code, and its `--output-format stream-json` has the
//! same shape as Claude Code's, so Claude's reader reads it. Two things
//! differ, see [`parse_line`]. Checked against `qwen` 0.30.1 on 15
//! December 2026.
//!
//! The model and the host come from `KRANG_QWEN_MODEL` and `OLLAMA_HOST`.
//! A turn on the owner's own machine costs nothing, so a turn that gives no
//! price is counted at $0.
//!
//! Qwen Code's own settings can outrank the base URL given here: an entry
//! under `modelProviders` with the model's id wins over the flag. See
//! `harness::runs_here` for what that means for a sensitive issue.

use serde_json::Value;

use super::event::{AgentEvent, Usage, str_at};
use super::{KdLink, Mode, RunRequest};

pub const DEFAULT_MODEL: &str = "qwen3.6:35b-a3b-coding-mxfp8";
pub const ENV_MODEL: &str = "KRANG_QWEN_MODEL";

/// Ollama takes any key on its OpenAI-style endpoint. Qwen Code refuses to
/// start without one, so this placeholder stands in.
const OLLAMA_KEY: &str = "ollama";

/// The arguments for one message. The prompt goes on standard input.
///
/// Read only is the `plan` approval mode and edit is `auto-edit`. An
/// untrusted folder runs in `--safe-mode`, which keeps the folder's own
/// context files, hooks, skills and MCP servers out. That also leaves out
/// the `kd` server, so `kd` tools start once the person trusts the folder.
pub fn args(request: &RunRequest) -> Vec<String> {
    let host = std::env::var(super::local::ENV_HOST).ok();
    args_for(request, &model(), &base_url_for(host.as_deref()))
}

/// The Ollama model Qwen Code is started with.
pub fn model() -> String {
    std::env::var(ENV_MODEL)
        .ok()
        .filter(|model| !model.trim().is_empty())
        .unwrap_or_else(|| String::from(DEFAULT_MODEL))
}

fn args_for(request: &RunRequest, model: &str, base_url: &str) -> Vec<String> {
    let approval = match request.mode {
        Mode::ReadOnly => "plan",
        Mode::Edit => "auto-edit",
    };
    let mut args: Vec<String> = vec![
        "--output-format".into(),
        "stream-json".into(),
        // Without this a message arrives whole, when it is finished.
        "--include-partial-messages".into(),
        "--auth-type".into(),
        "openai".into(),
        "--openai-base-url".into(),
        base_url.into(),
        "--openai-api-key".into(),
        OLLAMA_KEY.into(),
        "--model".into(),
        model.into(),
        "--approval-mode".into(),
        approval.into(),
    ];
    if !request.trusted {
        args.push("--safe-mode".into());
    } else if let Some(kd) = &request.kd {
        args.extend(["--mcp-config".into(), mcp_config(kd)]);
        args.extend(["--allowed-mcp-server-names".into(), super::KD_SERVER.into()]);
        // Plan mode blocks every MCP tool as not read-only, unless it is
        // allowed by name. Only the tools that show things are, so in edit
        // mode `kd_term` and `kd_chat` still ask, and headless that is a no.
        args.push("--allowed-tools".into());
        args.extend(
            super::KD_SAFE_TOOLS
                .iter()
                .filter(|tool| kd.tools().contains(tool))
                .map(|tool| format!("mcp__{}__{tool}", super::KD_SERVER)),
        );
    }
    if let Some(session) = &request.session_id {
        args.extend(["--resume".into(), session.clone()]);
    }
    args
}

/// The server inherits the agent's environment, so the secret reaches it
/// in the three `KRANG_` variables and never sits in an argument. Qwen Code
/// does not expand `$NAME` in a config's `env`, so the config has none.
fn mcp_config(kd: &KdLink) -> String {
    serde_json::json!({
        "mcpServers": {
            super::KD_SERVER: {
                "command": kd.cli,
                "args": ["mcp"],
                "includeTools": kd.tools(),
            }
        }
    })
    .to_string()
}

/// Ollama's OpenAI-style endpoint, from `OLLAMA_HOST` as the Local agent
/// reads it.
pub fn base_url_for(host: Option<&str>) -> String {
    let host = host
        .map(|host| host.trim().trim_end_matches('/').to_string())
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| String::from(super::local::DEFAULT_HOST));
    let host = if host.contains("://") {
        host
    } else {
        format!("http://{host}")
    };
    format!("{host}/v1")
}

/// What one model call used, from the message it produced. A message
/// that only thinks reports zeros and is not counted.
fn call_usage(message: &Value) -> Option<Usage> {
    let tokens = |key: &str| {
        message
            .pointer(&format!("/message/usage/{key}"))
            .and_then(Value::as_u64)
    };
    let (input, output) = (tokens("input_tokens"), tokens("output_tokens"));
    (input.unwrap_or(0) + output.unwrap_or(0) > 0).then_some(Usage {
        cost_usd: Some(0.0),
        input_tokens: input,
        output_tokens: output,
    })
}

/// Reads one line with Claude Code's reader, then mends what differs.
///
/// The `result` line's usage counts the whole session, so on a resumed
/// session it repeats every earlier turn. Each model call is counted from
/// its own `assistant` message instead, and the result's total is dropped.
///
/// A failed turn says why under `error.message`, where Claude Code has
/// `errors`.
pub fn parse_line(line: &str) -> Vec<AgentEvent> {
    let value: Option<Value> = serde_json::from_str(line.trim()).ok();
    let mut events: Vec<AgentEvent> = super::claude::parse_line(line)
        .into_iter()
        .map(|event| match event {
            AgentEvent::Done(_) => AgentEvent::Done(Usage::default()),
            AgentEvent::Error(said) => AgentEvent::Error(
                value
                    .as_ref()
                    .and_then(|value| value.pointer("/error/message"))
                    .and_then(Value::as_str)
                    .filter(|message| !message.trim().is_empty())
                    .map_or(said, String::from),
            ),
            other => other,
        })
        .collect();
    let message = value
        .as_ref()
        .filter(|value| str_at(value, "type") == Some("assistant"));
    if let Some(usage) = message.and_then(call_usage) {
        events.push(AgentEvent::Done(usage));
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(mode: Mode, trusted: bool, kd: Option<KdLink>) -> RunRequest {
        RunRequest {
            mode,
            directory: None,
            session_id: None,
            trusted,
            kd,
            model: None,
        }
    }

    fn link(safe: bool) -> KdLink {
        KdLink {
            cli: String::from("/run/kd"),
            safe,
        }
    }

    #[test]
    fn an_untrusted_folder_runs_safe_and_gets_no_kd() {
        let args = args_for(
            &request(Mode::ReadOnly, false, Some(link(true))),
            "m",
            "http://h/v1",
        );
        assert!(args.contains(&String::from("--safe-mode")));
        assert!(!args.contains(&String::from("--mcp-config")));
        assert_eq!(
            args[..13].join(" "),
            "--output-format stream-json --include-partial-messages --auth-type openai --openai-base-url http://h/v1 \
             --openai-api-key ollama --model m --approval-mode plan"
        );
    }

    #[test]
    fn a_trusted_read_only_chat_gets_only_the_safe_tools() {
        let args = args_for(&request(Mode::ReadOnly, true, Some(link(true))), "m", "u");
        let at = args.iter().position(|arg| arg == "--mcp-config");
        let config: serde_json::Value = at
            .and_then(|at| args.get(at + 1))
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let server = &config["mcpServers"]["kd"];
        assert_eq!(server["command"], "/run/kd");
        assert!(server.get("env").is_none());
        assert!(args.contains(&String::from("mcp__kd__kd_view")));
        assert!(!args.iter().any(|arg| arg.contains("kd_term")));
        assert_eq!(
            server["includeTools"],
            serde_json::json!([
                "kd_view",
                "kd_web",
                "kd_panes",
                "kd_title",
                "kd_sessions",
                "kd_note"
            ])
        );
        assert!(!args.iter().any(|arg| arg == "--safe-mode"));
    }

    /// A real resumed turn from 0.30.1 with partial messages on, with the
    /// ids replaced and most of the thinking pieces left out.
    const RESUMED: &str = r#"{"type":"system","subtype":"init","uuid":"s-1","session_id":"s-1","cwd":"/Users/demo/shop","tools":["read_file","glob"],"mcp_servers":[],"model":"demo-coder:7b","permission_mode":"plan","qwen_code_version":"0.30.1"}
{"type":"stream_event","uuid":"e-1","session_id":"s-1","parent_tool_use_id":null,"event":{"type":"goal_state","goal_state":{"v":2,"goal":null,"activity":"idle"}}}
{"type":"stream_event","uuid":"e-2","session_id":"s-1","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"The"}}}
{"type":"assistant","uuid":"m-1","session_id":"s-1","parent_tool_use_id":null,"message":{"id":"m-1","type":"message","role":"assistant","model":"demo-coder:7b","content":[{"type":"thinking","thinking":"The user asks which file I read.","signature":""}],"stop_reason":null,"usage":{"input_tokens":0,"output_tokens":0}}}
{"type":"stream_event","uuid":"e-3","session_id":"s-1","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"README"}}}
{"type":"stream_event","uuid":"e-4","session_id":"s-1","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":".md"}}}
{"type":"assistant","uuid":"m-2","session_id":"s-1","parent_tool_use_id":null,"message":{"id":"m-2","type":"message","role":"assistant","model":"demo-coder:7b","content":[{"type":"text","text":"README.md"}],"stop_reason":null,"usage":{"input_tokens":7490,"output_tokens":33,"cache_read_input_tokens":0,"total_tokens":7523}}}
{"type":"result","subtype":"success","uuid":"r-1","session_id":"s-1","is_error":false,"terminal_reason":"completed","duration_ms":26562,"duration_api_ms":26495,"num_turns":1,"result":"README.md","usage":{"input_tokens":22227,"output_tokens":175,"cache_read_input_tokens":0,"total_tokens":22402},"permission_denials":[]}"#;

    #[test]
    fn a_resumed_turn_counts_its_own_call_and_not_the_whole_session() {
        let events: Vec<AgentEvent> = RESUMED.lines().flat_map(parse_line).collect();
        assert_eq!(
            events,
            [
                AgentEvent::Session("s-1".into()),
                AgentEvent::TextDelta("README".into()),
                AgentEvent::TextDelta(".md".into()),
                AgentEvent::Text("README.md".into()),
                AgentEvent::Done(Usage {
                    cost_usd: Some(0.0),
                    input_tokens: Some(7490),
                    output_tokens: Some(33),
                }),
                AgentEvent::Session("s-1".into()),
                // The result's 22,227 tokens include the turn before.
                AgentEvent::Done(Usage::default()),
            ]
        );
    }

    #[test]
    fn a_failed_turn_says_what_the_model_server_said() {
        // Real: a model Ollama does not have. Exit code 1.
        let failed = r#"{"type":"result","subtype":"error_during_execution","uuid":"r-2","session_id":"s-2","is_error":true,"terminal_reason":"api_error","duration_ms":631,"duration_api_ms":0,"num_turns":1,"usage":{"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":0},"permission_denials":[],"error":{"message":"[API Error: 404 model 'no-such-model:1b' not found]"}}"#;
        assert_eq!(
            parse_line(failed),
            [
                AgentEvent::Session("s-2".into()),
                AgentEvent::Error("[API Error: 404 model 'no-such-model:1b' not found]".into()),
            ]
        );
        // With no message of its own, Claude Code's wording stands.
        let bare = r#"{"type":"result","subtype":"error_max_turns","is_error":true}"#;
        assert_eq!(
            parse_line(bare),
            [AgentEvent::Error("error_max_turns".into())]
        );
        assert_eq!(
            parse_line("not an event"),
            [AgentEvent::Note("not an event".into())]
        );
    }
}
