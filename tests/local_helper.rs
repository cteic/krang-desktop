//! Sends fake Ollama replies to the same executable path the Local pane uses.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

static NEXT_STORE: AtomicU64 = AtomicU64::new(0);
const PROMPT: &str = "A synthetic Local-pane prompt";
const MODEL: &str = "imported-model:latest";
const TIMEOUT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(10);

struct Store(PathBuf);

impl Store {
    fn new() -> Self {
        let n = NEXT_STORE.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("krang-local-test-{}-{n}", std::process::id()));
        std::fs::create_dir(&path).expect("new test store");
        Self(path)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(address: &str, store: &Store, resume: Option<&str>, model: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_krang-desktop"));
    command.arg("--local-agent");
    if let Some(id) = resume {
        command.args(["--resume", id]);
    }
    if let Some(tag) = model {
        command.args(["--model", tag]);
    }
    let mut child = command
        .env("OLLAMA_HOST", address)
        .env("KRANG_LOCAL_MODEL", MODEL)
        .env("KRANG_STATE_DIR", &store.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("run the Local helper");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(PROMPT.as_bytes())
        .expect("write prompt");
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if child.try_wait().expect("poll Local helper").is_some() {
            return child
                .wait_with_output()
                .expect("collect Local helper events");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the Local helper did not exit in {TIMEOUT:?}");
        }
        std::thread::sleep(POLL);
    }
}

fn with_reply(status: &str, body: &str, store: &Store) -> (String, Output) {
    with_bytes(status, body.as_bytes(), store, None, None)
}

fn with_bytes(
    status: &str,
    body: &[u8],
    store: &Store,
    resume: Option<&str>,
    selected_model: Option<&str>,
) -> (String, Output) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback fixture");
    let address = listener.local_addr().expect("fixture address").to_string();
    listener.set_nonblocking(true).expect("nonblocking fixture");
    std::thread::scope(|scope| {
        let server = scope.spawn(|| {
            let deadline = Instant::now() + TIMEOUT;
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline =>
                    {
                        std::thread::sleep(POLL);
                    }
                    Err(error) => panic!("the Local helper did not connect to the fixture: {error}"),
                }
            };
            socket.set_nonblocking(false).expect("blocking fixture connection");
            socket
                .set_read_timeout(Some(TIMEOUT))
                .expect("fixture read timeout");
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).expect("HTTP request line");
            assert_eq!(line.trim(), "POST /api/chat HTTP/1.1");
            let mut length = 0;
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).expect("read HTTP header"), 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = value.trim().parse().expect("HTTP content length");
                }
            }
            let mut request = vec![0; length];
            reader.read_exact(&mut request).expect("read request body");
            let mut messages = Vec::new();
            if resume.is_some() {
                messages.extend([
                    json!({"role":"user", "content":"first question"}),
                    json!({"role":"assistant", "content":"first reply"}),
                ]);
            }
            messages.push(json!({"role":"user", "content":PROMPT}));
            assert_eq!(
                serde_json::from_slice::<Value>(&request).expect("JSON body"),
                json!({"model": selected_model.unwrap_or(MODEL), "stream": true, "messages": messages}),
            );
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len(),
            )
            .expect("send response headers");
            socket.write_all(body).expect("send fake Ollama reply");
        });
        let output = run(&address, store, resume, selected_model);
        server.join().expect("fixture saw the expected request");
        (address, output)
    })
}

fn events(output: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("one JSON event per line"))
        .collect()
}

fn failed(output: Output, store: &Store) -> String {
    assert_eq!(output.status.code(), Some(1));
    let events = events(&output);
    assert_eq!(events[0]["type"], "session");
    assert_eq!(events[1]["type"], "error");
    assert_eq!(events.len(), 2);
    assert!(!store.0.join("local-chats").exists());
    events[1]["message"].as_str().expect("error message").into()
}

#[test]
fn a_closed_endpoint_has_a_recovery_step_and_no_fallback() {
    let store = Store::new();
    let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a loopback port");
    let address = listener.local_addr().expect("loopback address").to_string();
    drop(listener);
    let error = failed(run(&address, &store, None, None), &store);
    assert!(error.contains(&address), "{error}");
    assert!(error.contains("Start Ollama"), "{error}");
    assert!(error.contains("does not fall back"), "{error}");
}

#[test]
fn a_missing_model_names_the_configured_tag_and_how_to_select_it() {
    let store = Store::new();
    let (address, output) = with_reply(
        "404 Not Found",
        r#"{"error":"model 'imported-model:latest' not found"}"#,
        &store,
    );
    let error = failed(output, &store);
    for clue in [&address, MODEL, "ollama list", "KRANG_LOCAL_MODEL"] {
        assert!(error.contains(clue), "{error}");
    }
}

#[test]
fn a_wrong_api_does_not_get_mistaken_for_a_missing_model() {
    let store = Store::new();
    let (address, output) = with_reply(
        "404 Not Found",
        r#"{"error":{"message":"File Not Found"}}"#,
        &store,
    );
    let error = failed(output, &store);
    for clue in [&address, "/api/chat", "OLLAMA_HOST", "/v1"] {
        assert!(error.contains(clue), "{error}");
    }
    assert!(!error.contains("KRANG_LOCAL_MODEL"), "{error}");
}

#[test]
fn an_error_status_cannot_emit_chat_text_or_save_a_turn() {
    let store = Store::new();
    let (_, output) = with_reply(
        "503 Service Unavailable",
        concat!(
            "{\"message\":{\"content\":\"Not a reply\"},\"done\":false}\n",
            "{\"done\":true}\n",
        ),
        &store,
    );
    let error = failed(output, &store);
    assert!(error.contains("HTTP 503"), "{error}");
}

