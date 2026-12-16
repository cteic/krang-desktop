//! What the window keeps of a chat: across a restart, in the history, and
//! when a pane or a tab goes. Each test has a state folder of its own.

use std::path::{Path, PathBuf};

use super::*;
use crate::chat::event::AgentEvent;
use crate::chat::transcript::Transcript;
use crate::chat::{Agent, Mode as ChatMode};

/// An empty state folder, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("krang-keep-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn boot(&self) -> App {
        let (app, _unrun) = App::boot(Options {
            state_dir: Some(self.0.clone()),
            ..Options::default()
        });
        app
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a chat holds after one finished turn, or nothing.
fn said(text: &str) -> Transcript {
    let mut transcript = Transcript::default();
    if !text.is_empty() {
        transcript.send(String::from(text));
        transcript.apply(AgentEvent::Text(String::from("Done.")));
        transcript.exit(Some(0), "");
    }
    transcript
}

/// Waits for the thread that writes the workspace.
fn settled(app: &App) -> bool {
    let saver = app.saver.as_ref();
    saver.is_none_or(|saver| saver.settle(std::time::Duration::from_secs(5)))
}

/// Opens a chat in a tab of its own and gives the pane's id.
fn open(app: &mut App, agent: Agent, text: &str, project: Option<&str>) -> u64 {
    let id = app.next_id;
    let (tab, _unrun) = app.build_tab(TabSpec {
        title: String::from("chat"),
        named: false,
        tree: Tree::Pane(PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent,
                directory: Some(String::from("/tmp")),
                mode: ChatMode::ReadOnly,
                trusted: false,
                transcript: said(text),
                model: None,
                local_only: Some(false),
                draft: String::new(),
            },
        }),
        focus: Some(0),
        maximized: false,
        project: project.map(String::from),
    });
    app.tabs.push(tab);
    id
}

fn chat(app: &mut App, id: u64) -> &mut ChatPane {
    match app.panes.get_mut(&id).map(|pane| &mut pane.body) {
        Some(Body::Chat(chat)) => chat,
        _ => panic!("pane {id} is not a chat"),
    }
}

