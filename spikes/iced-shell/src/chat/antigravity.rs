//! The Antigravity CLI's print mode, `agy --output-format stream-json`.
//! Each line is one event: `init`, `step_update` or `result`. Read from
//! `agy` 1.5.31 on 15 December 2026.
//!
//! Print mode cannot put a question to the person, so the CLI refuses any
//! tool that needs one. A refused file edit ends its step in `ERROR`. A
//! refused shell command ends its step in `DONE` like one that ran, and
//! only the result's `denied_actions` says it did not.

use serde_json::Value;

use super::claude::summarise_tool_input;
use super::event::{AgentEvent, Line, Outcome, Usage, parse_json_line, str_at};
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
        Some("tool") if str_at(step, "state") == Some("ERROR") => {
            let message = step
                .pointer("/tool_info/error/message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match refused(message) {
                Some((action, target)) => vec![AgentEvent::Permission {
                    id: step.get("step_index").map(Value::to_string),
                    tool: action.to_string(),
                    target: target.to_string(),
                    outcome: Outcome::Denied,
                }],
                // Only a refusal has been seen here. Any other tool error
                // is kept as its first line.
                None => message
                    .lines()
                    .next()
                    .filter(|line| !line.trim().is_empty())
                    .map(|line| vec![AgentEvent::Note(line.trim().to_string())])
                    .unwrap_or_default(),
            }
        }
        _ => Vec::new(),
    }
}

/// The action and target a refusal names. The CLI writes it as
/// `permission check failed for write_file "/w/a.py": user denied ...`.
fn refused(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix("permission check failed for ")?;
    let (action, rest) = rest.split_once(' ')?;
    let target = rest
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
        .map_or("", |(target, _)| target);
    Some((action, target))
}

