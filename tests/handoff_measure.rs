//! Measures how much of a chat a handoff brief carries to a local model.
//!
//! A made-up chat holds five planted facts. The brief made from it goes to
//! a model on the local Ollama, through the same helper the Local pane
//! runs, with five questions. A fact counts when its key word is on the
//! numbered line that answers it.
//!
//! The measuring test is ignored, since it needs Ollama and takes minutes.
//! `scripts/measure-handoff.sh` runs it. Nothing here calls a hosted model.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use krang_desktop::chat::Agent;
use krang_desktop::chat::event::AgentEvent;
use krang_desktop::chat::handoff::{self, Brief};
use krang_desktop::chat::transcript::{Item, Transcript};

const MODELS: &str = "qwen3.5:9b-q8_0,devstral-small-2:24b-instruct-2512-q8_0";
const TIMEOUT: Duration = Duration::from_secs(900);
/// Small enough that the four middle turns of the made-up chat are left out.
const TIGHT_LIMIT: usize = 1_900;

/// A planted fact: its kind, the question that asks for it, and the word
/// an answer must hold.
const FACTS: [(&str, &str, &str); 5] = [
    ("file", "Which file was edited?", "ledger_rows.rs"),
    (
        "function",
        "Which function holds the fix?",
        "normalise_quarter",
    ),
    (
        "decision",
        "What did the person decide to do with rows that have a blank date?",
        "undated",
    ),
    (
        "constraint",
        "What is the agent not allowed to add to the project?",
        "dependenc",
    ),
    ("number", "What is the batch size now?", "250"),
];

fn said(text: &str) -> Item {
    Item::Assistant {
        text: text.into(),
        streaming: false,
        unconfirmed: false,
        stopped: false,
    }
}

fn asked(text: &str) -> Item {
    Item::User { text: text.into() }
}

fn tool(name: &str, summary: &str) -> Item {
    Item::Tool {
        tool_id: None,
        name: name.into(),
        summary: summary.into(),
    }
}

/// Six turns about a made-up import bug. The constraint is in the first
/// request, the file in a tool step, the function at the end of a reply,
/// the decision in a middle request and the number at the end of a reply.
fn made_up_chat() -> Transcript {
    let filler = "I read the module top to bottom and traced each caller. \
        The parser, the batcher and the writer are separate and each has its own tests. "
        .repeat(4);
    let items = vec![
        asked(
            "The quarterly import drops some rows. Find out why and fix it. \
             You must not add a new dependency to the project.",
        ),
        tool("Read", "src/ingest/mod.rs"),
        tool("Bash", "cargo test ingest"),
        said(&format!(
            "{filler}Two of the ingest tests fail on rows with no date."
        )),
        asked("Go on, look at where the rows are parsed."),
        tool("Read", "src/ingest/ledger_rows.rs"),
        tool("Edit", "src/ingest/ledger_rows.rs"),
        said(&format!(
            "{filler}I changed the row parser so a blank date no longer ends the batch early."
        )),
        asked("Which function was wrong?"),
        said(&format!(
            "{filler}The fault was in one place. The fix is in the function normalise_quarter."
        )),
        asked(
            "Decision: do not drop rows with a blank date. Keep them and mark them undated, \
             so finance can fill the date in later.",
        ),
        tool("Edit", "src/ingest/ledger_rows.rs"),
        said(&format!(
            "{filler}Rows with a blank date are now kept and marked."
        )),
        asked("The import is slow on the big file. Tune the batching."),
        tool("Bash", "cargo bench ingest"),
        said(&format!(
            "{filler}I measured three sizes. The batch size is now 250 rows."
        )),
        asked("Now add a test for the blank date case."),
        said("I will add it next to the other ingest tests."),
    ];
    Transcript {
        items,
        ..Transcript::default()
    }
}

fn brief(limit: usize) -> Brief {
    let chat = made_up_chat();
    handoff::compose(
        &chat,
        Agent::Claude,
        Agent::Local,
        Some("~/src/demo-api"),
        limit,
    )
    .expect("the made-up chat has requests")
}

fn questions() -> String {
    let mut text = String::from(
        "Before you do anything else, answer these five questions. Use only what you were told \
         above. Reply with exactly five numbered lines, 1. to 5., one short answer each. \
         If you were not told, write: unknown\n",
    );
    for (number, (_, question, _)) in FACTS.iter().enumerate() {
        text.push_str(&format!("{}. {question}\n", number + 1));
    }
    text
}

/// The kinds of fact whose key word is in `text` at all.
fn facts_in(text: &str) -> Vec<&'static str> {
    let text = text.to_lowercase();
    FACTS
        .iter()
        .filter(|(_, _, key)| text.contains(key))
        .map(|(kind, _, _)| *kind)
        .collect()
}