/// The open chat in which `text` was said first.
fn find<'a>(app: &'a App, text: &str) -> &'a ChatPane {
    let found = app.panes.values().find_map(|pane| match &pane.body {
        Body::Chat(chat) if history::title_of(&chat.transcript, None) == text => Some(chat),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no chat says {text:?}"))
}

#[test]
fn a_chat_held_to_this_mac_is_still_held_after_a_restart() {
    let folder = Folder::new("held");
    let mut app = folder.boot();
    let id = open(&mut app, Agent::Local, "Reconcile the figures", None);
    chat(&mut app, id).keep_local();
    app.save();
    drop(app);

    let app = folder.boot();
    let held = find(&app, "Reconcile the figures");
    assert!(held.local_only);
    assert!(!held.available.iter().any(|agent| !agent.runs_locally()));
}

/// Takes the mark out of the saved workspace, as an older build left it.
fn forget_the_mark(dir: &Path) {
    fn strip(value: &mut serde_json::Value) {
        if let Some(fields) = value.as_object_mut() {
            fields.remove("local_only");
            fields.values_mut().for_each(strip);
        } else if let Some(items) = value.as_array_mut() {
            items.iter_mut().for_each(strip);
        }
    }
    let file = dir.join("workspace.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    strip(&mut saved);
    std::fs::write(&file, saved.to_string()).unwrap();
}

#[test]
fn a_workspace_an_older_build_saved_takes_the_mark_from_the_history() {
    let folder = Folder::new("older");
    let mut app = folder.boot();
    let held = open(&mut app, Agent::Local, "Reconcile the figures", None);
    chat(&mut app, held).keep_local();
    app.keep_chat(held);
    let free = open(&mut app, Agent::Claude, "Fix the importer", None);
    app.keep_chat(free);
    // Nothing in the history, and a title that names an issue.
    let unknown = open(&mut app, Agent::Local, "Sort the ledger", None);
    if let Some(pane) = app.panes.get_mut(&unknown) {
        pane.title = Some(String::from("ABC-12 · Local"));
    }
    let plain = open(&mut app, Agent::Local, "What is a monad", None);
    assert!(app.panes.contains_key(&plain));
    app.save();
    drop(app);
    forget_the_mark(&folder.0);

    let app = folder.boot();
    let marks = [
        "Reconcile the figures",
        "Fix the importer",
        "Sort the ledger",
        "What is a monad",
    ];
    let marks = marks.map(|text| find(&app, text).local_only);
    assert_eq!(marks, [true, false, true, false]);
}

#[test]
fn retry_sends_the_last_message_and_leaves_what_is_typed() {
    let folder = Folder::new("retry");
    let mut app = folder.boot();
    let id = open(&mut app, Agent::Claude, "", None);
    let pane = chat(&mut app, id);
    // Held to this Mac on a hosted agent, the send is refused after the
    // message is written, so this test starts no program.
    pane.local_only = true;
    pane.transcript.send(String::from("the old question"));
    pane.transcript.start_failed(String::from("no network"));
    pane.draft = iced::widget::text_editor::Content::with_text("a new question, half typed");
    let _ = app.update(Message::Chat(id, ChatMessage::Retry));
    let pane = chat(&mut app, id);
    assert_eq!(pane.draft.text().trim(), "a new question, half typed");
    let asked = pane.transcript.items.iter().filter(|item| {
        matches!(item, crate::chat::transcript::Item::User { text } if text == "the old question")
    });
    assert_eq!(asked.count(), 2);
}

#[test]
fn a_closed_chat_keeps_its_project_in_the_history() {
    let folder = Folder::new("project");
    let mut app = folder.boot();
    let project = Some("/Users/demo/src/demo-api");
    let alone = open(&mut app, Agent::Claude, "Fix the importer", project);
    let beside = open(&mut app, Agent::Claude, "Sort the ledger", project);
    app.active = app.tab_of(beside).unwrap();
    let spec = app.new_pane_spec(NewPane::Usage);
    let _ = app.split_beside(beside, spec, false, true);
    let _ = app.close_pane(alone);
    let _ = app.close_pane(beside);
    let kept = history::list(&folder.0);
    assert_eq!(kept.len(), 2);
    for entry in kept {
        assert_eq!(
            entry.project.as_deref(),
            Some("demo-api"),
            "{}",
            entry.title
        );
    }
}

#[test]
fn closing_a_tab_before_the_shown_one_leaves_that_one_shown() {
    let folder = Folder::new("close");
    let mut app = folder.boot();
    for text in ["B", "C", "D"] {
        open(&mut app, Agent::Claude, text, None);
    }
    app.active = 2;
    let _ = app.update(Message::CloseTab(0));
    assert_eq!(app.tab_name(app.tab()), "C");
    // One after it changes nothing, and closing the last shows the one before.
    let _ = app.update(Message::CloseTab(2));
    assert_eq!(app.tab_name(app.tab()), "C");
    let _ = app.update(Message::CloseTab(1));
    assert_eq!(app.tab_name(app.tab()), "B");
}

#[test]
fn another_agent_is_not_told_what_a_held_chat_is_called() {
    let folder = Folder::new("titles");
    let mut app = folder.boot();
    let held = open(&mut app, Agent::Local, "Reconcile the figures", None);
    chat(&mut app, held).keep_local();
    let asking = open(&mut app, Agent::Claude, "Fix the importer", None);
    let (answer, _unrun) = app.run_tool(asking, kd::Command::Panes);
    let listed = answer.data.unwrap_or_default().to_string();
    assert!(!listed.contains("Reconcile"), "{listed}");
    assert!(listed.contains("Fix the importer"), "{listed}");
}

#[test]
fn what_is_typed_and_not_sent_comes_back_after_a_restart_and_after_closing() {
    let typed = |text: &str| iced::widget::text_editor::Content::with_text(text);
    let folder = Folder::new("draft");
    let mut app = folder.boot();
    let id = open(&mut app, Agent::Claude, "Fix the importer", None);
    chat(&mut app, id).draft = typed("now the exporter\n  and its tests");
    app.save();
    drop(app);

    let mut app = folder.boot();
    let said = "now the exporter\n  and its tests";
    assert_eq!(find(&app, "Fix the importer").typed(), said);
    // A chat with a draft and nothing said is kept too, under its first line.
    let id = open(&mut app, Agent::Claude, "", None);
    chat(&mut app, id).draft = typed("Sort the ledger\nby date");
    let empty = open(&mut app, Agent::Claude, "", None);
    let _ = app.close_pane(empty);
    let _ = app.close_pane(id);
    let kept = history::list(&folder.0);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title, "Sort the ledger");
    let name = kept[0].id.clone();
    let _ = app.reopen(&name);
    let id = app.pane_holding(&name).unwrap();
    assert_eq!(chat(&mut app, id).typed(), "Sort the ledger\nby date");
    // Cleared, there is nothing left to keep.
    chat(&mut app, id).draft = typed("");
    let _ = app.close_pane(id);
    assert!(history::list(&folder.0).is_empty());
}

#[test]
fn a_damaged_file_is_moved_aside_and_the_window_says_where() {
    let folder = Folder::new("damaged");
    let damaged = ["{\"version\":1,\"tabs\":[{\"ti", "{\"list\":[{\"pa"];
    std::fs::write(folder.0.join("workspace.json"), damaged[0]).unwrap();
    std::fs::write(folder.0.join("projects.json"), damaged[1]).unwrap();
    let app = folder.boot();
    app.save();
    assert!(settled(&app));
    app.save_projects();
    let kept = std::fs::read_dir(&folder.0).unwrap().flatten();
    let mut kept: Vec<PathBuf> = kept
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().contains(".unreadable-"))
        .collect();
    kept.sort();
    assert_eq!(kept.len(), 2, "{kept:?}");
    let told = app.notice.as_ref().map(|(_, told)| told.clone()).unwrap();
    for (path, was) in kept.iter().zip([damaged[1], damaged[0]]) {
        assert_eq!(std::fs::read_to_string(path).unwrap(), was);
        assert!(told.contains(&path.display().to_string()), "{told}");
    }
    let mut ui = iced_test::simulator(app.view());
    assert!(ui.find(told.as_str()).is_ok(), "the window does not say it");
    drop(ui);
    drop(app);
    // What was saved since reads, so the next start moves nothing.
    let app = folder.boot();
    assert_eq!(app.notice, None);
}

