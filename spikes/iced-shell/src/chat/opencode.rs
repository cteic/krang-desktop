//! OpenCode's headless mode, `opencode run --format json`. Each line is one
//! event: `step_start`, `tool_use`, `text`, `step_finish` or `error`. Read
//! from `opencode` 1.19.6 on 15 December 2026.
//!
//! OpenCode takes its model and provider from its own config, so this app
//! does not point it at Ollama. Whether a chat stays on this machine is
//! read from that config, see `harness::runs_here`.

use serde_json::Value;

use super::claude::summarise_tool_input;
use super::event::{AgentEvent, Line, Usage, parse_json_line, str_at};
use super::{Mode, RunRequest};

/// The arguments for one message. The prompt goes on standard input.
///
/// Read only is OpenCode's own `plan` agent, which refuses every edit
/// outside its plan folder. Edit is its `build` agent, which follows the
/// permission rules in the person's OpenCode config: with none it runs
/// shell commands unasked. Nothing passes `--auto`, so a tool the config
/// sets to `ask` is refused.
pub fn args(request: &RunRequest) -> Vec<String> {
    let agent = match request.mode {
        Mode::ReadOnly => "plan",
        Mode::Edit => "build",
    };
    let mut args: Vec<String> = ["run", "--format", "json", "--agent", agent]
        .map(String::from)
        .to_vec();
    if let Some(session) = &request.session_id {
        args.extend(["--session".into(), session.clone()]);
    }
    if let Some(model) = &request.model {
        args.extend(["--model".into(), model.clone()]);
    }
    args
}

/// What one model call used. A turn is one call for each step, and each
/// step reports its own tokens, so the steps add up to the turn.
fn usage(part: &Value) -> Usage {
    let tokens = |key: &str| {
        part.pointer(&format!("/tokens/{key}"))
            .and_then(Value::as_u64)
    };
    Usage {
        // The CLI prints 0 for a model it has no price for.
        cost_usd: part.get("cost").and_then(Value::as_f64),
        input_tokens: tokens("input"),
        output_tokens: tokens("output"),
    }
}

/// A tool call is reported once, when it has ended.
fn tool_events(part: &Value) -> Vec<AgentEvent> {
    let Some(name) = str_at(part, "tool") else {
        return Vec::new();
    };
    let mut events = vec![AgentEvent::Tool {
        id: str_at(part, "callID").map(String::from),
        name: name.to_string(),
        summary: part
            .pointer("/state/input")
            .map(summarise_tool_input)
            .unwrap_or_default(),
    }];
    if part.pointer("/state/status").and_then(Value::as_str) == Some("error")
        && let Some(message) = part.pointer("/state/error").and_then(Value::as_str)
    {
        events.push(AgentEvent::Note(message.to_string()));
    }
    events
}

fn error_message(error: &Value) -> String {
    let said = error
        .pointer("/data/message")
        .and_then(Value::as_str)
        .or_else(|| str_at(error, "message"))
        .filter(|text| !text.trim().is_empty());
    match (said, str_at(error, "name")) {
        (Some(said), _) => said.trim().to_string(),
        (None, Some(name)) => format!("OpenCode reported {name}"),
        (None, None) => String::from("OpenCode reported an error"),
    }
}

