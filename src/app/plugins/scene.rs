//! The self-test's hand on the plugins page, for pictures. `plugins` shows
//! the list, `plugins-open` opens the row with the most to look at,
//! `plugins-ask` also asks to switch its Claude Code copy off, and
//! `plugins-failed` says yes to that, which a made-up CLI refuses.

use std::time::Duration;

use iced::Task;

use super::super::selftest::Step;
use super::super::{App, Body, Message, Pinned};
use super::PluginsMessage;
use crate::chat::Agent;
use crate::plugins::act::Verb;

fn again(number: u32) -> Task<Message> {
    let wait = tokio::time::sleep(Duration::from_millis(200));
    Task::perform(wait, move |()| Message::SelfTest(Step::Show(number)))
}

pub fn show(app: &App, show: &str, number: u32) -> Task<Message> {
    let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
        Body::Plugins(plugins) => Some((*id, plugins.as_ref())),
        _ => None,
    });
    let Some((id, pane)) = found else {
        let open = Task::done(Message::Pinned(Pinned::Plugins));
        return match show {
            "plugins" => open,
            _ => Task::batch([open, again(number)]),
        };
    };
    if show == "plugins" {
        return Task::none();
    }
    if !pane.loaded() {
        return again(number);
    }
    let send = |message| Task::done(Message::Plugins(id, message));
    let Some(row) = pane.rows.iter().max_by_key(|row| row.flags()) else {
        return Task::none();
    };
    if pane.open.as_ref() != Some(&row.key) {
        let open = send(PluginsMessage::Open(row.key.clone()));
        return match show {
            "plugins-open" => open,
            _ => Task::batch([open, again(number)]),
        };
    }
    let claude = row
        .plugins
        .iter()
        .find(|plugin| plugin.agent == Agent::Claude);
    match (show, pane.asking(), claude) {
        ("plugins-ask" | "plugins-failed", None, Some(plugin)) if pane.outcome.is_none() => {
            let ask = send(PluginsMessage::Ask(
                Agent::Claude,
                Verb::Disable,
                plugin.id.clone(),
            ));
            match show {
                "plugins-ask" => ask,
                _ => Task::batch([ask, again(number)]),
            }
        }
        ("plugins-failed", Some(asked), _) => send(PluginsMessage::Confirm(asked)),
        _ => Task::none(),
    }
}
