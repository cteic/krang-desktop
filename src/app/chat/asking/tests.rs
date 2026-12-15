use super::super::{Run, runner};
use super::*;
use crate::chat::Agent;
use crate::chat::runner::{RunEvent, RunOutput};
use crate::chat::transcript::{Item, Transcript};
use crate::kd::protocol::{Response, Verdict};
use crate::style::Step;

/// A Claude Code chat in edit mode with a turn running. The agent is
/// a real process group, so a stop has something of its own to end.
fn asking_pane() -> (ChatPane, std::process::Child) {
    use std::os::unix::process::CommandExt;
    let mut pane = ChatPane::new(Agent::Claude, None, Mode::Edit, true, Transcript::default());
    let Ok(child) = std::process::Command::new("/bin/sh")
        .args(["-c", "sleep 30"])
        .process_group(0)
        .spawn()
    else {
        panic!("could not start sh");
    };
    pane.transcript.send(String::from("tidy up"));
    pane.run = Some(Run {
        id: 7,
        group: i32::try_from(child.id()).unwrap_or(i32::MAX),
    });
    (pane, child)
}

fn request(pane: &mut ChatPane, command: &str) -> std::sync::mpsc::Receiver<Response> {
    let ask = Ask {
        tool: String::from("Bash"),
        input: serde_json::json!({ "command": command }),
        id: format!("toolu_{command}"),
    };
    let (call, answer) = ToolCall::for_test(3);
    pane.ask(ask, call);
    answer
}

fn verdict(answer: &std::sync::mpsc::Receiver<Response>) -> Option<Verdict> {
    answer
        .try_recv()
        .ok()
        .map(|response| Verdict::read(&response))
}

fn outcomes(pane: &ChatPane) -> Vec<(String, Outcome)> {
    let kept = |item: &Item| match item {
        Item::Permission {
            target, outcome, ..
        } => Some((target.clone(), *outcome)),
        _ => None,
    };
    pane.transcript.items.iter().filter_map(kept).collect()
}

/// Stands for the person having had the request in front of them a while.
fn read(pane: &mut ChatPane) {
    let before = Instant::now().checked_sub(permit::READ_FIRST);
    pane.permits.on_show(false, Instant::now());
    pane.permits
        .on_show(true, before.unwrap_or_else(Instant::now));
}

fn shown_number(pane: &ChatPane) -> u64 {
    pane.permits.current().map_or(0, |(number, _)| number)
}

#[test]
fn a_request_waits_for_the_persons_click_and_only_allow_says_yes() {
    let (mut pane, mut child) = asking_pane();
    let (first, second) = (request(&mut pane, "a"), request(&mut pane, "b"));
    assert_eq!(pane.activity(), Some(Step::Waiting));
    assert!(pane.status_note().starts_with("Needs you"));
    assert_eq!(pane.permits.len(), 2);
    assert_eq!((verdict(&first), verdict(&second)), (None, None));
    // Everything else the pane takes leaves the request waiting.
    let number = shown_number(&pane);
    pane.next_model();
    pane.next_agent();
    assert_eq!(pane.retryable(), None);
    assert_eq!(verdict(&first), None);
    // Too soon to have been read, then long enough.
    pane.permits_on_show(true);
    pane.answer(number, true);
    assert_eq!(verdict(&first), None);
    read(&mut pane);
    pane.answer(number, true);
    assert_eq!(verdict(&first), Some(Verdict::Allow));
    // The same click again does not answer the next request.
    pane.answer(number, true);
    assert_eq!(verdict(&second), None);
    pane.answer(shown_number(&pane), false);
    assert_eq!(verdict(&second), Some(Verdict::deny(permit::SAID_NO)));
    assert_eq!(
        outcomes(&pane),
        [
            (String::from("a"), Outcome::Allowed),
            (String::from("b"), Outcome::Denied)
        ]
    );
    assert_eq!(pane.activity(), Some(Step::Running));
    // The agent's own report of the same decision adds no line.
    let report = AgentEvent::Permission {
        id: Some(String::from("toolu_a")),
        tool: String::new(),
        target: String::new(),
        outcome: Outcome::Allowed,
    };
    pane.transcript.apply(report);
    assert_eq!(outcomes(&pane).len(), 2);
    pane.stop();
    let _ = child.wait();
}

