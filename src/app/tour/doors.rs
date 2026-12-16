//! What lies between a tour and the app: what must be a stand-in before one
//! starts, how the window's listeners hear it, and how it answers a request.

use std::ffi::OsString;
use std::path::Path;

use iced::{Event, Task};

use super::super::chat::ChatMessage;
use super::super::running::RunAnswer;
use super::super::selftest::told_permit;
use super::super::{App, Body, Message, is_release, key_message, rail};
use crate::chat::Agent;

/// Whether nothing a tour starts is real: every agent, the tracker, GitHub
/// and the devices must be named, and each must be one of the stand-ins.
pub fn stand_ins(named: impl Fn(&str) -> Option<OsString>) -> Result<(), String> {
    let agents = Agent::ALL.iter().map(|agent| agent.override_env());
    let others = [
        crate::work::ENV_BIN,
        crate::review::ENV_BIN,
        crate::review::rabbit::ENV_BIN,
        "KRANG_XCRUN_BIN",
        "KRANG_ADB_BIN",
        "KRANG_EMULATOR_BIN",
    ];
    for name in agents.chain(others) {
        let program = named(name).unwrap_or_default();
        let file = Path::new(&program).file_name().unwrap_or_default();
        let file = file.to_string_lossy();
        if !file.starts_with("fake-") && !file.starts_with("demo-") {
            return Err(format!("a tour needs {name} to name a stand-in"));
        }
    }
    if named("KRANG_STATE_DIR").is_none_or(|dir| dir.is_empty()) {
        return Err(String::from("a tour needs KRANG_STATE_DIR"));
    }
    Ok(())
}

/// Whether a tour may start at all. It is asked before the app is.
pub fn ready() -> Result<(), String> {
    stand_ins(|name| std::env::var_os(name))
}

/// Gives the window's own listeners an event of the tour. iced tells them
/// about the person's events only.
pub fn heard(app: &App, event: &Event, status: iced::event::Status) -> Task<Message> {
    let keys = key_message(event, status);
    let review = app.review_key(event, status);
    let edge = rail::held_message(event).filter(|_| app.rail_state.held);
    let released = app.tab_drag.is_some() && is_release(event);
    let tab = released.then_some(Message::TabReleased);
    let messages = keys.into_iter().chain(review).chain(edge).chain(tab);
    Task::batch(messages.map(Task::done))
}

/// Answers the request on show, when the self-test was told what to say:
/// the chat's first, and then a command `kd` wants to run.
pub fn answer(app: &App) -> Task<Message> {
    let Some(allow) = told_permit() else {
        return Task::none();
    };
    let chat = app.panes.iter().find_map(|(id, pane)| match &pane.body {
        Body::Chat(chat) => Some((*id, chat.permit_number()?)),
        _ => None,
    });
    let command = app.commands.current().map(|(number, _)| number);
    match (chat, command) {
        (Some((id, number)), _) => {
            let answer = ChatMessage::Permit { number, allow };
            Task::done(Message::Chat(id, answer))
        }
        (None, Some(number)) => Task::done(Message::RunAnswer(RunAnswer { number, allow })),
        (None, None) => Task::none(),
    }
}
