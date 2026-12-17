//! A chat with a worktree of its own, and the list that removes one, in the
//! window. Each test has made-up repositories in a folder of its own, laid
//! out as `demo/main` so that its worktrees go beside it and never in the
//! home folder. The work that leaves the window's thread runs for real.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::text_editor::{Action as Typing, Edit};
use iced_test::futures::futures::StreamExt;
use iced_test::runtime::{Action, task};
use iced_test::simulator;
use tokio::sync::mpsc;

use super::chat::CopyMessage;
use super::worktrees::WorktreesMessage;
use super::*;
use crate::chat::Agent;
use crate::chat::transcript::Item;
use crate::shell::worktree::tests::{commit, run, scratch, session};

struct Window {
    app: App,
    dir: PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Window {
    fn new(name: &str) -> Self {
        let dir = scratch(&format!("window-{name}"));
        let (mut app, _unrun) = App::boot(Options {
            state_dir: Some(dir.join("state")),
            ..Options::default()
        });
        app.persist = false;
        Self { app, dir }
    }

    /// Opens a chat in a folder, in a tab of its own.
    fn chat(&mut self, folder: &Path, project: Option<&Path>) -> u64 {
        let id = self.app.next_id;
        let _ = self.app.open_tab(TabSpec {
            title: String::from("chat"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Chat {
                    agent: Agent::Claude,
                    directory: Some(folder.to_string_lossy().into_owned()),
                    mode: crate::chat::Mode::ReadOnly,
                    trusted: true,
                    transcript: Default::default(),
                    model: None,
                    local_only: Some(false),
                    draft: String::new(),
                },
            }),
            focus: Some(0),
            maximized: false,
            project: project.map(|path| path.to_string_lossy().into_owned()),
        });
        // Held to this Mac while on a hosted agent, so that a message that
        // is sent is refused there and no agent on this Mac ever runs.
        self.pane(id).local_only = true;
        id
    }

    fn pane(&mut self, id: u64) -> &mut ChatPane {
        match self.app.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Chat(chat)) => chat,
            _ => panic!("pane {id} is not a chat"),
        }
    }

    fn type_in(&mut self, id: u64, words: &str) {
        let paste = Typing::Edit(Edit::Paste(Arc::new(String::from(words))));
        let _ = self
            .app
            .update(Message::Chat(id, ChatMessage::Draft(paste)));
    }

    fn copy(&mut self, id: u64, message: CopyMessage) {
        let _ = self
            .app
            .update(Message::Chat(id, ChatMessage::OwnCopy(message)));
    }

    /// What the person said that went to an agent, or tried to.
    fn said(&mut self, id: u64) -> Vec<String> {
        let items = self.pane(id).transcript.items.iter();
        items
            .filter_map(|item| match item {
                Item::User { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn shows(&self, words: &str) -> bool {
        simulator(self.app.view()).find(words).is_ok()
    }

    /// Clicks what reads `words` and gives the window what the click sent.
    fn click(&mut self, words: &str) -> Task<Message> {
        let mut ui = simulator(self.app.view());
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        let sent: Vec<Message> = ui.into_messages().collect();
        Task::batch(sent.into_iter().map(|message| self.app.update(message)))
    }

    /// Runs a task, and every task its messages start, until `done`.
    fn until(&mut self, task: Task<Message>, done: impl Fn(&mut Self) -> bool) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (sender, mut messages) = mpsc::unbounded_channel();
            let start = |task: Task<Message>| {
                let sender = sender.clone();
                if let Some(mut stream) = task::into_stream(task) {
                    tokio::spawn(async move {
                        while let Some(action) = stream.next().await {
                            if let Action::Output(message) = action {
                                let _ = sender.send(message);
                            }
                        }
                    });
                }
            };
            start(task);
            while !done(self) {
                let next = tokio::time::timeout(Duration::from_secs(60), messages.recv()).await;
                let message = next.expect("the window to be done in a minute").unwrap();
                start(self.app.update(message));
            }
        });
    }

    fn list(&self) -> Option<(u64, &worktrees::WorktreesPane)> {
        self.app
            .panes
            .iter()
            .find_map(|(id, pane)| match &pane.body {
                Body::Worktrees(pane) => Some((*id, pane.as_ref())),
                _ => None,
            })
    }

    /// Opens the list from a chat and waits for every size.
    fn open_list(&mut self, from: u64) -> u64 {
        let open = self.app.update(Message::ShowWorktrees(Some(from)));
        self.until(open, |window| {
            window.list().is_some_and(|(_, pane)| pane.settled())
        });
        self.list().unwrap().0
    }
}

