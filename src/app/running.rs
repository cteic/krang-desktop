//! A command `kd` wants to type into a new terminal. It waits here, on a
//! card above the panes, until the person answers. `crate::chat::permit`
//! has the rules: only Allow once says yes, and only to the one on show.
//!
//! The app cannot tell an agent from the person in a terminal, so it asks
//! about every command, whoever typed `kd`.

use std::time::Instant;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding, Task};

use super::tool::ToolCall;
use super::{App, Body, Message, PaneKind, PaneSpec};
use crate::chat::permit::{self, Ask, Queue, Reply};
use crate::kd::protocol::{Command, PERMIT_ANSWER_WITHIN, Response, Verdict};
use crate::shell::alerts::{Source, What};
use crate::shell::notify;
use crate::style::{self, measure, size, space};

pub const PANE_CLOSED: &str = "The pane that asked has closed, so the command did not run.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunAnswer {
    pub number: u64,
    pub allow: bool,
}

/// A held request. `kd` prints the reason for a no and exits with 1.
pub struct Held(ToolCall);

impl Reply for Held {
    fn send(&self, verdict: &Verdict) -> bool {
        self.0.answer(match verdict {
            Verdict::Allow => Response::done(),
            Verdict::Deny(why) => Response::err(why.clone()),
        })
    }
}

pub type Commands = Queue<Held>;

impl App {
    /// Holds a command for the person, or takes out one whose time ran out.
    pub(super) fn hold_command(&mut self, call: ToolCall) {
        if call.lapsed {
            self.commands.lapse(|held| held.0.same(&call));
            return;
        }
        let Command::Term {
            directory,
            command: Some(command),
            ..
        } = &call.request.command
        else {
            call.answer(Response::err("there is no command to ask about"));
            return;
        };
        if self.locate(call.request.pane).is_none() {
            call.answer(Response::err("the calling pane has closed"));
            return;
        }
        if let Some(directory) = directory.as_deref().filter(|path| !is_dir(path)) {
            call.answer(Response::err(format!("{directory} is not a directory")));
            return;
        }
        let ask = Ask {
            tool: String::from("terminal"),
            input: serde_json::json!({ "command": command, "directory": directory.as_deref().map_or_else(|| String::from("not given"), from_home) }),
            id: String::new(),
        };
        // The note leaves the command out: it may show on a locked screen.
        let pane = call.request.pane;
        let refused = self.commands.push(ask, Held(call)).is_some();
        if !refused {
            let note = notify::Note {
                title: String::from("A command waits for you"),
                body: String::from("Allow it or deny it in Krang Desktop."),
                kind: notify::Kind::NeedsYou,
            };
            let (what, from) = (What::NeedsYou, Source::Chat);
            self.raise(pane, what, from, Some(note), 0.0);
        }
    }

    /// The person's answer to the command on show. It runs only when the
    /// yes reached the one who asked: a late yes runs nothing.
    pub(super) fn answer_command(&mut self, answer: RunAnswer) -> Task<Message> {
        let RunAnswer { number, allow } = answer;
        if !allow {
            self.commands.deny(number);
            return Task::none();
        }
        let asked = self
            .commands
            .reply(number)
            .map(|held| held.0.request.clone());
        let allowed = self
            .commands
            .allow_once(number, Instant::now())
            .is_some_and(|answered| answered.allowed);
        let Some(request) = asked.filter(|_| allowed) else {
            return Task::none();
        };
        let Command::Term {
            directory,
            command,
            down,
        } = request.command
        else {
            return Task::none();
        };
        // It was there when the person was asked. A shell in some other
        // folder is not what they said yes to.
        if let Some(gone) = directory.as_deref().filter(|path| !is_dir(path)) {
            return self.say(format!("{gone} has gone, so the command did not run."));
        }
        let kind = PaneKind::Terminal {
            directory,
            commands: command.into_iter().collect(),
        };
        self.split_beside(request.pane, PaneSpec { title: None, kind }, down, false)
    }