/// The actions the result says were refused. It names the kind of action,
/// such as `write_file` or `command`, and not what it was aimed at.
fn denied_actions(result: &Value) -> Vec<AgentEvent> {
    result
        .get("denied_actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|denied| str_at(denied, "action"))
        .map(|action| AgentEvent::Permission {
            id: None,
            tool: action.to_string(),
            target: String::new(),
            outcome: Outcome::Denied,
        })
        .collect()
}

fn result_events(result: &Value) -> Vec<AgentEvent> {
    let mut events = denied_actions(result);
    if str_at(result, "status") == Some("SUCCESS") {
        events.push(AgentEvent::Done(usage(result)));
        return events;
    }
    let said = ["error", "message", "response"]
        .into_iter()
        .find_map(|key| str_at(result, key).filter(|text| !text.trim().is_empty()));
    let status = str_at(result, "status").unwrap_or("no status");
    events.push(AgentEvent::Error(match said {
        Some(said) => said.trim().to_string(),
        None => format!("The turn ended with {status}"),
    }));
    events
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

    fn denied(id: Option<&str>, tool: &str, target: &str) -> AgentEvent {
        AgentEvent::Permission {
            id: id.map(String::from),
            tool: tool.into(),
            target: target.into(),
            outcome: Outcome::Denied,
        }
    }

    /// A real plan-mode turn that was asked to edit a file, cut to the
    /// refused step and the result. Paths and ids are replaced.
    const REFUSED_EDIT: &str = r#"{"event":"step_update","step_update":{"conversation_id":"c-2","step_index":4,"state":"ACTIVE","step_type":"tool","tool_name":"edit_file","tool_info":{"name":"edit_file","parameters":{"Path":"/Users/demo/w/greet.py"}}}}
{"event":"step_update","step_update":{"conversation_id":"c-2","step_index":4,"state":"ERROR","step_type":"tool","tool_name":"edit_file","duration_seconds":0.059654,"tool_info":{"name":"edit_file","parameters":{"Path":"/Users/demo/w/greet.py"},"error":{"type":"TOOL_ERROR","message":"permission check failed for write_file \"/Users/demo/w/greet.py\": user denied permission for write_file(/Users/demo/w/greet.py)\nDo not attempt to circumvent this denial by rephrasing the command, using alternative tools/scripts (e.g. python, sh, curl), or accessing the same target resource. Proceed without performing this action."}}}}
{"event":"result","result":{"conversation_id":"c-2","status":"SUCCESS","response":"","duration_seconds":17.29,"num_turns":1,"usage":{"input_tokens":15354,"output_tokens":1418,"thinking_tokens":1270,"cache_read_tokens":10884,"total_tokens":16772},"denied_actions":[{"action":"write_file","display_name":"Edit"}]}}"#;

    #[test]
    fn a_refused_edit_is_a_denial_with_its_target_and_the_turn_still_ends() {
        let events: Vec<AgentEvent> = REFUSED_EDIT.lines().flat_map(parse_line).collect();
        assert_eq!(
            events,
            [
                AgentEvent::Tool {
                    id: Some("4".into()),
                    name: "edit_file".into(),
                    summary: "/Users/demo/w/greet.py".into(),
                },
                denied(Some("4"), "write_file", "/Users/demo/w/greet.py"),
                denied(None, "write_file", ""),
                AgentEvent::Done(Usage {
                    cost_usd: None,
                    input_tokens: Some(15354),
                    output_tokens: Some(1418),
                }),
            ]
        );
        // The transcript shows the two reports as one line.
        let mut transcript = crate::chat::transcript::Transcript::default();
        transcript.send("edit it".into());
        events.into_iter().for_each(|event| transcript.apply(event));
        assert_eq!(transcript.items.len(), 4, "{:?}", transcript.items);
    }

    /// A real accept-edits turn that was asked to run `touch made.txt`.
    /// The file was not made, yet the step ends in `DONE`.
    const REFUSED_COMMAND: &str = r#"{"event":"step_update","step_update":{"conversation_id":"c-3","step_index":6,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"touch made.txt"}}}}
{"event":"step_update","step_update":{"conversation_id":"c-3","step_index":6,"state":"DONE","step_type":"tool","tool_name":"run_command","duration_seconds":0.373523,"tool_info":{"name":"run_command","parameters":{"CommandLine":"touch made.txt"}}}}
{"event":"result","result":{"conversation_id":"c-3","status":"SUCCESS","response":"","duration_seconds":10.23,"num_turns":1,"usage":{"input_tokens":16890,"output_tokens":387,"thinking_tokens":207,"cache_read_tokens":20255,"total_tokens":17277},"denied_actions":[{"action":"command","display_name":"Bash"}]}}"#;

    #[test]
    fn a_refused_command_shows_only_in_the_result() {
        let events: Vec<AgentEvent> = REFUSED_COMMAND.lines().flat_map(parse_line).collect();
        assert_eq!(events.len(), 3);
        assert_eq!(events[1], denied(None, "command", ""));
        assert!(matches!(events[2], AgentEvent::Done(_)));
    }

    #[test]
    fn a_failed_turn_says_why_and_other_lines_are_kept_or_ignored() {
        // Real: an unknown `--model`. The list of models is cut short.
        let model = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"invalid model selection (--model \"no-such-model-x\" --effort \"\"): model no-such-model-x is not recognized as a known model or custom model in settings\nAvailable models:\n  Gemini 4 Neon (High)","duration_seconds":0,"num_turns":0,"usage":{"input_tokens":0,"output_tokens":0,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":0},"finished_reason":"error"}}"#;
        let [AgentEvent::Error(said)] = &parse_line(model)[..] else {
            panic!("an unknown model must be one error");
        };
        assert!(said.starts_with("invalid model selection"));
        assert_eq!(
            crate::chat::failure::cause(said),
            Some(crate::chat::failure::Cause::Model)
        );
        // Real: an unknown `--conversation`.
        let resume = r#"{"event":"result","result":{"conversation_id":"c-0","status":"ERROR","response":"","error":"conversation \"c-0\" not found","duration_seconds":8.1417e-05,"num_turns":0,"usage":{"input_tokens":0,"output_tokens":0,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":0},"finished_reason":"error"}}"#;
        assert_eq!(
            parse_line(resume),
            [AgentEvent::Error("conversation \"c-0\" not found".into())]
        );
        // Not seen in a real run: a failure with no words.
        let bare = r#"{"event":"result","result":{"status":"TIMEOUT"}}"#;
        assert_eq!(
            parse_line(bare),
            [AgentEvent::Error("The turn ended with TIMEOUT".into())]
        );
        // Not seen in a real run: a tool error that is not a refusal.
        let broken = r#"{"event":"step_update","step_update":{"step_index":2,"state":"ERROR","step_type":"tool","tool_name":"read_file","tool_info":{"error":{"type":"TOOL_ERROR","message":"no such file\nmore"}}}}"#;
        assert_eq!(
            parse_line(broken),
            [AgentEvent::Note("no such file".into())]
        );
        assert_eq!(parse_line(r#"{"event":"heartbeat"}"#), []);
        assert_eq!(parse_line("  "), []);
        assert_eq!(
            parse_line("Fetching available models..."),
            [AgentEvent::Note("Fetching available models...".into())]
        );
    }
}