#[test]
fn a_chat_starts_in_a_worktree_of_its_own_and_its_header_says_where() {
    let mut window = Window::new("start");
    let plan = session(&window.dir);
    let id = window.chat(&plan.repo, None);
    // The project folder is the default, and the way it goes is told.
    assert!(window.shows("Project folder"));
    assert!(window.app.pane_status(id).1.ends_with("main on trunk"));
    assert!(!window.pane(id).workplace(false).contains("feat/"));
    let _ = window.click("Its own copy");
    assert!(window.shows(
        "Files git does not track are not in it, such as .env and installed dependencies. They are not copied for you."
    ));
    window.copy(id, CopyMessage::Name(String::from("Keep blank dates")));
    assert!(window.shows("New branch feat/keep-blank-dates"));
    window.type_in(id, "Why are rows dropped?");
    let making = window.click("Send");
    // Nothing is said to an agent until the worktree is there.
    assert!(window.said(id).is_empty());
    assert!(window.pane(id).is_making_copy());
    // What waits is not changed, and a second press makes no second one.
    window.type_in(id, " And more");
    let _ = window.app.update(Message::Chat(id, ChatMessage::Send));
    window.until(making, |window| !window.said(id).is_empty());
    assert_eq!(window.said(id), ["Why are rows dropped?"]);
    let made = plan.repo.parent().unwrap();
    let made = made.join("worktrees/keep-blank-dates");
    assert!(made.join("a.txt").is_file());
    assert_eq!(
        window.pane(id).directory.as_deref(),
        Some(made.to_str().unwrap())
    );
    let header = window.app.pane_status(id).1;
    assert!(
        header.ends_with("keep-blank-dates on feat/keep-blank-dates"),
        "{header}"
    );
    // It stays there: the next message makes nothing.
    window.type_in(id, "And now?");
    let _ = window.app.update(Message::Chat(id, ChatMessage::Send));
    assert_eq!(window.said(id).len(), 2);
}

#[test]
fn without_a_worktree_nothing_is_sent_and_the_chat_stays_out_of_the_project() {
    let mut window = Window::new("failed");
    // With no commit there is nothing a worktree could start from.
    let bare = window.dir.join("demo/main");
    std::fs::create_dir_all(&bare).unwrap();
    run(&bare, &["init", "-q", "-b", "trunk"]);
    let id = window.chat(&bare, None);
    window.copy(id, CopyMessage::Choose(true));
    window.type_in(id, "Why are rows dropped?");
    for _ in 0..2 {
        let making = window.app.update(Message::Chat(id, ChatMessage::Send));
        window.until(making, |window| !window.pane(id).is_making_copy());
        // Not even on a second try does it fall back to the folder.
        assert!(window.said(id).is_empty());
    }
    assert_eq!(window.pane(id).typed(), "Why are rows dropped?");
    // A note another chat left would start a turn too. It waits as well.
    let from = crate::chat::note::Sender::Person;
    window.pane(id).hold_note(from, None, String::from("Look"));
    let _unrun = window
        .app
        .update(Message::Chat(id, ChatMessage::NoteSend(1)));
    assert!(window.pane(id).is_making_copy() && window.said(id).is_empty());
    let failed = Arc::new(Err(String::from("git said no")));
    window.copy(id, CopyMessage::Made(failed));
    assert!(window.shows("No worktree was made, so nothing was sent: git said no"));
    // Only the person sends it back to the project folder.
    let _ = window.click("Use the project folder");
    let _ = window.app.update(Message::Chat(id, ChatMessage::Send));
    assert_eq!(window.said(id), ["Why are rows dropped?"]);
}

