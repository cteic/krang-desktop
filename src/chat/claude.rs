//! Claude Code's `--output-format stream-json`, as the current app reads it.

use serde_json::Value;

use super::event::{AgentEvent, Line, Outcome, Usage, one_line, parse_json_line, str_at};
use super::{KD_SAFE_TOOLS, KD_SERVER, Mode, RunRequest};

/// The input fields that say most about a tool call, most telling first.
const SUMMARY_KEYS: [&str; 9] = [
    "file_path",
    "path",
    "notebook_path",
    "command",
    "pattern",
    "url",
    "query",
    "description",
    "prompt",
];

const DENIED_TOOLS: [&str; 2] = ["Read(.obsidian/**)", "Read(**/.obsidian/**)"];
const EDIT_ALLOWED_TOOLS: [&str; 4] = [
    "Bash(kd node:*)",
    "Bash(kd relate:*)",
    "Bash(kd types:*)",
    "Bash(kd nodes:*)",
];

/// The arguments for one message. The prompt goes on standard input.
pub fn args(request: &RunRequest) -> Vec<String> {
    let permission = match request.mode {
        Mode::ReadOnly => "plan",
        Mode::Edit => "acceptEdits",
    };
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-mode",
        permission,
    ]
    .map(String::from)
    .to_vec();
    if let Some(model) = &request.model {
        args.extend(["--model".into(), model.clone()]);
    }
    if !request.trusted {
        // Print mode skips the workspace trust question, so this stands in
        // for it: the directory's own settings stay out until the person says yes.
        args.extend(["--setting-sources".into(), "user".into()]);
    }
    // Plan mode refuses every MCP tool, allowed or not, so a read-only chat
    // gets no `kd` server: it would only cost the tool list's tokens.
    let kd = request.kd.as_ref().filter(|_| request.mode == Mode::Edit);
    if let Some(kd) = kd {
        args.extend(["--mcp-config".into(), kd.mcp_config()]);
    }
    if kd.is_some_and(|kd| !kd.safe) {
        // What edit mode would refuse goes to the person in the pane
        // instead, one tool call at a time. The tool is not among the
        // allowed ones below, so the model cannot answer for the person.
        args.extend(["--permission-prompt-tool".into(), permit_tool()]);
    }
    args.push("--disallowedTools".into());
    args.extend(DENIED_TOOLS.map(String::from));
    let mut allowed: Vec<String> = Vec::new();
    if request.mode == Mode::Edit {
        allowed.extend(EDIT_ALLOWED_TOOLS.map(String::from));
    }
    if let Some(kd) = kd {
        // Only the tools that show things run without a question. In print
        // mode a question is a no, so `kd_term` and `kd_chat` stay as
        // guarded as Claude's own shell.
        allowed.extend(
            KD_SAFE_TOOLS
                .iter()
                .filter(|tool| kd.tools().contains(tool))
                .map(|tool| format!("mcp__{KD_SERVER}__{tool}")),
        );
    }
    if !allowed.is_empty() {
        // The flag takes every word up to the next flag, so it goes last but for `--resume`.
        args.push("--allowedTools".into());
        args.extend(allowed);
    }
    if let Some(session) = &request.session_id {
        args.extend(["--resume".into(), session.clone()]);
    }
    args
}

/// Claude Code's name for the tool that asks the person: `mcp__kd__kd_permit`.
pub fn permit_tool() -> String {
    format!("mcp__{KD_SERVER}__{}", crate::kd::mcp::PERMIT_TOOL)
}

/// One line that says what a tool was asked to do, such as a file path.
pub fn summarise_tool_input(input: &Value) -> String {
    let Some(record) = input.as_object() else {
        return input.as_str().map(one_line).unwrap_or_default();
    };
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .map(one_line)
    };
    SUMMARY_KEYS
        .iter()
        .find_map(|key| record.get(*key).and_then(text))
        .or_else(|| record.values().find_map(text))
        .unwrap_or_else(|| {
            if record.is_empty() {
                String::new()
            } else {
                one_line(&input.to_string())
            }
        })
}