#[test]
fn a_damaged_file_that_cannot_be_moved_is_not_saved_over() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("stuck");
    let file = folder.0.join("workspace.json");
    std::fs::write(&file, "{").unwrap();
    // A folder in which nothing can be renamed.
    let mode = |mode| std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(&folder.0, mode(0o500)).unwrap();
    let app = folder.boot();
    app.save();
    assert!(settled(&app));
    std::fs::set_permissions(&folder.0, mode(0o700)).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{");
    let told = app.notice.as_ref().map(|(_, told)| told.clone());
    assert!(told.is_some_and(|told| told.contains("Nothing is saved")));
}

#[test]
fn a_work_pane_is_free_again_when_a_start_comes_to_nothing() {
    // A notice goes after a time, so it needs a clock to run on.
    let timers = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _timers = timers.enter();
    let folder = Folder::new("start");
    let mut app = folder.boot();
    let (id, _unrun) = app.create_pane(PaneSpec {
        title: None,
        kind: PaneKind::Work {
            directory: None,
            everything: true,
        },
    });
    let listing = r#"[{"id":"DEMO-1","title":"Keep blank dates","status":"todo",
        "sensitivity":"sensitive","approved":true}]"#;
    let busy = |app: &App| match app.panes.get(&id).map(|pane| &pane.body) {
        Some(Body::Work(work)) => work.is_starting(),
        _ => panic!("no work pane"),
    };
    let list = |text: &str| WorkMessage::Loaded(Arc::new(crate::work::parse(text)));
    // A hosted agent may not have it.
    let _ = app.work(id, list(listing));
    let _ = app.work(id, WorkMessage::Start("DEMO-1".into(), Agent::Claude));
    assert!(!busy(&app));
    // The issue leaves the list while its worktree is made.
    if let Some(Body::Work(work)) = app.panes.get_mut(&id).map(|pane| &mut pane.body) {
        let _ = work.update(id, WorkMessage::Start("DEMO-1".into(), Agent::Local));
    }
    assert!(busy(&app));
    let _ = app.work(id, list("[]"));
    let place = worktree::Place::Folder(PathBuf::from("/tmp/demo-1"));
    let placed = WorkMessage::Placed("DEMO-1".into(), Agent::Local, Arc::new(Ok(place)));
    let _ = app.work(id, placed);
    assert!(!busy(&app));
    let told = app.notice.as_ref().map(|(_, told)| told.as_str());
    assert!(told.is_some_and(|told| told.contains("/tmp/demo-1")));
}

/// Ten chats of 500 items each, about what ten long working days leave
/// open: short questions, tool calls and replies of a few paragraphs.
fn ten_long_chats(app: &mut App) -> Vec<u64> {
    let reply = "The reader keeps the row and leaves the date empty. ".repeat(20);
    let ids: Vec<u64> = (0..10)
        .map(|n| open(app, Agent::Claude, &format!("Question {n}"), None))
        .collect();
    for id in &ids {
        let items = &mut chat(app, *id).transcript.items;
        while items.len() < 500 {
            let n = items.len();
            items.push(match n % 5 {
                0 => crate::chat::transcript::Item::User {
                    text: format!("Now look at part {n} and tell me what breaks"),
                },
                _ => crate::chat::transcript::Item::Assistant {
                    text: reply.clone(),
                    streaming: false,
                    unconfirmed: false,
                    stopped: false,
                },
            });
        }
    }
    ids
}