#[test]
fn the_choice_is_offered_only_in_a_repository_and_only_before_the_first_message() {
    let mut window = Window::new("offer");
    let plan = session(&window.dir);
    let plain = window.dir.join("notes");
    std::fs::create_dir_all(&plain).unwrap();
    window.chat(&plain, None);
    assert!(!window.shows("Its own copy"));
    let id = window.chat(&plan.repo, None);
    assert!(window.shows("Its own copy"));
    window.type_in(id, "Hello");
    let _ = window.app.update(Message::Chat(id, ChatMessage::Send));
    // By default the message went on at once, in the project folder.
    assert_eq!(window.said(id), ["Hello"]);
    assert!(!window.shows("Its own copy"));
    window.copy(id, CopyMessage::Choose(true));
    assert!(
        window
            .pane(id)
            .hold_for_copy(id, &ChatMessage::Send)
            .is_none()
    );
}

#[test]
fn a_narrow_chat_keeps_the_choice_inside_its_edge() {
    let mut window = Window::new("narrow");
    let plan = session(&window.dir);
    window.chat(&plan.repo, None);
    let size = iced::Size::new(380.0, 700.0);
    let mut ui = iced_test::Simulator::with_size(Default::default(), size, window.app.view());
    let found = ui.find("Show worktrees").unwrap();
    let bounds = found.bounds();
    assert!(bounds.x + bounds.width <= size.width, "{bounds:?}");
    assert!(bounds.height < 25.0, "on one line: {bounds:?}");
}

#[test]
fn a_chat_held_to_this_mac_puts_none_of_its_words_in_a_branch_name() {
    let mut window = Window::new("held-name");
    let plan = session(&window.dir);
    let id = window.chat(&plan.repo, None);
    window.copy(id, CopyMessage::Choose(true));
    window.type_in(id, "Fix the payroll\nand more");
    assert!(window.shows("New branch feat/session"));
    window.pane(id).local_only = false;
    assert!(window.shows("New branch feat/fix-the-payroll"));
}

#[test]
fn a_worktree_is_removed_by_a_second_click_and_its_branch_by_a_third() {
    let mut window = Window::new("remove");
    let plan = session(&window.dir);
    std::fs::write(plan.repo.join(".git/info/exclude"), ".env*\n").unwrap();
    std::fs::write(plan.path.join(".env.local"), "made up\n").unwrap();
    let id = window.chat(&plan.repo, None);
    let open = window.click("Show worktrees");
    window.until(open, |window| {
        window.list().is_some_and(|(_, pane)| pane.loaded())
    });
    assert!(window.shows("measuring"), "the sizes are not known yet");
    let list = window.open_list(id);
    assert!(!window.shows("measuring"));
    // A list that is open is used again.
    assert_eq!(window.open_list(id), list);
    let look = window.click("Remove...");
    window.until(look, |window| window.shows("Remove this worktree"));
    assert!(window.shows("Not in git, and perhaps your own. They go too: .env.local"));
    assert!(plan.path.is_dir(), "one click removes nothing");
    let _ = window.click("Keep it");
    let yes = WorktreesMessage::Confirm(plan.path.clone());
    let _ = window.app.update(Message::Worktrees(list, yes));
    assert!(plan.path.is_dir(), "a question taken back is no yes");
    let look = window.click("Remove...");
    window.until(look, |window| window.shows("Remove this worktree"));
    let remove = window.click("Remove this worktree");
    window.until(remove, |window| window.shows("Keep the branch"));
    assert!(!plan.path.exists());
    let branches = |plan: &worktree::Plan| run(&plan.repo, &["branch", "--list", "feat/t"]);
    assert_eq!(branches(&plan), "feat/t");
    let delete = window.click("Delete the branch feat/t");
    window.until(delete, |window| window.shows("Deleted the branch feat/t."));
    assert_eq!(branches(&plan), "");
}

