//! The Antigravity CLI's print mode, `agy --output-format stream-json`.
//! Each line is one event: `init`, `step_update` or `result`. Read from
//! `agy` 1.5.31 on 15 December 2026.

use serde_json::Value;

use super::claude::summarise_tool_input;
use super::event::{AgentEvent, Line, Usage, parse_json_line, str_at};
use super::{Mode, RunRequest};

/// The arguments for one message, before the prompt.
///
/// Read only is the CLI's `plan` mode, which may write a plan into its own
/// folder under the home directory but not into the project. Edit is
/// `accept-edits`. Neither is `auto`, and nothing passes
/// `--dangerously-skip-permissions`, so a request the CLI would put to the
/// person is refused in print mode.
pub fn args(request: &RunRequest) -> Vec<String> {
    let mode = match request.mode {
        Mode::ReadOnly => "plan",
        Mode::Edit => "accept-edits",
    };
    let mut args: Vec<String> = ["--output-format", "stream-json", "--mode", mode]
        .map(String::from)
        .to_vec();
    if let Some(session) = &request.session_id {
        args.extend(["--conversation".into(), session.clone()]);
    }
    if let Some(model) = &request.model {
        args.extend(["--model".into(), model.clone()]);
    }
    args
}

/// The prompt as the CLI takes it. `-p` followed by a separate argument
/// reads the next flag as the prompt, so the two are joined with `=`.
pub fn prompt_arg(prompt: &str) -> String {
    format!("-p={prompt}")
}

fn usage(value: &Value) -> Usage {
    let tokens = |key: &str| {
        value
            .pointer(&format!("/usage/{key}"))
            .and_then(Value::as_u64)
    };
    Usage {
        // The CLI reports tokens and no price.
        cost_usd: None,
        input_tokens: tokens("input_tokens"),
        output_tokens: tokens("output_tokens"),
    }
}

