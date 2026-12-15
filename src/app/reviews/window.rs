//! What the window does for a reviews pane: open an address, copy text,
//! open a chat beside with a draft, and refuse a review that must not be
//! sent. Nothing here writes to GitHub.

use iced::Task;

use crate::chat::Agent;
use crate::review::{rabbit, rules};
use crate::shell::layout::{self, PaneKind, PaneSpec};

use super::super::{App, Body, Message, Pane};
use super::{ReviewsMessage, ReviewsPane, Selected};

/// Why a branch's diff must stay on this Mac, when it must: a chat that
/// is kept to local models works in that folder.
pub fn held(local_only: &[std::path::PathBuf], folder: &std::path::Path) -> Option<String> {
    // One folder reached through a link is one folder.
    let real = std::fs::canonicalize(folder).ok();
    let same = |chat: &std::path::PathBuf| {
        chat == folder || (real.is_some() && std::fs::canonicalize(chat).ok() == real)
    };
    local_only.iter().any(same).then(|| {
        String::from("Not sent: a chat in this folder is kept to local models, so its work stays on this Mac.")
    })
}

impl App {
    fn reviews_pane(&mut self, id: u64) -> Option<&mut ReviewsPane> {
        match self.panes.get_mut(&id) {
            Some(Pane {
                body: Body::Reviews(pane),
                ..
            }) => Some(pane),
            _ => None,
        }
    }

    /// The folders of the registered projects, as the sidebar orders them.
    pub(in crate::app) fn review_folders(&self) -> Vec<String> {
        let ordered = self.projects.ordered();
        ordered
            .into_iter()
            .map(|project| project.path.clone())
            .collect()
    }

    /// The folders of the chats that are kept to local models.
    fn local_only_folders(&self) -> Vec<std::path::PathBuf> {
        let chats = self.panes.values().filter_map(|pane| match &pane.body {
            Body::Chat(chat) if chat.local_only => {
                chat.directory.as_deref().map(layout::expand_home)
            }
            _ => None,
        });
        chats.collect()
    }

    /// A reviews pane's message. A review is refused here when its diff
    /// must not leave the machine. A chat on feedback or findings opens
    /// beside the pane with the brief typed in and not sent.
    pub(in crate::app) fn reviews(&mut self, id: u64, message: ReviewsMessage) -> Task<Message> {
        let folders = self.review_folders();
        let held_chats = self.local_only_folders();
        let Some(pane) = self.reviews_pane(id) else {
            return Task::none();
        };
        match message {
            ReviewsMessage::Open(url) => {
                if url.starts_with("https://github.com/") {
                    let _ = open::that_detached(url);
                }
                Task::none()
            }
            ReviewsMessage::Copy(copied) => Task::batch([
                iced::clipboard::write(copied),
                self.say(String::from("Copied")),
            ]),
            ReviewsMessage::Review | ReviewsMessage::ConfirmReview => {
                let folder = pane
                    .branch()
                    .map(|(project, branch)| layout::expand_home(branch.folder(&project.folder)));
                pane.refused = folder.and_then(|folder| held(&held_chats, &folder));
                match pane.refused {
                    Some(_) => Task::none(),
                    None => pane.update(id, message, folders),
                }
            }
            ReviewsMessage::Start(agent) => self.review_chat(id, agent),
            message => {
                let task = pane.update(id, message, folders);
                self.save();
                task
            }
        }
    }

    fn review_chat(&mut self, id: u64, agent: Agent) -> Task<Message> {
        let Some(pane) = self.reviews_pane(id) else {
            return Task::none();
        };
        let drafted = match (&pane.selected, pane.pull(), pane.branch()) {
            (Some(Selected::Pull(slug, number)), Some((project, pull)), _) => {
                let listing = project.pulls.as_ref().and_then(|pulls| pulls.as_ref().ok());
                let stack = listing
                    .map_or_else(Vec::new, |listing| rules::stack_of(&listing.pulls, *number));
                Some((
                    format!("#{number}"),
                    project.folder.clone(),
                    rules::brief(slug, pull, &stack),
                ))
            }
            (_, _, Some((project, branch))) => pane.stored().map(|stored| {
                let folder = branch.folder(&project.folder).to_string();
                (
                    branch.name.clone(),
                    folder,
                    rabbit::brief(&branch.name, &branch.base, stored),
                )
            }),
            _ => None,
        };
        let Some((name, folder, brief)) = drafted else {
            return Task::none();
        };
        if !self.available.contains(&agent) {
            return self.say(format!("{} is not installed", agent.label()));
        }
        let opened = self.next_id;
        let spec = PaneSpec {
            title: Some(format!("{name} · {}", agent.label())),
            kind: PaneKind::Chat {
                agent,
                directory: Some(folder),
                mode: crate::chat::Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(false),
                draft: String::new(),
            },
        };
        let task = self.split_beside(id, spec, false, true);
        if let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&opened)
        {
            chat.draft = iced::widget::text_editor::Content::with_text(&brief);
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_folder_with_a_local_only_chat_is_never_sent_for_review() {
        let chats = [PathBuf::from("/Users/demo/src/demo-api-worktrees/payroll")];
        assert!(held(&chats, &chats[0]).is_some_and(|why| why.starts_with("Not sent:")));
        assert_eq!(
            held(&chats, std::path::Path::new("/Users/demo/src/demo-api")),
            None
        );
        assert_eq!(held(&[], &chats[0]), None);
    }
}