/// Reads one line. An event this does not know gives no events.
pub fn parse_line(line: &str) -> Vec<AgentEvent> {
    let value = match parse_json_line(line) {
        Line::Blank => return Vec::new(),
        Line::Note(note) => return vec![note],
        Line::Json(value) => value,
    };
    let part = value.get("part");
    match str_at(&value, "type") {
        // Every event names the session. The first step is where it is kept.
        Some("step_start") => str_at(&value, "sessionID")
            .map(|id| vec![AgentEvent::Session(id.to_string())])
            .unwrap_or_default(),
        // A text part comes whole, when it is finished, not in pieces.
        Some("text") => part
            .and_then(|part| str_at(part, "text"))
            .filter(|text| !text.is_empty())
            .map(|text| vec![AgentEvent::TextDelta(text.to_string())])
            .unwrap_or_default(),
        Some("tool_use") => part.map(tool_events).unwrap_or_default(),
        Some("step_finish") => part
            .map(|part| vec![AgentEvent::Done(usage(part))])
            .unwrap_or_default(),
        Some("error") => vec![AgentEvent::Error(
            value
                .get("error")
                .map(error_message)
                .unwrap_or_else(|| String::from("OpenCode reported an error")),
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
    fn read_only_is_the_plan_agent_and_nothing_approves_itself() {
        assert_eq!(
            args(&request(Mode::ReadOnly, None, None)),
            ["run", "--format", "json", "--agent", "plan"]
        );
        let edit = args(&request(Mode::Edit, Some("ses_1"), Some("ollama/demo:7b")));
        assert_eq!(
            edit,
            [
                "run",
                "--format",
                "json",
                "--agent",
                "build",
                "--session",
                "ses_1",
                "--model",
                "ollama/demo:7b"
            ]
        );
        assert!(!edit.iter().any(|arg| arg == "--auto"));
    }

    /// A real turn from 1.19.6 on a local model, with the paths and ids
    /// replaced and the tool's output cut short.
    const TURN: &str = r##"{"type":"step_start","timestamp":1797334911407,"sessionID":"ses_demo1","part":{"id":"prt_1","messageID":"msg_1","sessionID":"ses_demo1","snapshot":"0000000000000000000000000000000000000001","type":"step-start"}}
{"type":"tool_use","timestamp":1797334916199,"sessionID":"ses_demo1","part":{"type":"tool","tool":"read","callID":"call_demo1","state":{"status":"completed","input":{"filePath":"/Users/demo/shop/README.md"},"output":"<path>/Users/demo/shop/README.md</path>\n<type>file</type>\n<content>\n1: # Demo shop\n</content>","metadata":{"preview":"# Demo shop","truncated":false,"loaded":[]},"title":"README.md","time":{"start":1797334916068,"end":1797334916192}},"id":"prt_2","sessionID":"ses_demo1","messageID":"msg_1"}}
{"type":"step_finish","timestamp":1797334916868,"sessionID":"ses_demo1","part":{"id":"prt_3","reason":"tool-calls","snapshot":"0000000000000000000000000000000000000001","messageID":"msg_1","sessionID":"ses_demo1","type":"step-finish","tokens":{"total":21509,"input":21425,"output":84,"reasoning":0,"cache":{"write":0,"read":0}},"cost":0}}
{"type":"step_start","timestamp":1797334918953,"sessionID":"ses_demo1","part":{"id":"prt_4","messageID":"msg_2","sessionID":"ses_demo1","snapshot":"0000000000000000000000000000000000000001","type":"step-start"}}
{"type":"text","timestamp":1797334920674,"sessionID":"ses_demo1","part":{"id":"prt_5","messageID":"msg_2","sessionID":"ses_demo1","type":"text","text":"This is a demo repository that simulates a shop.","time":{"start":1797334918946,"end":1797334920639}}}
{"type":"step_finish","timestamp":1797334921101,"sessionID":"ses_demo1","part":{"id":"prt_6","reason":"stop","snapshot":"0000000000000000000000000000000000000001","messageID":"msg_2","sessionID":"ses_demo1","type":"step-finish","tokens":{"total":21620,"input":21594,"output":26,"reasoning":0,"cache":{"write":0,"read":0}},"cost":0}}"##;

    #[test]
    fn a_turn_gives_the_session_the_tool_the_text_and_each_steps_tokens() {
        let events: Vec<AgentEvent> = TURN.lines().flat_map(parse_line).collect();
        let step = |input, output| {
            AgentEvent::Done(Usage {
                cost_usd: Some(0.0),
                input_tokens: Some(input),
                output_tokens: Some(output),
            })
        };
        assert_eq!(
            events,
            [
                AgentEvent::Session("ses_demo1".into()),
                AgentEvent::Tool {
                    id: Some("call_demo1".into()),
                    name: "read".into(),
                    summary: "/Users/demo/shop/README.md".into(),
                },
                step(21425, 84),
                AgentEvent::Session("ses_demo1".into()),
                AgentEvent::TextDelta("This is a demo repository that simulates a shop.".into()),
                step(21594, 26),
            ]
        );
    }

    #[test]
    fn a_failed_turn_says_what_opencode_said_and_other_lines_are_kept_or_ignored() {
        // Real: a model name the provider does not have. Exit code 1.
        let failed = r#"{"type":"error","timestamp":1797334341570,"sessionID":"ses_demo2","error":{"name":"UnknownError","data":{"message":"Unexpected server error. Check server logs for details.","ref":"err_00000001"}}}"#;
        assert_eq!(
            parse_line(failed),
            [AgentEvent::Error(
                "Unexpected server error. Check server logs for details.".into()
            )]
        );
        // Not seen in a real run: an error with a name and no message.
        let bare = r#"{"type":"error","error":{"name":"ProviderAuthError"}}"#;
        assert_eq!(
            parse_line(bare),
            [AgentEvent::Error(
                "OpenCode reported ProviderAuthError".into()
            )]
        );
        // Real: the config sets `bash` to `ask`, and headless that is a no.
        let refused = r#"{"type":"tool_use","timestamp":1797336484200,"sessionID":"ses_demo3","part":{"type":"tool","tool":"bash","callID":"call_demo2","state":{"status":"error","input":{"command":"git status --short"},"error":"The user rejected permission to use this specific tool call.","time":{"start":1797336483685,"end":1797336484195}},"sessionID":"ses_demo3","messageID":"msg_3"}}"#;
        assert_eq!(
            parse_line(refused),
            [
                AgentEvent::Tool {
                    id: Some("call_demo2".into()),
                    name: "bash".into(),
                    summary: "git status --short".into(),
                },
                AgentEvent::Note(
                    "The user rejected permission to use this specific tool call.".into()
                ),
            ]
        );
        assert_eq!(parse_line(r#"{"type":"reasoning","part":{}}"#), []);
        assert_eq!(parse_line("  "), []);
        assert_eq!(
            parse_line("not an event"),
            [AgentEvent::Note("not an event".into())]
        );
    }
}