fn step_events(step: &Value) -> Vec<AgentEvent> {
    match str_at(step, "step_type") {
        Some("agent_response") => str_at(step, "text_delta")
            .filter(|text| !text.is_empty())
            .map(|text| vec![AgentEvent::TextDelta(text.to_string())])
            .unwrap_or_default(),
        // A tool step is reported when it starts and again when it ends.
        Some("tool") if str_at(step, "state") == Some("ACTIVE") => {
            let Some(name) = str_at(step, "tool_name") else {
                return Vec::new();
            };
            vec![AgentEvent::Tool {
                id: step.get("step_index").map(Value::to_string),
                name: name.to_string(),
                summary: step
                    .pointer("/tool_info/parameters")
                    .map(summarise_tool_input)
                    .unwrap_or_default(),
            }]
        }
        Some("tool") if str_at(step, "state") == Some("ERROR") => str_at(step, "error")
            .map(|message| vec![AgentEvent::Note(message.to_string())])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn result_events(result: &Value) -> Vec<AgentEvent> {
    if str_at(result, "status") == Some("SUCCESS") {
        return vec![AgentEvent::Done(usage(result))];
    }
    let said = ["error", "message", "response"]
        .into_iter()
        .find_map(|key| str_at(result, key).filter(|text| !text.trim().is_empty()));
    let status = str_at(result, "status").unwrap_or("no status");
    vec![AgentEvent::Error(match said {
        Some(said) => said.trim().to_string(),
        None => format!("The turn ended with {status}"),
    })]
}

/// Reads one line. An event this does not know gives no events.
pub fn parse_line(line: &str) -> Vec<AgentEvent> {
    let value = match parse_json_line(line) {
        Line::Blank => return Vec::new(),
        Line::Note(note) => return vec![note],
        Line::Json(value) => value,
    };
    match str_at(&value, "event") {
        Some("init") => str_at(&value, "conversation_id")
            .map(|id| vec![AgentEvent::Session(id.to_string())])
            .unwrap_or_default(),
        Some("step_update") => value
            .get("step_update")
            .map(step_events)
            .unwrap_or_default(),
        Some("result") => value.get("result").map(result_events).unwrap_or_default(),
        Some("error") => vec![AgentEvent::Error(
            str_at(&value, "message")
                .unwrap_or("The agent reported an error")
                .to_string(),
        )],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(mode: Mode, session: Option<&str>, model: Option<&str>) -> RunRequest {
        RunRequest {
            mode,
            directory: Some("/w".into()),
            session_id: session.map(String::from),
            trusted: false,
            kd: None,
            model: model.map(String::from),
        }
    }

    #[test]
    fn read_only_plans_and_edit_never_skips_permissions() {
        assert_eq!(
            args(&request(Mode::ReadOnly, None, None)),
            ["--output-format", "stream-json", "--mode", "plan"]
        );
        let edit = args(&request(Mode::Edit, Some("c-1"), Some("gemini-x")));
        assert_eq!(
            edit,
            [
                "--output-format",
                "stream-json",
                "--mode",
                "accept-edits",
                "--conversation",
                "c-1",
                "--model",
                "gemini-x"
            ]
        );
        assert!(
            !edit
                .iter()
                .any(|arg| arg.contains("dangerously") || arg == "auto")
        );
        assert_eq!(prompt_arg("--mode auto"), "-p=--mode auto");
    }

    /// The shape of a real turn, with the paths and ids replaced.
    const TURN: &str = r#"{"event":"init","conversation_id":"c-1","init":{"cwd":"/w","tools":["read_file"]}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":0,"state":"DONE","step_type":"user_input"}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":1,"state":"DONE","step_type":"agent_response","usage":{"input_tokens":12905,"output_tokens":948}}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"read_file","tool_info":{"name":"read_file","parameters":{"Path":"/w/README.md"}}}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"DONE","step_type":"tool","tool_name":"read_file","tool_info":{"name":"read_file","parameters":{"Path":"/w/README.md"}}}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"It is a "}}
{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":3,"state":"DONE","step_type":"agent_response","text_delta":"demo.","usage":{"input_tokens":13876,"output_tokens":142}}}
{"event":"result","result":{"conversation_id":"c-1","status":"SUCCESS","response":"It is a demo.","num_turns":1,"usage":{"input_tokens":26781,"output_tokens":1090,"thinking_tokens":782,"total_tokens":27871}}}"#;

    #[test]
    fn a_turn_gives_the_session_one_tool_step_the_text_and_the_total() {
        let events: Vec<AgentEvent> = TURN.lines().flat_map(parse_line).collect();
        assert_eq!(
            events,
            [
                AgentEvent::Session("c-1".into()),
                AgentEvent::Tool {
                    id: Some("2".into()),
                    name: "read_file".into(),
                    summary: "/w/README.md".into(),
                },
                AgentEvent::TextDelta("It is a ".into()),
                AgentEvent::TextDelta("demo.".into()),
                AgentEvent::Done(Usage {
                    cost_usd: None,
                    input_tokens: Some(26781),
                    output_tokens: Some(1090),
                }),
            ]
        );
    }

    #[test]
    fn a_failed_turn_says_why_and_other_lines_are_kept_or_ignored() {
        let failed = r#"{"event":"result","result":{"status":"ERROR","error":"Quota reached. Resets at 12:35."}}"#;
        assert_eq!(
            parse_line(failed),
            [AgentEvent::Error("Quota reached. Resets at 12:35.".into())]
        );
        let bare = r#"{"event":"result","result":{"status":"TIMEOUT"}}"#;
        assert_eq!(
            parse_line(bare),
            [AgentEvent::Error("The turn ended with TIMEOUT".into())]
        );
        assert_eq!(parse_line(r#"{"event":"heartbeat"}"#), []);
        assert_eq!(parse_line("  "), []);
        assert_eq!(
            parse_line("Fetching available models..."),
            [AgentEvent::Note("Fetching available models...".into())]
        );
    }
}
