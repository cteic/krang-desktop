//! Where a chat works: the folder it opened in, or a worktree of its own on
//! a new branch. The person chooses before the first message, and the
//! worktree is made when that message is sent. While one is chosen and not
//! made, nothing can be sent, so no agent starts in the project folder
//! because a worktree failed. `crate::shell::worktree` makes it.

use std::sync::Arc;

use iced::widget::{button, column, container, row, text, text_input};
use iced::{Element, Length, Padding, Task};

use crate::app::{App, Body, Message};
use crate::shell::layout::expand_home;
use crate::shell::worktree::{self, Checkout, Place};
use crate::style::{self, size, space};

use super::{ChatMessage, ChatPane};

#[derive(Debug, Clone)]
pub enum CopyMessage {
    /// Work in a new worktree, or in the folder the chat opened in.
    Choose(bool),
    /// What the person calls the work, which names the branch.
    Name(String),
    /// The worktree was made, or why it was not.
    Made(Arc<Result<Place, String>>),
    /// Show the list of the project's worktrees.
    List,
}

/// The choice, until the worktree is made. Not saved: after a restart a
/// chat with nothing said is back on the folder it opened in.
#[derive(Default)]
pub struct OwnCopy {
    chosen: bool,
    name: String,
    /// The message that waits for the worktree now being made.
    waiting: Option<ChatMessage>,
    /// Why the last try made none.
    failed: Option<String>,
}

/// The checkout a chat's folder is in. None for a folder in no repository.
pub(super) fn checkout_of(directory: Option<&str>) -> Option<Checkout> {
    worktree::checkout(&expand_home(directory?))
}

impl ChatPane {
    /// Reads the branch again: an agent may have changed it in its turn.
    pub(super) fn look_at_checkout(&mut self) {
        self.checkout = checkout_of(self.directory.as_deref());
    }

    /// Whether a message is held back until a worktree is made.
    pub(in crate::app) fn is_making_copy(&self) -> bool {
        self.copy.waiting.is_some()
    }

    fn may_choose(&self) -> bool {
        self.checkout.is_some() && self.transcript.items.is_empty() && !self.is_making_copy()
    }

    /// Takes the person's choice or the name they type.
    pub(in crate::app) fn copy_choice(&mut self, message: CopyMessage) {
        match message {
            // The way back to the folder is open after a failure too.
            CopyMessage::Choose(own) if !own && !self.is_making_copy() => {
                *self.copy = OwnCopy::default();
            }
            CopyMessage::Choose(_) if self.may_choose() => {
                self.copy.chosen = true;
                self.copy.failed = None;
            }
            CopyMessage::Name(name) if !self.is_making_copy() => self.copy.name = name,
            _ => {}
        }
    }

    /// What names the branch: the typed name, or the first line of the first
    /// message. A chat held to this Mac is named after nothing that was
    /// written in it, because a branch name leaves this Mac with a push.
    fn copy_title(&self) -> String {
        let name = self.copy.name.trim();
        if !name.is_empty() {
            return String::from(name);
        }
        if self.local_only {
            return String::new();
        }
        let typed = self.typed();
        let line = typed.lines().find(|line| !line.trim().is_empty());
        line.unwrap_or_default().to_string()
    }

    /// Holds a message that would start a turn when a worktree is chosen and
    /// not there yet, and makes the worktree off the window's thread. None
    /// when the message may go on.
    pub(in crate::app) fn hold_for_copy(
        &mut self,
        id: u64,
        message: &ChatMessage,
    ) -> Option<Task<Message>> {
        if self.is_making_copy() {
            return Some(Task::none());
        }
        let empty = matches!(message, ChatMessage::Send) && self.typed().is_empty();
        if !self.copy.chosen || empty {
            return None;
        }
        let (folder, title) = (
            self.directory.as_deref().map(expand_home),
            self.copy_title(),
        );
        self.copy.waiting = Some(message.clone());
        self.copy.failed = None;
        Some(Task::perform(
            async move {
                let made = tokio::task::spawn_blocking(move || match folder {
                    Some(folder) => {
                        worktree::start(&folder, "", &title, &worktree::Settings::load())
                    }
                    None => Err(String::from("the chat has no project folder")),
                });
                made.await.unwrap_or_else(|error| Err(error.to_string()))
            },
            move |made| Message::Chat(id, ChatMessage::OwnCopy(CopyMessage::Made(Arc::new(made)))),
        ))
    }

    /// Moves the chat to the worktree that was made and gives back the
    /// message that waited. With no worktree the message stays in its box,
    /// nothing is sent, and the chat says why.
    pub(in crate::app) fn settle_copy(
        &mut self,
        made: &Result<Place, String>,
    ) -> Option<ChatMessage> {
        let waited = self.copy.waiting.take()?;
        match made {
            Ok(Place::Worktree(plan)) => {
                *self.copy = OwnCopy::default();
                self.directory = Some(plan.path.to_string_lossy().into_owned());
                self.look_at_checkout();
                Some(waited)
            }
            Ok(Place::Folder(_)) => {
                self.copy.failed = Some(String::from("the folder is not a git repository"));
                None
            }
            Err(error) => {
                self.copy.failed = Some(error.clone());
                None
            }
        }
    }

    /// The folder and branch for the pane's header, such as
    /// `~/src/demo-api on trunk`. `short` gives the folder's name alone.
    pub(in crate::app) fn workplace(&self, short: bool) -> String {
        let folder = match self.directory.as_deref().map(expand_home) {
            Some(folder) if short => folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Some(folder) => style::tilde(&folder),
            None => String::from("~"),
        };
        let branch = self.checkout.as_ref().map(|checkout| &checkout.branch);
        match branch {
            Some(Some(branch)) => format!("{folder} on {branch}"),
            Some(None) => format!("{folder} on no branch"),
            None => folder,
        }
    }