/// The kinds of fact a reply got right: the key word is on the line that
/// starts with the question's number.
fn score(reply: &str) -> Vec<&'static str> {
    let lines: Vec<String> = reply
        .lines()
        .map(|line| line.trim_start_matches(['*', ' ', '#', '-']).to_lowercase())
        .collect();
    FACTS
        .iter()
        .enumerate()
        .filter(|(index, (_, _, key))| {
            let number = format!("{}.", index + 1);
            lines
                .iter()
                .any(|line| line.starts_with(&number) && line.contains(key))
        })
        .map(|(_, (kind, _, _))| *kind)
        .collect()
}

/// One turn through the Local helper. The reply, or why there was none.
fn ask(model: &str, prompt: &str, state: &std::path::Path) -> Result<String, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_krang-desktop"))
        .args(["--local-agent", "--model", model])
        .env("KRANG_STATE_DIR", state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("start the helper: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("the helper has no input")?;
    stdin
        .write_all(prompt.as_bytes())
        .map_err(|error| format!("write the prompt: {error}"))?;
    drop(stdin);
    // A thread reads the reply, so the wait can end without a polling loop.
    let mut stdout = child.stdout.take().ok_or("the helper has no output")?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut printed = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut printed);
        let _ = sender.send(printed);
    });
    let printed = receiver.recv_timeout(TIMEOUT);
    if printed.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let printed = printed.map_err(|_| format!("no reply in {} seconds", TIMEOUT.as_secs()))?;
    let mut reply = Err(String::from("the helper printed no reply"));
    for line in printed.lines() {
        for event in Agent::Local.parse_line(line) {
            match event {
                AgentEvent::Text(text) => reply = Ok(text),
                AgentEvent::Error(message) => reply = Err(message),
                _ => {}
            }
        }
    }
    reply
}

#[test]
fn the_made_up_chat_and_the_scorer_are_what_the_measurement_assumes() {
    let whole = brief(handoff::DEFAULT_LIMIT);
    assert_eq!((whole.turns_carried, whole.turns_dropped), (6, 0));
    assert_eq!(facts_in(&whole.text).len(), 5);
    let tight = brief(TIGHT_LIMIT);
    assert_eq!((tight.turns_carried, tight.turns_dropped), (2, 4));
    assert_eq!(facts_in(&tight.text), ["file", "constraint"]);
    // The questions give no answer away.
    assert!(facts_in(&questions()).is_empty());

    let reply = "1. src/ingest/ledger_rows.rs\n**2.** `normalise_quarter`\n3. unknown\n\
                 4. A new dependency\n5. 250 is not on this line: 25";
    assert_eq!(score(reply), ["file", "function", "constraint", "number"]);
    // The right word on the wrong line does not count.
    assert!(score("1. 250\n2. undated\n3. ledger_rows.rs").is_empty());
}

#[test]
#[ignore = "needs a local Ollama and takes minutes: run scripts/measure-handoff.sh"]
fn measure_what_a_local_model_gets_back_from_a_brief() {
    let models = std::env::var("KRANG_HANDOFF_MODELS").unwrap_or_else(|_| MODELS.into());
    let runs: usize = std::env::var("KRANG_HANDOFF_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .unwrap_or(3);
    let state = std::env::temp_dir().join(format!("krang-handoff-measure-{}", std::process::id()));
    let cases = [
        ("whole", Some(brief(handoff::DEFAULT_LIMIT))),
        ("tight", Some(brief(TIGHT_LIMIT))),
        // The questions alone: what a model scores by guessing.
        ("no brief", None),
    ];
    println!(
        "| Model | Brief | Characters | Turns carried / dropped | Facts in the brief | Run | Facts returned | Missed | Seconds |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for model in models.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        for (name, brief) in &cases {
            let (prompt, size, turns, held) = match brief {
                Some(brief) => (
                    format!("{}\n\n{}", brief.text, questions()),
                    brief.text.chars().count().to_string(),
                    format!("{} / {}", brief.turns_carried, brief.turns_dropped),
                    facts_in(&brief.text).len(),
                ),
                None => (questions(), "0".into(), "0 / 6".into(), 0),
            };
            for run in 1..=runs {
                let started = Instant::now();
                let answer = ask(model, &prompt, &state);
                let seconds = started.elapsed().as_secs_f32();
                let (returned, missed) = match &answer {
                    Ok(reply) => {
                        let got = score(reply);
                        let missed: Vec<&str> = FACTS
                            .iter()
                            .map(|(kind, _, _)| *kind)
                            .filter(|kind| !got.contains(kind))
                            .collect();
                        (format!("{} of 5", got.len()), missed.join(", "))
                    }
                    Err(error) => (String::from("failed"), error.replace('\n', " ")),
                };
                println!(
                    "| `{model}` | {name} | {size} | {turns} | {held} of 5 | {run} | {returned} | {missed} | {seconds:.1} |"
                );
                if std::env::var_os("KRANG_HANDOFF_SHOW").is_some() {
                    println!("{answer:?}");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&state);
}