fn stream_events(value: &Value) -> Vec<AgentEvent> {
    let Some(event) = value.get("event") else {
        return Vec::new();
    };
    match str_at(event, "type") {
        Some("content_block_delta") => {
            let delta = event.get("delta");
            let is_text = delta.and_then(|delta| str_at(delta, "type")) == Some("text_delta");
            match delta.and_then(|delta| str_at(delta, "text")) {
                Some(text) if is_text && !text.is_empty() => {
                    vec![AgentEvent::TextDelta(text.to_string())]
                }
                _ => Vec::new(),
            }
        }
        Some("content_block_start") => {
            let Some(block) = event.get("content_block") else {
                return Vec::new();
            };
            match (str_at(block, "type"), str_at(block, "name")) {
                (Some("tool_use"), Some(name)) => vec![AgentEvent::Tool {
                    id: str_at(block, "id").map(String::from),
                    name: name.to_string(),
                    summary: String::new(),
                }],
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

fn permission(id: Option<&str>, tool: &str, target: String, outcome: Outcome) -> AgentEvent {
    AgentEvent::Permission {
        id: id.map(String::from),
        tool: tool.to_string(),
        target,
        outcome,
    }
}

/// A tool result says who decided it could run. Only a yes from whoever
/// answers Claude's questions is worth a line: the mode's own yes is every
/// ordinary tool call, and a no is reported by the two events below.
fn answered_events(value: &Value) -> Vec<AgentEvent> {
    let Some(results) = value.get("tool_result_meta").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter(|meta| {
            let at = |key: &str| meta.pointer(&format!("/permission_decision/{key}"));
            at("decision").and_then(Value::as_str) == Some("accept")
                && at("source")
                    .and_then(Value::as_str)
                    .is_some_and(|source| source.starts_with("user"))
        })
        .map(|meta| permission(str_at(meta, "id"), "", String::new(), Outcome::Allowed))
        .collect()
}

/// The tool calls the result lists as refused, with what each was asked.
fn denial_events(value: &Value) -> Vec<AgentEvent> {
    value
        .get("permission_denials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|denial| {
            Some(permission(
                str_at(denial, "tool_use_id"),
                str_at(denial, "tool_name")?,
                denial
                    .get("tool_input")
                    .map(summarise_tool_input)
                    .unwrap_or_default(),
                Outcome::Denied,
            ))
        })
        .collect()
}

fn assistant_events(value: &Value) -> Vec<AgentEvent> {
    let Some(content) = value.pointer("/message/content").and_then(Value::as_array) else {
        return Vec::new();
    };
    // Claude Code writes an API failure as a message of its own. The
    // result repeats it, and the transcript keeps one of the two.
    let failed = value.get("is_api_error_message").and_then(Value::as_bool) == Some(true);
    content
        .iter()
        .filter_map(|block| match str_at(block, "type")? {
            "text" if failed => str_at(block, "text")
                .filter(|text| !text.is_empty())
                .map(|text| AgentEvent::Error(text.to_string())),
            "text" => str_at(block, "text")
                .filter(|text| !text.is_empty())
                .map(|text| AgentEvent::Text(text.to_string())),
            "tool_use" => Some(AgentEvent::Tool {
                id: str_at(block, "id").map(String::from),
                name: str_at(block, "name")?.to_string(),
                summary: block
                    .get("input")
                    .map(summarise_tool_input)
                    .unwrap_or_default(),
            }),
            _ => None,
        })
        .collect()
}

fn result_events(value: &Value) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    if let Some(session) = str_at(value, "session_id") {
        events.push(AgentEvent::Session(session.to_string()));
    }
    events.extend(denial_events(value));
    let subtype = str_at(value, "subtype");
    let is_error = value.get("is_error").and_then(Value::as_bool) == Some(true);
    if is_error || subtype.is_some_and(|subtype| subtype != "success") {
        let errors: Vec<&str> = value
            .get("errors")
            .and_then(Value::as_array)
            .map(|errors| errors.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let detail = if errors.is_empty() {
            str_at(value, "result").unwrap_or("").to_string()
        } else {
            errors.join("\n")
        };
        let message = if detail.is_empty() {
            subtype.unwrap_or("The run failed").to_string()
        } else {
            detail
        };
        events.push(AgentEvent::Error(message));
    } else {
        let usage = value.get("usage");
        let tokens = |key: &str| {
            usage
                .and_then(|usage| usage.get(key))
                .and_then(Value::as_u64)
        };
        let input = [
            tokens("input_tokens"),
            tokens("cache_read_input_tokens"),
            tokens("cache_creation_input_tokens"),
        ]
        .into_iter()
        .flatten()
        .reduce(|a, b| a + b);
        events.push(AgentEvent::Done(Usage {
            cost_usd: value.get("total_cost_usd").and_then(Value::as_f64),
            input_tokens: input,
            output_tokens: tokens("output_tokens"),
        }));
    }
    events
}

/// Reads one line. An event type this does not know, or a known one with an
/// unexpected shape, gives no events.
pub fn parse_line(line: &str) -> Vec<AgentEvent> {
    let value = match parse_json_line(line) {
        Line::Blank => return Vec::new(),
        Line::Note(note) => return vec![note],
        Line::Json(value) => value,
    };
    match str_at(&value, "type") {
        Some("system") if str_at(&value, "subtype") == Some("init") => str_at(&value, "session_id")
            .map(|id| vec![AgentEvent::Session(id.to_string())])
            .unwrap_or_default(),
        // The mode refused a tool call, as print mode does for anything
        // it would otherwise ask about.
        Some("system") if str_at(&value, "subtype") == Some("permission_denied") => {
            str_at(&value, "tool_name")
                .map(|tool| {
                    vec![permission(
                        str_at(&value, "tool_use_id"),
                        tool,
                        String::new(),
                        Outcome::Denied,
                    )]
                })
                .unwrap_or_default()
        }
        Some("stream_event") => stream_events(&value),
        Some("assistant") => assistant_events(&value),
        Some("user") => answered_events(&value),
        Some("result") => result_events(&value),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_edit_chat_gets_kd_and_only_its_safe_tools_run_unasked() {
        let link = crate::chat::KdLink {
            cli: String::from("/run/kd"),
            safe: false,
        };
        let read_only = RunRequest {
            kd: Some(link.clone()),
            ..request(Mode::ReadOnly, None, true)
        };
        assert!(!args(&read_only).iter().any(|arg| arg == "--mcp-config"));
        let edit = RunRequest {
            kd: Some(link),
            ..request(Mode::Edit, None, true)
        };
        let args = args(&edit);
        assert!(args.iter().any(|arg| arg == "--mcp-config"));
        assert!(args.iter().any(|arg| arg == "mcp__kd__kd_view"));
        assert!(!args.iter().any(|arg| arg.contains("kd_term")));
    }

    #[test]
    fn only_an_edit_chat_asks_the_person_and_the_model_cannot_answer_for_them() {
        let link = |safe| crate::chat::KdLink {
            cli: String::from("/run/kd"),
            safe,
        };
        let with = |mode, kd| RunRequest {
            kd,
            ..request(mode, Some("s1"), true)
        };
        let edit = args(&with(Mode::Edit, Some(link(false))));
        let flag = edit
            .iter()
            .position(|arg| arg == "--permission-prompt-tool");
        assert_eq!(
            flag.and_then(|at| edit.get(at + 1)).map(String::as_str),
            Some("mcp__kd__kd_permit")
        );
        // The tool is named once, as the flag's value: never among the
        // tools that run unasked, which is every word after `--allowedTools`.
        let allowed = edit.iter().position(|arg| arg == "--allowedTools");
        assert!(flag < allowed, "{edit:?}");
        assert_eq!(
            edit.iter().filter(|arg| arg.contains("kd_permit")).count(),
            1
        );
        assert!(!crate::chat::KD_ALL_TOOLS.contains(&crate::kd::mcp::PERMIT_TOOL));
        // A read-only chat, a chat with no `kd` socket and a link whose
        // secret only shows things are as they were: nothing to ask with.
        for request in [
            with(Mode::ReadOnly, Some(link(false))),
            with(Mode::ReadOnly, None),
            with(Mode::Edit, None),
            with(Mode::Edit, Some(link(true))),
        ] {
            let args = args(&request);
            assert!(
                !args
                    .iter()
                    .any(|arg| arg.contains("permi") && arg != "--permission-mode")
            );
        }
        // No flag that answers every question with a yes is ever passed.
        for arg in edit {
            assert!(!arg.contains("skip-permissions") && arg != "bypassPermissions");
        }
    }

    fn request(mode: Mode, session: Option<&str>, trusted: bool) -> RunRequest {
        RunRequest {
            mode,
            directory: None,
            session_id: session.map(String::from),
            trusted,
            kd: None,
            model: None,
        }
    }

    #[test]
    fn a_chosen_model_is_asked_for_and_survives_a_resume() {
        let chosen = RunRequest {
            model: Some(String::from("haiku")),
            ..request(Mode::Edit, Some("s1"), true)
        };
        let args = args(&chosen);
        let at = args.iter().position(|arg| arg == "--model");
        assert_eq!(
            at.and_then(|at| args.get(at + 1)).map(String::as_str),
            Some("haiku")
        );
        // `--allowedTools` takes every word up to the next flag.
        let allowed = args.iter().position(|arg| arg == "--allowedTools");
        assert!(at < allowed, "{args:?}");
        assert!(args.ends_with(&[String::from("--resume"), String::from("s1")]));
        assert!(!super::args(&request(Mode::Edit, None, true)).contains(&String::from("--model")));
    }

    #[test]
    fn a_first_untrusted_read_only_message() {
        assert_eq!(
            args(&request(Mode::ReadOnly, None, false)).join(" "),
            "-p --output-format stream-json --verbose --include-partial-messages --permission-mode plan \
             --setting-sources user --disallowedTools Read(.obsidian/**) Read(**/.obsidian/**)"
        );
    }

    #[test]
    fn a_follow_up_in_edit_mode_resumes_last() {
        let args = args(&request(Mode::Edit, Some("s1"), true));
        assert!(!args.contains(&"--setting-sources".to_string()));
        assert_eq!(&args[args.len() - 2..], ["--resume", "s1"]);
        assert!(args.contains(&"Bash(kd node:*)".to_string()));
    }

    #[test]
    fn reads_a_stream() {
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"abc"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","id":"t1","name":"Read"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hello"},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/a/b.md"}}]}}"#,
            r#"{"type":"result","subtype":"success","session_id":"abc","total_cost_usd":0.012,"usage":{"input_tokens":5,"cache_read_input_tokens":100,"output_tokens":7}}"#,
        ];
        let events: Vec<AgentEvent> = lines.iter().flat_map(|line| parse_line(line)).collect();
        assert_eq!(
            events,
            [
                AgentEvent::Session("abc".into()),
                AgentEvent::TextDelta("Hel".into()),
                AgentEvent::Tool {
                    id: Some("t1".into()),
                    name: "Read".into(),
                    summary: String::new()
                },
                AgentEvent::Text("Hello".into()),
                AgentEvent::Tool {
                    id: Some("t1".into()),
                    name: "Read".into(),
                    summary: "/a/b.md".into()
                },
                AgentEvent::Session("abc".into()),
                AgentEvent::Done(Usage {
                    cost_usd: Some(0.012),
                    input_tokens: Some(105),
                    output_tokens: Some(7)
                }),
            ]
        );
    }

    #[test]
    fn an_error_result_is_an_error_never_done() {
        let events = parse_line(
            r#"{"type":"result","subtype":"error_during_execution","is_error":true,"errors":["boom"]}"#,
        );
        assert_eq!(events, [AgentEvent::Error("boom".into())]);
        let events = parse_line(r#"{"type":"result","subtype":"error_max_turns"}"#);
        assert_eq!(events, [AgentEvent::Error("error_max_turns".into())]);
    }

    /// Real lines from an edit-mode turn asked to run a command the mode
    /// does not allow, cut to the fields read here. Ids are replaced.
    const REFUSED: [&str; 3] = [
        r#"{"type":"system","subtype":"permission_denied","tool_name":"Bash","tool_use_id":"toolu_01","decision_reason_type":"other","decision_reason":"This command requires approval","message":"This command requires approval","session_id":"s-1"}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"This command requires approval","is_error":true,"tool_use_id":"toolu_01"}]},"session_id":"s-1","tool_use_result":"Error: This command requires approval","tool_result_meta":[{"id":"toolu_01","non_execution_kind":"user-rejected","permission_decision":{"decision":"reject","source":"config"}}]}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"session_id":"s-1","total_cost_usd":0.1,"usage":{"input_tokens":8,"output_tokens":300},"permission_denials":[{"tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{"command":"python3 -c \"open(\\\"made.txt\\\",\\\"w\\\").write(\\\"1\\\")\"","description":"Run the given python3 one-liner to write made.txt"}}],"terminal_reason":"completed"}"#,
    ];

    #[test]
    fn a_refused_tool_is_a_denial_when_it_happens_and_again_in_the_result() {
        let events: Vec<AgentEvent> = REFUSED.iter().flat_map(|line| parse_line(line)).collect();
        let command = r#"python3 -c "open(\"made.txt\",\"w\").write(\"1\")""#;
        assert_eq!(
            events[..3],
            [
                permission(Some("toolu_01"), "Bash", String::new(), Outcome::Denied),
                AgentEvent::Session("s-1".into()),
                permission(Some("toolu_01"), "Bash", command.into(), Outcome::Denied),
            ]
        );
        assert!(matches!(events[3], AgentEvent::Done(_)));
        let mut transcript = crate::chat::transcript::Transcript::default();
        transcript.send("run it".into());
        events.into_iter().for_each(|event| transcript.apply(event));
        let denials = transcript
            .items
            .iter()
            .filter(|item| matches!(item, crate::chat::transcript::Item::Permission { .. }))
            .count();
        assert_eq!(denials, 1);
    }

    #[test]
    fn a_yes_from_whoever_answers_is_kept_and_the_modes_own_yes_is_not() {
        // Real: a tool result after a permission prompt tool said allow.
        let asked = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_02","type":"tool_result","content":"(Bash completed with no output)","is_error":false}]},"tool_result_meta":[{"id":"toolu_02","permission_decision":{"decision":"accept","source":"user_temporary"}}]}"#;
        assert_eq!(
            parse_line(asked),
            [permission(
                Some("toolu_02"),
                "",
                String::new(),
                Outcome::Allowed
            )]
        );
        // Real: an edit that accept-edits mode let through by itself.
        let mode = r#"{"type":"user","message":{"role":"user","content":[]},"tool_result_meta":[{"id":"toolu_03","permission_decision":{"decision":"accept","source":"config","reason_type":"mode"}}]}"#;
        assert!(parse_line(mode).is_empty());
    }

    #[test]
    fn an_unknown_model_is_one_error_not_a_reply() {
        // Real lines for `--model no-such-model-x`, cut to the fields read.
        let said = "There's an issue with the selected model (no-such-model-x). It may not exist or you may not have access to it. Run --model to pick a different model.";
        let message = serde_json::json!({"type":"assistant","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":said}]},"error":"model_not_found","is_api_error_message":true,"api_error_status":404});
        let result = serde_json::json!({"type":"result","subtype":"success","is_error":true,"api_error_status":404,"result":said,"permission_denials":[],"terminal_reason":"api_error"});
        let mut transcript = crate::chat::transcript::Transcript::default();
        transcript.send("hi".into());
        for line in [message.to_string(), result.to_string()] {
            for event in parse_line(&line) {
                assert_eq!(event, AgentEvent::Error(said.into()));
                transcript.apply(event);
            }
        }
        assert_eq!(transcript.items.len(), 2);
        // Real: `--resume` with an id that names no conversation.
        let resume = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":null,"errors":["No conversation found with session ID: s-0"],"permission_denials":[],"num_turns":0}"#;
        assert_eq!(
            parse_line(resume),
            [AgentEvent::Error(
                "No conversation found with session ID: s-0".into()
            )]
        );
    }

    #[test]
    fn unreadable_and_unknown_lines() {
        assert_eq!(
            parse_line("not json"),
            [AgentEvent::Note("not json".into())]
        );
        assert!(parse_line(r#"{"type":"user"}"#).is_empty());
        assert!(parse_line(r#"{"type":"rate_limit_event"}"#).is_empty());
        assert!(parse_line(r#"{"type":"assistant","message":{}}"#).is_empty());
        assert!(parse_line("   ").is_empty());
    }

    #[test]
    fn tool_summaries() {
        let input: Value = serde_json::json!({"command": "ls -la\n  /tmp"});
        assert_eq!(summarise_tool_input(&input), "ls -la /tmp");
        assert_eq!(
            summarise_tool_input(&serde_json::json!({"other": "x"})),
            "x"
        );
        assert_eq!(
            summarise_tool_input(&serde_json::json!({"n": 1})),
            r#"{"n":1}"#
        );
        assert_eq!(summarise_tool_input(&serde_json::json!({})), "");
    }
}