    /// Says no to what a closed pane had asked for.
    pub(super) fn drop_commands_of(&mut self, pane: u64) {
        self.commands
            .deny_where(|held| held.0.request.pane == pane, PANE_CLOSED);
    }

    /// The card is above the panes in every tab, so it is in front of the
    /// person unless something covers the window.
    pub(super) fn mark_commands(&mut self) {
        let visible = self.palette.is_none() && self.switcher.is_none() && !self.breaks.blocking();
        self.commands.on_show(visible, Instant::now());
    }

    /// Who asks, by the name on the pane.
    fn asker(&self, pane: u64) -> String {
        let found = self.panes.get(&pane);
        let title = found.and_then(|pane| pane.title.as_deref());
        match (found.map(|pane| &pane.body), title) {
            (Some(Body::Chat(chat)), None) => format!("The {} chat", chat.agent.label()),
            (Some(Body::Chat(chat)), Some(title)) => {
                format!(
                    "The {} chat \"{}\"",
                    chat.agent.label(),
                    permit::visible(title)
                )
            }
            (_, Some(title)) => format!("The terminal \"{}\"", permit::visible(title)),
            (_, None) => String::from("A terminal"),
        }
    }

    pub(super) fn command_card(&self) -> Element<'_, Message> {
        let (Some((number, _)), Some(shown)) = (self.commands.current(), self.commands.shown())
        else {
            return Space::new().into();
        };
        let pane = self.commands.reply(number).map(|held| held.0.request.pane);
        let who = pane.map(|pane| self.asker(pane)).unwrap_or_default();
        let more = self.commands.len() - 1;
        let answer = |label, look: fn(&iced::Theme, button::Status) -> button::Style, allow| {
            button(
                text(label)
                    .size(size::LABEL)
                    .font(style::ui_strong())
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding::from([space::XS, space::XL]))
            .style(look)
            .on_press(Message::RunAnswer(RunAnswer { number, allow }))
        };
        let heading = row![
            text(format!("{who} asks to run this in a new terminal"))
                .size(size::LABEL)
                .font(style::ui_strong())
                .width(Length::Fill)
        ]
        .push((more > 0).then(|| {
            text(format!("{more} more waiting"))
                .size(size::META)
                .style(style::muted)
        }))
        .spacing(space::S)
        .align_y(iced::Alignment::Center);
        let whole = container(
            scrollable(
                text(shown)
                    .size(size::MONO)
                    .font(style::mono())
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            )
            .direction(style::scroll_direction())
            .style(style::scrollbar),
        )
        .max_height(measure::PERMIT_MAX)
        .padding(Padding::from([space::M, space::L]))
        .width(Length::Fill)
        .style(style::well(false));
        let answers = row![
            text(format!(
                "Nothing runs until you answer. No answer in {} minutes is a no.",
                PERMIT_ANSWER_WITHIN.as_secs() / 60
            ))
            .size(size::META)
            .style(style::muted)
            .width(Length::Fill),
            answer("Deny", style::secondary, false),
            answer("Allow once", style::primary, true),
        ]
        .spacing(space::M)
        .align_y(iced::Alignment::Center);
        let card = container(column![heading, whole, answers].spacing(space::M))
            .padding(Padding::from([space::M, space::XL]))
            .width(Length::Fill)
            .style(style::notice);
        container(card)
            .padding(Padding::default().bottom(space::M))
            .into()
    }
}

/// A path with the home folder as `~`, as the panes write it.
fn from_home(path: &str) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .and_then(|home| std::fs::canonicalize(home).ok());
    match home.and_then(|home| full.strip_prefix(home).ok().map(std::path::PathBuf::from)) {
        Some(rest) if rest.as_os_str().is_empty() => String::from("~"),
        Some(rest) => format!("~/{}", rest.display()),
        None => full.display().to_string(),
    }
}

fn is_dir(path: &str) -> bool {
    std::path::Path::new(path).is_dir()
}

#[cfg(test)]
mod tests;