#[test]
fn a_worktree_a_chat_is_open_in_or_with_work_in_it_stays() {
    let mut window = Window::new("stay");
    let plan = session(&window.dir);
    let id = window.chat(&plan.path, None);
    assert!(window.shows("This worktree"));
    window.open_list(id);
    let refused = "Nothing was removed. A chat is open in it. Close the chat first.";
    let look = window.click("Remove...");
    window.until(look, |window| window.shows(refused));
    let _ = window.app.update(Message::ClosePane(id));
    commit(&plan.path, "b.txt");
    let refused = "Nothing was removed. 1 commit is on no other branch and no remote. Push or merge the branch first.";
    let look = window.click("Remove...");
    window.until(look, |window| window.shows(refused));
    assert!(plan.path.join("b.txt").is_file());
}

#[test]
fn build_output_is_cleared_by_a_second_click_while_the_worktree_stays() {
    let mut window = Window::new("clear");
    let plan = session(&window.dir);
    let id = window.chat(&plan.repo, None);
    window.open_list(id);
    assert!(!window.shows("Clear build output..."));
    let target = plan.path.join("target");
    std::fs::create_dir_all(target.join("debug")).unwrap();
    let tag = "Signature: 8a477f597d28d172789f06886806bc55\n# created by cargo\n";
    std::fs::write(target.join("CACHEDIR.TAG"), tag).unwrap();
    std::fs::write(target.join("debug/app"), vec![1; 2_000_000]).unwrap();
    window.open_list(id);
    let look = window.click("Clear build output...");
    window.until(look, |window| window.shows("Delete the build output"));
    assert!(target.is_dir(), "one click clears nothing");
    let clear = window.click("Delete the build output");
    window.until(clear, |window| {
        !target.exists() && window.list().is_some_and(|(_, pane)| pane.settled())
    });
    assert!(plan.path.join("a.txt").is_file());
    assert!(!window.shows("Clear build output..."));
}

#[test]
fn the_list_opens_from_the_palette_and_from_a_project_s_work() {
    let timers = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _timers = timers.enter();
    let mut window = Window::new("doors");
    let plan = session(&window.dir);
    let plain = window.dir.join("notes");
    std::fs::create_dir_all(&plain).unwrap();
    window.chat(&plain, None);
    let _ = window
        .app
        .update(Message::PaletteRun(Some(Command::Worktrees)));
    assert!(window.list().is_none());
    let told = window.app.notice.as_ref().map(|(_, told)| told.as_str());
    assert!(told.is_some_and(|told| told.contains("not in a git repository")));
    // The project of the tab on show, not the folder of the pane in it.
    window.chat(&plain, Some(&plan.repo));
    let _ = window
        .app
        .update(Message::PaletteRun(Some(Command::Worktrees)));
    let listed = window.list().map(|(id, pane)| (id, pane.folder.clone()));
    let (id, folder) = listed.unwrap();
    assert_eq!(folder, plan.repo);
    let _ = window.app.update(Message::ClosePane(id));
    let folder = plan.path.to_string_lossy().into_owned();
    let _ = window.app.open_tab(TabSpec {
        title: String::from("Work"),
        named: false,
        tree: Tree::Pane(PaneSpec {
            title: None,
            kind: PaneKind::Work {
                directory: Some(folder),
                everything: false,
            },
        }),
        focus: Some(0),
        maximized: false,
        project: None,
    });
    let _ = window.click("Worktrees");
    // From inside a worktree the list is still the whole project's.
    assert_eq!(
        window.list().map(|(_, pane)| &pane.folder),
        Some(&plan.repo)
    );
}

#[test]
fn a_kept_chat_in_a_worktree_opens_again_in_its_project() {
    let mut window = Window::new("reopen");
    let plan = session(&window.dir);
    let project = plan.repo.to_string_lossy().into_owned();
    let _ = window.app.open_project(&project);
    let id = window.chat(&plan.path, Some(&plan.repo));
    window.type_in(id, "Why are rows dropped?");
    let _ = window.app.update(Message::Chat(id, ChatMessage::Send));
    let _ = window.app.update(Message::ClosePane(id));
    let kept = window.app.recent.first().map(|entry| entry.id.clone());
    let _ = window.app.update(Message::Reopen(kept.unwrap()));
    assert_eq!(window.app.tab().project.as_deref(), Some(project.as_str()));
}
