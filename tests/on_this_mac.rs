//! Starts a stand-in agent through the check a chat held to this Mac uses,
//! against a stand-in Ollama on a loopback port.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const CLOUD: &str = r#"{"models":[{"name":"mine:1b","remote_host":"https://ollama.com:443"}]}"#;
const LOCAL: &str = r#"{"models":[{"name":"mine:1b"}]}"#;

/// Answers one request for the list, then closes.
fn ollama(list: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback port");
    let address = listener.local_addr().expect("address").to_string();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("one request");
        let mut reader = BufReader::new(socket.try_clone().expect("socket"));
        let mut line = String::new();
        while reader.read_line(&mut line).expect("header") > 2 {
            line.clear();
        }
        let length = list.len();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{list}"
        )
        .expect("reply");
    });
    address
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the stand-in through the check. It repeats what it is typed.
fn send(name: &str, host: &str, agent: &str, model: &str, project_file: Option<&str>) -> Output {
    let root = std::env::temp_dir().join(format!("krang-stay-{name}-{}", std::process::id()));
    let folder = Folder(root.clone());
    std::fs::create_dir_all(root.join("project/.git")).expect("project");
    if let Some(file) = project_file {
        let file = root.join("project").join(file);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("settings folder");
        std::fs::write(file, "{}").expect("settings");
    }
    let program = folder.0.join("agent");
    std::fs::write(&program, "#!/bin/sh\nread said\necho \"$1 got $said\"\n").expect("stand-in");
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).expect("mode");
    let mut child = Command::new(env!("CARGO_BIN_EXE_krang-desktop"))
        .args(["--on-this-mac", agent, model])
        .arg(&program)
        .arg("it")
        .current_dir(root.join("project"))
        .env("HOME", &root)
        .env("OLLAMA_HOST", host)
        .env("KRANG_QWEN_MODEL", "mine:1b")
        .env_remove("XDG_CONFIG_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the check");
    // A refusal may close the pipe first.
    let _ = child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"the figures\n");
    child.wait_with_output().expect("collect")
}

#[test]
fn a_model_ollama_runs_itself_gets_the_message() {
    let sent = send("local", &ollama(LOCAL), "local", "mine:1b", None);
    assert_eq!(
        String::from_utf8_lossy(&sent.stdout),
        "it got the figures\n"
    );
    assert!(sent.status.success());
}

#[test]
fn nothing_is_sent_when_the_model_is_not_shown_to_be_here() {
    let closed = TcpListener::bind("127.0.0.1:0").expect("port");
    let nobody = closed.local_addr().expect("address").to_string();
    drop(closed);
    let settings = Some(".qwen/settings.json");
    for (name, host, agent, model, file, why) in [
        (
            "cloud",
            ollama(CLOUD),
            "local",
            "mine:1b",
            None,
            "passes mine:1b on",
        ),
        ("qwen", ollama(CLOUD), "qwen", "", None, "passes mine:1b on"),
        (
            "gone",
            ollama(LOCAL),
            "local",
            "other:1b",
            None,
            "does not list",
        ),
        ("off", nobody, "local", "mine:1b", None, "Ollama"),
        ("own", ollama(LOCAL), "qwen", "", settings, "has its own"),
        (
            "away",
            String::from("models.example.com:11434"),
            "local",
            "mine:1b",
            None,
            "another machine",
        ),
        (
            "hosted",
            String::new(),
            "claude",
            "",
            None,
            "not a model on this Mac",
        ),
    ] {
        let sent = send(name, &host, agent, model, file);
        let said = String::from_utf8_lossy(&sent.stderr);
        assert!(
            said.contains(why) && said.contains("Nothing was sent."),
            "{name}: {said}"
        );
        assert_eq!(sent.status.code(), Some(1), "{name}");
        assert!(sent.stdout.is_empty(), "{name}: the agent ran");
    }
}
