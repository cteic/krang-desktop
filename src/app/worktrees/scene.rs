//! The self-test's hand on the list of worktrees and on a chat with a
//! worktree of its own, for pictures. The repositories are made up and real:
//! git reads them as it would the person's. `worktrees` shows the list,
//! `worktrees-<name>` asks to remove the one called that, `worktrees-clear`
//! asks to clear the first build output, and `worktrees-removed` says yes
//! for `old-export`. `own-copy` chooses a copy in an empty chat, and
//! `own-copy-sent` sends a message in one.

use std::path::PathBuf;
use std::time::Duration;

use iced::Task;
use iced::widget::text_editor::{Action, Edit};

use super::super::chat::{ChatMessage, CopyMessage};
use super::super::selftest::Step;
use super::super::{App, Body, Message};
use super::{Stage, WorktreesMessage};

fn again(number: u32) -> Task<Message> {
    let wait = tokio::time::sleep(Duration::from_millis(200));
    Task::perform(wait, move |()| Message::SelfTest(Step::Show(number)))
}

fn own_copy(app: &App, show: &str) -> Task<Message> {
    let chat = app
        .panes
        .iter()
        .find_map(|(id, pane)| matches!(pane.body, Body::Chat(_)).then_some(*id));
    let Some(id) = chat else {
        return Task::none();
    };
    let send = |message| Task::done(Message::Chat(id, message));
    let choose = send(ChatMessage::OwnCopy(CopyMessage::Choose(true)));
    if show == "own-copy" {
        let name = CopyMessage::Name(String::from("Keep blank dates"));
        return choose.chain(send(ChatMessage::OwnCopy(name)));
    }
    let words = Edit::Paste(std::sync::Arc::new(String::from(
        "Keep rows with a blank date",
    )));
    choose
        .chain(send(ChatMessage::Draft(Action::Edit(words))))
        .chain(send(ChatMessage::Send))
}

pub fn show(app: &App, show: &str, number: u32) -> Task<Message> {
    if show.starts_with("own-copy") {
        return own_copy(app, show);
    }
    let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
        Body::Worktrees(pane) => Some((*id, pane.as_ref())),
        _ => None,
    });
    let Some((id, pane)) = found else {
        let open = Task::done(Message::ShowWorktrees(None));
        return Task::batch([open, again(number)]);
    };
    if !pane.settled() {
        return again(number);
    }
    let send = |message| Task::done(Message::Worktrees(id, message));
    let named = |name: &str| -> Option<PathBuf> {
        let mut paths = pane.rows.iter().map(|row| &row.entry.path);
        paths.find(|path| path.ends_with(name)).cloned()
    };
    match (show.strip_prefix("worktrees-"), &pane.stage) {
        (Some("removed"), Stage::Asking(plan)) => {
            send(WorktreesMessage::Confirm(plan.path().to_path_buf()))
        }
        (Some("removed"), Stage::Nothing) if pane.outcome.is_none() => match named("old-export") {
            Some(path) => Task::batch([send(WorktreesMessage::AskRemove(path)), again(number)]),
            None => Task::none(),
        },
        (Some("clear"), Stage::Nothing) => {
            let built = |path: &PathBuf| pane.sizes.get(path).is_some_and(|p| p.build.is_some());
            let mut paths = pane.rows.iter().map(|row| row.entry.path.clone());
            match paths.find(built) {
                Some(path) => send(WorktreesMessage::AskClear(path)),
                None => Task::none(),
            }
        }
        (Some(name), Stage::Nothing) => match named(name) {
            Some(path) => send(WorktreesMessage::AskRemove(path)),
            None => Task::none(),
        },
        _ => Task::none(),
    }
}