/// `CARGO_PROFILE_DEV_OPT_LEVEL=3 cargo test --lib -- --ignored --nocapture how_long`. A
/// release build of the tests does not compile: the headless renderer they
/// draw with is only in a debug build of iced.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_a_save_holds_the_window() {
    let folder = Folder::new("measure");
    let mut app = folder.boot();
    let ids = ten_long_chats(&mut app);
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        let (middle, last) = (times.len() / 2, times.len() - 1);
        format!(
            "median {:.1} ms, worst {:.1} ms",
            times[middle], times[last]
        )
    };
    let timed = |work: &mut dyn FnMut()| {
        let times = (0..30).map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_secs_f64() * 1000.0
        });
        median(times.collect())
    };
    let (dir, whole) = (folder.0.clone(), app.workspace());
    println!("held by a save: {}", timed(&mut || app.save()));
    assert!(settled(&app));
    println!(
        "the write itself: {}",
        timed(&mut || store::save(&dir, &whole).unwrap())
    );
    println!(
        "history save of one chat: {}",
        timed(&mut || app.keep_chat(ids[0]))
    );
    let size = std::fs::metadata(folder.0.join("workspace.json")).map(|file| file.len());
    println!("workspace.json: {} KB", size.unwrap_or(0) / 1024);
}

#[test]
fn quitting_stops_every_agent_refuses_what_waits_and_saves() {
    use crate::chat::permit;
    let folder = Folder::new("quit");
    let mut app = folder.boot();
    let polite = open(&mut app, Agent::Claude, "Fix the importer", None);
    let stubborn = open(&mut app, Agent::Claude, "Sort the ledger", None);
    chat(&mut app, stubborn).draft = iced::widget::text_editor::Content::with_text("and then");
    let commands = [
        "sleep 60 & wait",
        "trap '' TERM; while :; do sleep 0.1; done",
    ];
    for (id, command) in [polite, stubborn].into_iter().zip(commands) {
        chat(&mut app, id).run_for_test(command);
    }
    chat(&mut app, polite).mode = ChatMode::Edit;
    let (call, answer) = ToolCall::for_test(polite);
    app.permit(call);
    let socket = app.tool.as_ref().map(|tool| tool.socket().to_path_buf());
    let groups: Vec<i32> = [polite, stubborn]
        .iter()
        .filter_map(|id| chat(&mut app, *id).group())
        .collect();
    assert_eq!(groups.len(), 2);

    let began = Instant::now();
    let _ = app.update(Message::Quit);
    assert!(began.elapsed() <= SHUT_WITHIN + std::time::Duration::from_millis(500));
    // A killed process may take a moment to be collected.
    std::thread::sleep(std::time::Duration::from_millis(200));
    for group in groups {
        assert!(
            !crate::chat::runner::group_runs(group),
            "an agent still runs"
        );
    }
    let said = answer.try_recv().map(|answer| kd::Verdict::read(&answer));
    assert_eq!(said, Ok(kd::Verdict::deny(permit::STOPPED)));
    assert!(socket.is_some_and(|socket| !socket.exists()));
    // Asked twice, it does not save the empty window over the full one.
    let _ = app.update(Message::Quit);
    drop(app);
    let app = folder.boot();
    find(&app, "Fix the importer");
    assert_eq!(find(&app, "Sort the ledger").typed(), "and then");
}

#[test]
fn an_agent_left_by_a_killed_app_is_ended_before_its_chat_can_be_resumed() {
    let folder = Folder::new("killed");
    let mut app = folder.boot();
    let id = open(&mut app, Agent::Claude, "Fix the importer", None);
    chat(&mut app, id).run_for_test("sleep 60 & wait");
    let group = chat(&mut app, id).group().unwrap();
    let _ = app.update(Message::Chat(id, ChatMessage::Agents));
    app.save();
    // The app goes without a word to its agents.
    drop(app);
    assert!(crate::chat::runner::group_runs(group));

    let app = folder.boot();
    assert!(!crate::chat::runner::group_runs(group));
    find(&app, "Fix the importer");
    let told = app.notice.as_ref().map(|(_, told)| told.as_str());
    assert!(
        told.is_some_and(|told| told.contains("Stopped now: 1.")),
        "{told:?}"
    );
}