#[test]
fn the_configured_local_model_still_streams_and_saves_the_chat() {
    let store = Store::new();
    let (_, output) = with_reply(
        "200 OK",
        concat!(
            "{\"message\":{\"content\":\"Local reply\"},\"done\":false}\n",
            "{\"done\":true,\"prompt_eval_count\":5,\"eval_count\":2}\n",
        ),
        &store,
    );
    assert!(output.status.success());
    let events = events(&output);
    assert_eq!(events[1], json!({"type": "delta", "text": "Local reply"}));
    assert_eq!(events[2], json!({"type": "text", "text": "Local reply"}));
    assert_eq!(
        events[3],
        json!({"type": "done", "input_tokens": 5, "output_tokens": 2})
    );
    let session = events[0]["id"].as_str().expect("session id");
    let file = store.0.join("local-chats").join(format!("{session}.json"));
    let contents = std::fs::read_to_string(file).expect("saved chat");
    assert!(contents.contains(PROMPT) && contents.contains("Local reply"));
}

fn seed_chat(store: &Store) -> (PathBuf, &'static [u8]) {
    let dir = store.0.join("local-chats");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("existing.json");
    let prior = br#"{ "messages": [
        {"role":"user","content":"first question"},
        {"role":"assistant","content":"first reply"}
    ] }"#;
    std::fs::write(&file, prior).unwrap();
    (file, prior)
}

fn incomplete_keeps_prior_turn(body: &[u8], expected_error: &str) {
    let store = Store::new();
    let (file, prior) = seed_chat(&store);
    let (_, output) = with_bytes("200 OK", body, &store, Some("existing"), None);
    assert_eq!(std::fs::read(file).unwrap(), prior);
    assert_eq!(output.status.code(), Some(1));
    let events = events(&output);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0], json!({"type":"session","id":"existing"}));
    assert_eq!(events[1]["type"], "error");
    let message = events[1]["message"].as_str().unwrap();
    assert!(message.contains(expected_error), "{message}");
}

#[test]
fn thinking_only_preserves_the_previous_conversation() {
    incomplete_keeps_prior_turn(
        b"{\"message\":{\"thinking\":\"scratch\",\"content\":\"\"},\"done\":false}\n{\"done\":true}\n",
        "no visible answer",
    );
}

#[test]
fn whitespace_only_preserves_the_previous_conversation() {
    incomplete_keeps_prior_turn(
        b"{\"message\":{\"content\":\" \\t\"},\"done\":false}\n{\"message\":{\"content\":\"\\n\"},\"done\":true}\n",
        "no visible answer",
    );
}

#[test]
fn an_unreadable_stream_is_a_read_error() {
    incomplete_keeps_prior_turn(b"{\"done\":false}\n\xff\n", "read Ollama's reply");
}

#[test]
fn an_unfinished_stream_reports_missing_completion() {
    incomplete_keeps_prior_turn(b"{\"done\":false}\n", "ended before it was done");
}

#[test]
fn thinking_is_private_and_visible_chunks_keep_their_spacing() {
    let store = Store::new();
    let body = concat!(
        "{\"message\":{\"thinking\":\"scratch\"},\"done\":false}\n",
        "{\"message\":{\"content\":\"  \"},\"done\":false}\n",
        "{\"message\":{\"content\":\"visible\",\"thinking\":\"scratch\"},\"done\":false}\n",
        "{\"message\":{\"content\":\" reply \"},\"done\":true,\"prompt_eval_count\":6,\"eval_count\":3}\n"
    );
    let (_, output) = with_reply("200 OK", body, &store);
    assert!(output.status.success());
    let events = events(&output);
    assert_eq!(events[1], json!({"type":"delta","text":"  visible"}));
    assert_eq!(events[2], json!({"type":"delta","text":" reply "}));
    assert_eq!(events[3], json!({"type":"text","text":"  visible reply "}));
    assert_eq!(
        events[4],
        json!({"type":"done","input_tokens":6,"output_tokens":3})
    );
    assert_eq!(events.len(), 5);
    let session = events[0]["id"].as_str().unwrap();
    let file = store.0.join("local-chats").join(format!("{session}.json"));
    let saved: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({"messages":[
            {"role":"user","content":PROMPT},{"role":"assistant","content":"  visible reply "}
        ]})
    );
}

#[test]
fn a_terminal_frame_can_carry_the_whole_answer() {
    let store = Store::new();
    let (_, output) = with_reply(
        "200 OK",
        r#"{"message":{"content":"terminal"},"done":true}"#,
        &store,
    );
    assert!(output.status.success());
    let events = events(&output);
    assert_eq!(events[1], json!({"type":"delta","text":"terminal"}));
    assert_eq!(events[2], json!({"type":"text","text":"terminal"}));
    assert_eq!(events[3]["type"], "done");
}

#[test]
fn the_selected_local_model_reaches_ollama_when_resuming() {
    let store = Store::new();
    let (file, _) = seed_chat(&store);
    let selected = "different-ollama-model:8b";
    let (_, output) = with_bytes(
        "200 OK",
        br#"{"message":{"content":"Selected model reply"},"done":true}"#,
        &store,
        Some("existing"),
        Some(selected),
    );
    assert!(output.status.success());
    let events = events(&output);
    assert_eq!(events[0], json!({"type":"session","id":"existing"}));
    assert_eq!(
        events[2],
        json!({"type":"text","text":"Selected model reply"})
    );
    assert_eq!(events[3]["type"], "done");
    let saved: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(
        saved["messages"],
        json!([
            {"role":"user","content":"first question"},
            {"role":"assistant","content":"first reply"},
            {"role":"user","content":PROMPT},
            {"role":"assistant","content":"Selected model reply"},
        ])
    );
}