#[test]
fn stop_exit_timeout_and_close_each_say_no() {
    // Stop.
    let (mut pane, mut child) = asking_pane();
    let (first, second) = (request(&mut pane, "a"), request(&mut pane, "b"));
    pane.stop();
    let _ = child.wait();
    for answer in [&first, &second] {
        assert_eq!(verdict(answer), Some(Verdict::deny(permit::STOPPED)));
    }
    assert!(!pane.needs_person());
    assert_eq!(outcomes(&pane).len(), 2);
    assert!(outcomes(&pane).iter().all(|kept| kept.1 == Outcome::Denied));
    // The agent's process ends by itself.
    let (mut pane, mut child) = asking_pane();
    let waiting = request(&mut pane, "a");
    let exit = RunOutput::Exit {
        code: Some(1),
        stderr: String::new(),
    };
    assert!(pane.receive(RunEvent {
        pane: 3,
        run: 7,
        output: exit,
    }));
    assert_eq!(verdict(&waiting), Some(Verdict::deny(permit::ENDED)));
    assert_eq!(outcomes(&pane), [(String::from("a"), Outcome::Denied)]);
    // The time ran out: the socket's side said no, and the pane stops
    // showing the request. A click after that answers nothing.
    let (mut pane, mut second_child) = asking_pane();
    let (call, answer) = ToolCall::for_test(3);
    pane.ask(permit::tests::ask("late"), call.clone());
    let number = shown_number(&pane);
    drop(answer);
    pane.lapsed(&call);
    assert!(!pane.needs_person());
    pane.answer(number, true);
    assert_eq!(outcomes(&pane), [(String::from("late"), Outcome::Denied)]);
    // The pane closes, or the app quits, with a request waiting.
    let waiting = request(&mut pane, "b");
    let group = pane.run.as_ref().map(|run| run.group);
    drop(pane);
    assert_eq!(verdict(&waiting), Some(Verdict::deny(permit::ENDED)));
    group.into_iter().for_each(runner::stop_group);
    let _ = (child.kill(), child.wait(), second_child.wait());
}

#[test]
fn a_pane_that_could_not_have_asked_refuses_at_once() {
    // No turn is running.
    let mut idle = ChatPane::new(Agent::Claude, None, Mode::Edit, true, Transcript::default());
    let answer = request(&mut idle, "a");
    assert_eq!(verdict(&answer), Some(Verdict::deny(permit::NO_TURN)));
    // A read-only chat, and an agent that is given no prompt tool.
    for (agent, mode) in [(Agent::Claude, Mode::ReadOnly), (Agent::Codex, Mode::Edit)] {
        let mut pane = ChatPane::new(agent, None, mode, true, Transcript::default());
        pane.run = Some(Run { id: 1, group: 0 });
        let answer = request(&mut pane, "a");
        assert_eq!(verdict(&answer), Some(Verdict::deny(permit::NO_TURN)));
        assert!(!pane.needs_person() && pane.transcript.items.is_empty());
        pane.run = None;
    }
}

#[test]
fn a_transcript_saved_before_requests_could_be_answered_still_loads() {
    // As saved by the build before this one: a refusal the mode made,
    // with no tool id, and a status of running.
    let saved = r#"{"items":[{"kind":"user","text":"tidy up"},
        {"kind":"tool","tool_id":"toolu_01","name":"Bash","summary":"rm -rf build"},
        {"kind":"permission","tool":"Bash","target":"rm -rf build","outcome":"denied"},
        {"kind":"permission","tool_id":"toolu_02","tool":"Bash","outcome":"allowed"}],
        "session_id":"s-1","status":"running"}"#;
    let transcript: Transcript = match serde_json::from_str(saved) {
        Ok(transcript) => transcript,
        Err(error) => panic!("the saved transcript did not load: {error}"),
    };
    let pane = ChatPane::new(Agent::Claude, None, Mode::Edit, true, transcript);
    assert_eq!(
        outcomes(&pane),
        [
            (String::from("rm -rf build"), Outcome::Denied),
            (String::new(), Outcome::Allowed)
        ]
    );
    // Nothing is waiting, and nothing is running, after a restart.
    assert!(!pane.needs_person() && !pane.is_running());
    assert_eq!(pane.activity(), None);
}
