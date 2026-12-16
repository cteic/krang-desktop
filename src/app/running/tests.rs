use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::*;
use crate::app::Options;

struct Bench {
    dir: PathBuf,
    app: App,
    pane: u64,
}

impl Bench {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("krang-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work")).unwrap();
        let (app, _unrun) = App::boot(Options {
            fresh: true,
            state_dir: Some(dir.join("state")),
            ..Options::default()
        });
        let pane = app.focused_id().unwrap();
        Self { dir, app, pane }
    }

    fn work(&self) -> String {
        self.dir.join("work").to_string_lossy().into_owned()
    }

    fn term(&self, command: Option<&str>) -> Command {
        Command::Term {
            directory: Some(self.work()),
            command: command.map(String::from),
            down: false,
        }
    }

    fn ask(&mut self, command: &str) -> (ToolCall, Receiver<Response>) {
        let (call, answer) = ToolCall::for_test_of(self.pane, self.term(Some(command)));
        self.send(Message::Tool(call.clone()));
        (call, answer)
    }

    fn send(&mut self, message: Message) {
        let _unrun = self.app.update(message);
    }

    fn number(&self) -> u64 {
        self.app.commands.current().map_or(0, |(number, _)| number)
    }

    /// The person reads the card, then presses a button on it.
    fn press(&mut self, allow: bool) {
        let number = self.number();
        std::thread::sleep(permit::READ_FIRST + Duration::from_millis(20));
        self.send(Message::RunAnswer(RunAnswer { number, allow }));
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_command_waits_and_runs_only_after_allow_once() {
    let mut bench = Bench::new("allow");
    let panes = bench.app.panes.len();
    let (_call, answer) = bench.ask("echo hello");
    assert!(answer.try_recv().is_err(), "it was answered unasked");
    assert_eq!(bench.app.panes.len(), panes);
    let shown = bench.app.commands.shown().unwrap_or_default().to_string();
    assert!(shown.starts_with("echo hello") && shown.contains(&from_home(&bench.work())));
    // A click sooner than anyone can read does nothing.
    let number = bench.number();
    bench.send(Message::RunAnswer(RunAnswer {
        number,
        allow: true,
    }));
    assert_eq!(bench.app.panes.len(), panes);
    bench.press(true);
    assert_eq!(answer.try_recv(), Ok(Response::done()));
    assert_eq!(bench.app.panes.len(), panes + 1);
    assert!(bench.app.commands.is_empty());
}

#[test]
fn a_no_runs_nothing_and_says_so() {
    let mut bench = Bench::new("deny");
    let panes = bench.app.panes.len();
    let (_call, answer) = bench.ask("echo hello");
    bench.press(false);
    assert_eq!(answer.try_recv(), Ok(Response::err(permit::SAID_NO)));
    assert_eq!(bench.app.panes.len(), panes);
}

#[test]
fn a_yes_after_the_time_ran_out_runs_nothing() {
    let mut bench = Bench::new("late");
    let panes = bench.app.panes.len();
    let (mut call, answer) = bench.ask("echo hello");
    // The wait has ended, and the window has not heard yet.
    call.answer(Response::err(permit::TOO_LATE));
    bench.press(true);
    assert_eq!(answer.try_recv(), Ok(Response::err(permit::TOO_LATE)));
    assert_eq!(bench.app.panes.len(), panes);
    // The word that it ended takes out the one it is about, and runs nothing.
    (call, _) = bench.ask("echo again");
    call.lapsed = true;
    bench.send(Message::Tool(call));
    assert!(bench.app.commands.is_empty());
    assert_eq!(bench.app.panes.len(), panes);
}

#[test]
fn a_closed_pane_takes_its_command_with_it() {
    let mut bench = Bench::new("closed");
    let (_call, answer) = bench.ask("echo hello");
    bench.app.drop_pane(bench.pane);
    assert_eq!(answer.try_recv(), Ok(Response::err(PANE_CLOSED)));
    assert!(bench.app.commands.is_empty());
}

#[test]
fn nothing_runs_in_a_folder_that_went_away() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _inside = runtime.enter();
    let mut bench = Bench::new("gone");
    let panes = bench.app.panes.len();
    let (_call, _answer) = bench.ask("echo hello");
    std::fs::remove_dir_all(bench.work()).unwrap();
    bench.press(true);
    assert_eq!(bench.app.panes.len(), panes);
    let (_call, answer) = bench.ask("echo hello");
    assert!(answer.try_recv().is_ok_and(|answer| !answer.ok));
}

#[test]
fn a_command_cannot_go_round_the_card() {
    let mut bench = Bench::new("round");
    let panes = bench.app.panes.len();
    let command = bench.term(Some("echo hello"));
    let (response, _unrun) = bench.app.run_tool(bench.pane, command);
    assert!(!response.ok);
    assert_eq!(bench.app.panes.len(), panes);
    // A terminal with nothing typed into it opens at once, as before.
    let (call, answer) = ToolCall::for_test_of(bench.pane, bench.term(None));
    bench.send(Message::Tool(call));
    assert_eq!(answer.try_recv(), Ok(Response::done()));
    assert_eq!(bench.app.panes.len(), panes + 1);
}
