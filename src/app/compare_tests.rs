//! The Compare pane in the window, with made-up agents: small shell
//! scripts that print what Claude Code, Codex and the Local helper print.
//! Each test has a state folder of its own. The scripts run for real,
//! through the same runner a chat uses, and their output is handed to the
//! window as its subscription would hand it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::text_editor::{Action, Edit};
use iced_test::simulator;

use super::compare::{CompareMessage, ComparePane, Page, verdicts};
use super::*;
use crate::chat::Agent;
use crate::compare::{Case, Check, EvalSet, Record, Verdict, store};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-compare-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("agents"));
        Self(std::fs::canonicalize(&dir).unwrap_or(dir))
    }

    fn boot(&self) -> App {
        let (mut app, _unrun) = App::boot(super::Options {
            state_dir: Some(self.0.clone()),
            ..super::Options::default()
        });
        app.persist = false;
        app
    }

    /// A made-up agent: a script that notes it ran, then prints `lines`,
    /// in which `$prompt` is what it was sent.
    fn agent(&self, name: &str, lines: &[&str]) -> PathBuf {
        let script = self.0.join("agents").join(name);
        let ran = self.ran(name);
        let mut body = format!(
            "#!/bin/sh\ntouch '{}'\nprompt=$(cat | tr -d '\"\\\\\\n')\n",
            ran.display()
        );
        for line in lines {
            let line = line.replace('"', "\\\"");
            body.push_str(&format!("printf '%s\\n' \"{line}\"\n"));
        }
        let _ = std::fs::write(&script, body);
        let _ =
            std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755));
        script
    }

    fn ran(&self, name: &str) -> PathBuf {
        self.0.join("agents").join(format!("{name}.ran"))
    }

    /// Claude Code, Codex and the Local helper, each saying what it heard.
    fn agents(&self) -> Vec<(Agent, PathBuf)> {
        let claude = self.agent(
            "claude",
            &[
                r#"{"type":"system","subtype":"init","session_id":"s-1"}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Claude heard: "}}}"#,
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Claude heard: $prompt"}]}}"#,
                r#"{"type":"result","subtype":"success","session_id":"s-1","total_cost_usd":0.012,"usage":{"input_tokens":120,"output_tokens":42}}"#,
            ],
        );
        let codex = self.agent(
            "codex",
            &[
                r#"{"type":"thread.started","thread_id":"t-1"}"#,
                r#"{"type":"item.completed","item":{"id":"i-1","type":"agent_message","text":"Codex heard: $prompt"}}"#,
                r#"{"type":"turn.completed","usage":{"input_tokens":200,"output_tokens":30}}"#,
            ],
        );
        let local = self.agent(
            "local",
            &[r#"{"type":"text","text":"Local heard: $prompt"}"#],
        );
        vec![
            (Agent::Claude, claude),
            (Agent::Codex, codex),
            (Agent::Local, local),
        ]
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Opens the Compare tab with the made-up agents as the only ones there.
fn open(folder: &Folder, app: &mut App) -> u64 {
    let _ = app.update(Message::Pinned(Pinned::Compare));
    let id = app
        .panes
        .iter()
        .find_map(|(id, pane)| matches!(pane.body, Body::Compare(_)).then_some(*id))
        .expect("a Compare pane");
    let pane = pane(app, id);
    pane.available = Vec::new();
    pane.stand_ins = folder.agents();
    id
}

fn pane(app: &mut App, id: u64) -> &mut ComparePane {
    match app.panes.get_mut(&id).map(|pane| &mut pane.body) {
        Some(Body::Compare(compare)) => compare,
        _ => panic!("pane {id} is not Compare"),
    }
}

fn send(app: &mut App, id: u64, message: CompareMessage) {
    let _ = app.update(Message::Compare(id, message));
}

fn type_prompt(app: &mut App, id: u64, prompt: &str) {
    let paste = Action::Edit(Edit::Paste(Arc::new(String::from(prompt))));
    send(app, id, CompareMessage::Draft(paste));
}

fn shows(app: &App, words: &str) -> bool {
    simulator(app.view()).find(words).is_ok()
}

/// Hands the window every line the agents print until none runs, and
/// judges a case whose checks the window would judge on another thread.
fn drain(app: &mut App, id: u64) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(event) = app.run_feed.try_next() {
            let _ = app.update(Message::Run(event));
            continue;
        }
        if let Some(judging) = pane(app, id).judging().cloned() {
            let said = Arc::new(verdicts(&judging));
            send(
                app,
                id,
                CompareMessage::Judged(judging.eval, judging.case, said),
            );
            continue;
        }
        if !pane(app, id).is_running() {
            return;
        }
        assert!(Instant::now() < end, "the made-up agents never finished");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn one_prompt_runs_on_each_ticked_agent_side_by_side() {
    let folder = Folder::new("side");
    let mut app = folder.boot();
    // Compare is on the Code side of the rail's switch.
    let _ = app.update(Message::Side(crate::app::side::Side::Code));
    let app_heading = crate::app::groups::GroupMessage::Toggle(String::from("app"));
    let _ = app.update(Message::Group(app_heading));
    assert!(shows(&app, "Compare"), "the rail has no way in");
    let id = open(&folder, &mut app);
    assert!(shows(&app, "Tick at least 2 agents."));

    // Out of reach: an agent that is not installed, and a fifth one.
    send(&mut app, id, CompareMessage::Tick(Agent::Gemini, true));
    assert!(shows(&app, "Gemini cannot be ticked. Not installed."));
    for agent in [Agent::Claude, Agent::Codex, Agent::Local] {
        send(&mut app, id, CompareMessage::Tick(agent, true));
    }
    let extra = folder.agent("extra", &[]);
    pane(&mut app, id)
        .stand_ins
        .extend([(Agent::Qwen, extra.clone()), (Agent::OpenCode, extra)]);
    send(&mut app, id, CompareMessage::Tick(Agent::Qwen, true));
    send(&mut app, id, CompareMessage::Tick(Agent::OpenCode, true));
    assert!(shows(&app, "At most 4 agents at once."));
    send(&mut app, id, CompareMessage::Tick(Agent::Qwen, false));
    assert_eq!(
        pane(&mut app, id).picked,
        [Agent::Claude, Agent::Codex, Agent::Local]
    );

    send(&mut app, id, CompareMessage::Run);
    assert!(shows(&app, "Type a prompt first."));
    type_prompt(&mut app, id, "When is high water?");
    send(&mut app, id, CompareMessage::Run);
    assert!(pane(&mut app, id).is_running());
    drain(&mut app, id);

    // Each column: the agent, what it said, its time, and only the
    // figures its own output gave.
    for said in [
        "Claude heard: When is high water?",
        "Codex heard: When is high water?",
        "Local heard: When is high water?",
        "$0.0120",
        "120 in, 42 out",
        "200 in, 30 out",
        "tokens not reported",
    ] {
        assert!(shows(&app, said), "the pane does not show {said:?}");
    }
    let run = pane(&mut app, id).run.clone().expect("a run on show");
    assert!(run.answers.iter().all(|answer| answer.elapsed_ms.is_some()));
    assert!(run.answers.iter().all(|answer| answer.failed.is_none()));
    assert_eq!(run.answers[1].usage.cost_usd, None, "Codex gave no cost");

    // Scores and the best pick are kept with the run.
    send(&mut app, id, CompareMessage::Score(0, 4));
    send(&mut app, id, CompareMessage::Best(1));
    let Some(Record::Prompt(kept)) = store::load(&folder.0, &run.id) else {
        panic!("the run was not kept");
    };
    assert_eq!((kept.answers[0].score, kept.best), (Some(4), Some(1)));

    // A kept run opens again from the list.
    pane(&mut app, id).run = None;
    assert!(
        shows(&app, "When is high water?"),
        "no list of earlier runs"
    );
    send(&mut app, id, CompareMessage::Reopen(run.id.clone()));
    assert_eq!(pane(&mut app, id).run.as_ref(), Some(&kept));
    assert!(shows(&app, "Codex heard: When is high water?"));
}

fn tide_set(folder: &Path, local_only: bool, command: Option<&str>) -> EvalSet {
    let check = |line: &str| Check::parse(line).expect("a check");
    let mut cases = vec![
        Case {
            name: String::from("Time"),
            prompt: String::from("Say 10:24"),
            checks: vec![check("contains 10:24")],
        },
        Case {
            name: String::from("Who"),
            prompt: String::from("Say who you are"),
            checks: vec![check("pattern ^Claude"), check("contains are")],
        },
    ];
    if let Some(command) = command {
        cases.push(Case {
            name: String::from("Shell"),
            prompt: String::from("Say tide"),
            checks: vec![Check::Command {
                command: String::from(command),
            }],
        });
    }
    let set = EvalSet {
        id: String::from("tides"),
        name: String::from("Tides"),
        local_only,
        cases,
    };
    assert!(store::save_set(folder, &set).is_ok());
    set
}

#[test]
fn an_eval_set_fills_a_table_of_cases_by_agents() {
    let folder = Folder::new("eval");
    // The command passes when the answer names Codex.
    let set = tide_set(&folder.0, false, Some("grep -q Codex answer.txt"));
    let mut app = folder.boot();
    let id = open(&folder, &mut app);
    send(&mut app, id, CompareMessage::Show(Page::Evals));
    assert!(shows(&app, "Tides"));
    send(&mut app, id, CompareMessage::PickSet(set.id.clone()));
    for agent in [Agent::Claude, Agent::Codex] {
        send(&mut app, id, CompareMessage::Tick(agent, true));
    }

    // The set runs a command, so it asks first, and nothing runs.
    send(&mut app, id, CompareMessage::RunSet);
    assert!(shows(&app, "grep -q Codex answer.txt"));
    assert!(!pane(&mut app, id).is_running());
    assert!(!folder.ran("claude").exists());
    send(&mut app, id, CompareMessage::Cancel);
    assert!(!shows(&app, "Allow and run"));
    send(&mut app, id, CompareMessage::RunSet);
    send(&mut app, id, CompareMessage::Allow);
    assert!(store::allowed(&folder.0).contains(&set.fingerprint()));
    drain(&mut app, id);

    let eval = pane(&mut app, id).eval.clone().expect("an eval run");
    let words: Vec<Vec<&str>> = eval
        .cells
        .iter()
        .map(|row| row.iter().map(|cell| cell.verdict.word()).collect())
        .collect();
    assert_eq!(
        words,
        [["pass", "pass"], ["pass", "fail"], ["fail", "pass"]],
        "{:?}",
        eval.cells
    );
    for said in ["Time", "Who", "Shell", "2 of 3", "Passed", "Median time"] {
        assert!(shows(&app, said), "the table does not show {said:?}");
    }
    assert!(eval.median_ms(0).is_some() && eval.median_ms(1).is_some());
    let kept = store::load(&folder.0, &eval.id);
    assert!(matches!(kept, Some(Record::Eval(kept)) if kept == eval));

    // A yes holds for this version of the set only.
    send(&mut app, id, CompareMessage::RunSet);
    assert!(pane(&mut app, id).asking.is_none());
    drain(&mut app, id);
    let mut changed = set.clone();
    changed.cases[2].prompt.push('!');
    assert!(store::save_set(&folder.0, &changed).is_ok());
    send(&mut app, id, CompareMessage::Refresh);
    send(&mut app, id, CompareMessage::RunSet);
    assert!(
        pane(&mut app, id).asking.is_some(),
        "a changed set ran without asking"
    );
}

#[test]
fn a_prompt_kept_on_this_mac_never_reaches_a_hosted_agent() {
    let folder = Folder::new("kept");
    let mut app = folder.boot();
    let id = open(&folder, &mut app);
    // Ticked while the prompt could go anywhere.
    for agent in [Agent::Claude, Agent::Codex, Agent::Local] {
        send(&mut app, id, CompareMessage::Tick(agent, true));
    }
    send(&mut app, id, CompareMessage::Keep(true));
    let hosted = "Kept on this Mac. Claude Code is not a model on this Mac.";
    assert!(shows(&app, hosted), "a hosted agent is not greyed out");
    // A hosted agent cannot be ticked again once it is let go.
    send(&mut app, id, CompareMessage::Tick(Agent::Codex, false));
    send(&mut app, id, CompareMessage::Tick(Agent::Codex, true));
    assert!(!pane(&mut app, id).picked.contains(&Agent::Codex));

    // Claude Code stayed ticked from before: the run itself holds it back.
    type_prompt(&mut app, id, "Read my private notes");
    send(&mut app, id, CompareMessage::Run);
    drain(&mut app, id);
    assert!(
        !folder.ran("claude").exists(),
        "a prompt kept on this Mac was sent to Claude Code"
    );
    let run = pane(&mut app, id).run.clone().expect("a run on show");
    let claude = &run.answers[0];
    assert_eq!(claude.agent, Agent::Claude);
    assert_eq!(
        claude.failed.as_deref(),
        Some("Kept on this Mac. Claude Code is not a model on this Mac. Nothing was sent.")
    );
    assert!(run.local_only);

    // An eval set marked local-only holds back hosted agents the same way.
    let set = tide_set(&folder.0, true, None);
    send(&mut app, id, CompareMessage::Keep(false));
    send(&mut app, id, CompareMessage::Show(Page::Evals));
    send(&mut app, id, CompareMessage::Refresh);
    send(&mut app, id, CompareMessage::PickSet(set.id.clone()));
    send(&mut app, id, CompareMessage::Tick(Agent::Codex, true));
    assert!(!pane(&mut app, id).picked.contains(&Agent::Codex));
    send(&mut app, id, CompareMessage::RunSet);
    drain(&mut app, id);
    let eval = pane(&mut app, id).eval.clone().expect("an eval run");
    assert!(eval.local_only);
    let held = eval
        .cells
        .iter()
        .flatten()
        .filter(|cell| cell.answer.agent == Agent::Claude);
    for cell in held {
        assert!(matches!(&cell.verdict, Verdict::Fail(why) if why.contains("Nothing was sent")));
    }
    assert!(
        !folder.ran("claude").exists(),
        "an eval case reached Claude Code"
    );
}