    /// The choice in an empty chat, when its folder is a git repository.
    pub(super) fn copy_view(&self, id: u64) -> Option<Element<'_, ChatMessage>> {
        let checkout = self.checkout.as_ref()?;
        let making = self.is_making_copy();
        let meta = |words: String| text(words).size(size::META).style(style::muted);
        let press = |words: &'static str, chosen: bool, message: CopyMessage| {
            button(
                text(words)
                    .size(size::LABEL)
                    .font(style::ui_medium())
                    .style(style::inherit),
            )
            .padding(Padding::from([space::XS, space::L]))
            .style(style::segment(chosen))
            .on_press_maybe((!making).then_some(ChatMessage::OwnCopy(message)))
        };
        let here = match checkout.linked {
            true => "This worktree",
            false => "Project folder",
        };
        let own = self.copy.chosen;
        let choice = container(
            row![
                press(here, !own, CopyMessage::Choose(false)),
                press("Its own copy", own, CopyMessage::Choose(true)),
            ]
            .spacing(space::XXS),
        )
        .padding(space::XXS)
        .style(style::segments);
        let list = button(
            text("Show worktrees")
                .size(size::LABEL)
                .wrapping(text::Wrapping::None)
                .style(style::inherit),
        )
        .padding(Padding::from([space::XS, space::L]))
        .style(style::quiet)
        .on_press(ChatMessage::OwnCopy(CopyMessage::List));
        let mut page = column![
            row![meta(String::from("Where it works")), choice, list]
                .spacing(space::L)
                .align_y(iced::Alignment::Center)
                .wrap()
                .vertical_spacing(space::XS)
        ]
        .spacing(space::M);
        if own {
            let name = text_input(
                "Name it, or leave this for the first message",
                &self.copy.name,
            )
            .id(Self::copy_name_id(id))
            .size(size::BODY)
            .padding(Padding::from([space::XS, space::L]))
            .style(style::input)
            .on_input_maybe(
                (!making).then_some(|name| ChatMessage::OwnCopy(CopyMessage::Name(name))),
            );
            let branch = match self.copy_title() {
                title if title.is_empty() && !self.local_only => {
                    String::from("A new branch, named after your first message.")
                }
                title => format!("New branch {}", worktree::branch_for(&title)),
            };
            page = page.push(name).push(meta(branch)).push(meta(String::from(
                "A second folder of this project (a git worktree), made when you send. It starts from the project's default branch, without changes you have not committed.",
            ))).push(meta(String::from(
                "Files git does not track are not in it, such as .env and installed dependencies. They are not copied for you.",
            )));
        }
        Some(page.width(Length::Fill).into())
    }

    /// The line over the message box while a worktree is made, or after one
    /// could not be.
    pub(super) fn copy_notice(&self) -> Option<Element<'_, ChatMessage>> {
        let words = |words: String| text(words).size(size::LABEL).width(Length::Fill);
        let inside = match (&self.copy.waiting, &self.copy.failed) {
            (Some(_), _) => row![words(String::from(
                "Making the worktree. Your message goes when it is ready."
            ))],
            (None, Some(why)) => row![
                words(format!("No worktree was made, so nothing was sent: {why}")),
                button(
                    text(match self.checkout.as_ref().is_some_and(|at| at.linked) {
                        true => "Use this worktree",
                        false => "Use the project folder",
                    })
                    .size(size::LABEL)
                    .font(style::ui_strong())
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
                )
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press(ChatMessage::OwnCopy(CopyMessage::Choose(false))),
            ],
            (None, None) => return None,
        };
        let look: fn(&iced::Theme) -> container::Style = match self.copy.failed {
            Some(_) => style::well_bad,
            None => style::notice,
        };
        Some(
            container(inside.spacing(space::L).align_y(iced::Alignment::Center))
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(look)
                .into(),
        )
    }

    pub(in crate::app) fn copy_name_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("copy-name-{id}"))
    }
}

impl App {
    /// The person's choice of where a chat works, or the worktree made for
    /// it. The message that waited goes on only when there is a worktree.
    pub(in crate::app) fn chat_copy(&mut self, id: u64, message: CopyMessage) -> Task<Message> {
        let chat = match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Chat(chat)) => Some(chat),
            _ => None,
        };
        match (message, chat) {
            (CopyMessage::List, _) => self.show_worktrees(Some(id)),
            (CopyMessage::Made(made), Some(chat)) => {
                let Some(waited) = chat.settle_copy(&made) else {
                    return Task::none();
                };
                let told = match &*made {
                    Ok(Place::Worktree(plan)) if plan.fetch_stopped => self.say(format!(
                        "This chat works on branch {}, from what was on disk: the fetch took over a minute and was stopped",
                        plan.branch
                    )),
                    Ok(Place::Worktree(plan)) => self.say(format!(
                        "This chat works on branch {}, from {}",
                        plan.branch, plan.base
                    )),
                    _ => Task::none(),
                };
                Task::batch([told, self.chat(id, waited)])
            }
            // The chat was closed while its worktree was made.
            (CopyMessage::Made(made), None) => match &*made {
                Ok(Place::Worktree(plan)) => self.say(format!(
                    "That chat was closed. Its worktree is at {}, and the list of worktrees can remove it",
                    style::tilde(&plan.path)
                )),
                _ => Task::none(),
            },
            (message, Some(chat)) => {
                chat.copy_choice(message);
                Task::none()
            }
            (_, None) => Task::none(),
        }
    }
}
