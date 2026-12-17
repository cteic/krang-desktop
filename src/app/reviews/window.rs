//! What the window does for a reviews pane: open an address, copy text,
//! open a chat beside with a draft, and refuse a review that must not be
//! sent or pushed. Nothing here writes to GitHub.

use iced::Task;

use crate::chat::Agent;
use crate::review::{rabbit, rules};
use crate::shell::layout::{self, PaneKind, PaneSpec};

use super::super::{App, Body, Message, Pane};
use super::screen::Act;
use super::{ReviewsMessage, ReviewsPane, Selected, update};

/// What a key does on the review screen. A field that has the keyboard
/// takes its own letters.
fn review_act(event: &iced::Event, status: iced::event::Status) -> Option<Act> {
    use iced::keyboard::Event::KeyPressed;
    match event {
        iced::Event::Keyboard(KeyPressed {
            modified_key,
            modifiers,
            ..
        }) if status == iced::event::Status::Ignored => {
            super::screen::act(modified_key, *modifiers)
        }
        _ => None,
    }
}

fn act_on((id, serial): (u64, u64), act: Act) -> Message {
    let act = super::screen::ScreenMessage::Act(act);
    Message::Reviews(id, ReviewsMessage::Screen(serial, act))
}

/// Why a branch's diff must stay on this Mac, when it must: a chat that
/// is kept to local models works in that folder, in a folder inside it or
/// in one that holds it.
pub fn held(local_only: &[std::path::PathBuf], folder: &std::path::Path) -> Option<String> {
    // One folder reached through a link is one folder.
    let real =
        |path: &std::path::Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let within = |a: &std::path::Path, b: &std::path::Path| a.starts_with(b) || b.starts_with(a);
    let same =
        |chat: &std::path::PathBuf| within(chat, folder) || within(&real(chat), &real(folder));
    local_only.iter().any(same).then(|| {
        String::from("Not sent: a chat that works in this folder is kept to local models, so its work stays on this Mac.")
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

    /// The review screen that has the keyboard, while nothing is open over
    /// the window: its pane, and which review it is.
    fn review_on_keys(&self) -> Option<(u64, u64)> {
        let over = self.palette.is_some() || self.switcher.is_some() || self.renaming.is_some();
        let id = self.focused_id().filter(|_| !over)?;
        let Body::Reviews(pane) = &self.panes.get(&id)?.body else {
            return None;
        };
        Some((id, pane.screen.as_ref()?.serial))
    }

    /// The keys of the review screen, while its pane has the keyboard and
    /// nothing is open over the window.
    pub(in crate::app) fn review_keys(&self) -> Option<iced::Subscription<Message>> {
        let screen = self.review_on_keys()?;
        let keys = iced::event::listen_with(|event, status, _window| review_act(&event, status));
        Some(keys.with(screen).map(|(screen, act)| act_on(screen, act)))
    }

    /// What one key says to the review screen that has the keyboard.
    pub(in crate::app) fn review_key(
        &self,
        event: &iced::Event,
        status: iced::event::Status,
    ) -> Option<Message> {
        Some(act_on(self.review_on_keys()?, review_act(event, status)?))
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
            return match message {
                ReviewsMessage::Reviewed(of, head, findings) => self.late(&of, head, &findings),
                ReviewsMessage::Ship(_, message) => match super::ship::late(&message) {
                    Some(words) => self.say(words),
                    None => Task::none(),
                },
                _ => Task::none(),
            };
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
            ReviewsMessage::Ask(agent) => self.ask_chat(id, agent),
            message @ (ReviewsMessage::Begin(_) | ReviewsMessage::Ship(..)) => {
                // Asked each time: a chat may have opened since the page did.
                let folder = pane.ship_folder();
                pane.kept_here = folder.and_then(|folder| held(&held_chats, &folder));
                pane.update(id, message, folders)
            }
            // The window has nothing of its own to keep after these.
            message @ ReviewsMessage::Screen(..) => pane.update(id, message, folders),
            message => {
                let task = pane.update(id, message, folders);
                self.save();
                task
            }
        }
    }

    /// A review finished after its pane was closed.
    fn late(
        &mut self,
        of: &Selected,
        head: String,
        findings: &Result<Vec<rabbit::Finding>, String>,
    ) -> Task<Message> {
        let Selected::Branch(_, name) = of else {
            return Task::none();
        };
        self.say(match findings {
            Ok(findings) => {
                update::keep(self.state_dir.as_deref(), of, head, findings);
                let found = rabbit::count(findings.len());
                format!("The review of {name} is done: {found}. It is kept in the Reviews pane.")
            }
            Err(why) => format!("The review of {name} did not finish: {why}"),
        })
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
        match drafted {
            Some(drafted) => self.drafted_chat(id, agent, drafted),
            None => Task::none(),
        }
    }

    /// A chat about the part of the diff the person is on.
    fn ask_chat(&mut self, id: u64, agent: Agent) -> Task<Message> {
        let screen = self
            .reviews_pane(id)
            .and_then(|pane| pane.screen.as_deref_mut());
        let Some(screen) = screen else {
            return Task::none();
        };
        let Some(question) = screen.question() else {
            return Task::none();
        };
        screen.dock = Default::default();
        let name = match &screen.target.change {
            super::screen::Work::Pull(pull) => format!("#{}", pull.number),
            super::screen::Work::Branch(branch) => branch.name.clone(),
        };
        let folder = screen.place().to_string();
        self.drafted_chat(id, agent, (name, folder, question))
    }

    /// Opens a read-only chat beside the pane, in a folder, with words
    /// typed in and not sent.
    fn drafted_chat(
        &mut self,
        id: u64,
        agent: Agent,
        (name, folder, brief): (String, String, String),
    ) -> Task<Message> {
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
        // The chat works in a folder of the worktree, or in one above it.
        for chat in [
            "/Users/demo/src/demo-api-worktrees/payroll/src/pay",
            "/Users/demo/src/demo-api-worktrees",
        ] {
            assert!(held(&[PathBuf::from(chat)], &chats[0]).is_some(), "{chat}");
        }
    }

    /// A chat kept to local models is looked for at every press, in the
    /// real window state.
    #[tokio::test]
    async fn a_branch_whose_work_stays_on_this_mac_is_not_pushed() {
        use super::super::ship::Step;
        use super::super::tests;
        let dir = std::env::temp_dir().join(format!("krang-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut app, _unrun) = App::boot(super::super::super::Options {
            fresh: true,
            state_dir: Some(dir.clone()),
            ..Default::default()
        });
        app.persist = false;
        let _ = app.update(Message::Pinned(super::super::super::Pinned::Reviews));
        let id = app.focused_id().unwrap();
        let made = tests::pane();
        let pane = app.reviews_pane(id).unwrap();
        pane.projects = made.projects;
        let _ = tests::open_branch(pane);
        let kept = |app: &mut App, step| {
            let _ = app.reviews(id, ReviewsMessage::Begin(step));
            app.reviews_pane(id).unwrap().kept_here.clone()
        };
        assert_eq!(kept(&mut app, Step::Open), None);
        let spec = PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent: Agent::Claude,
                directory: tests::branch().worktree,
                mode: crate::chat::Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(true),
                draft: String::new(),
            },
        };
        let _ = app.split_beside(id, spec, false, true);
        assert!(kept(&mut app, Step::Open).is_some_and(|why| why.starts_with("Not sent:")));
        if let Some(tool) = &app.tool {
            tool.close();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The real window state, in a state folder of its own.
    #[tokio::test]
    async fn a_pane_closed_before_its_review_is_done_loses_no_finding() {
        let dir = std::env::temp_dir().join(format!("krang-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut app, _unrun) = App::boot(super::super::super::Options {
            fresh: true,
            state_dir: Some(dir.clone()),
            ..Default::default()
        });
        app.persist = false;
        let folder = "/Users/demo/src/demo-api";
        let of = Selected::Branch(folder.into(), "fix/blank-dates".into());
        let finding = rabbit::Finding {
            file: String::from("src/import/rows.rs"),
            line: Some(88),
            severity: String::from("major"),
            text: String::from("A blank date still reaches the range check."),
        };
        let done = std::sync::Arc::new(Ok(vec![finding.clone()]));
        let gone = 9_999;
        let _ = app.reviews(gone, ReviewsMessage::Reviewed(of, "abc1234".into(), done));
        let kept = rabbit::kept(Some(&dir), folder, "fix/blank-dates");
        assert_eq!(kept.map(|kept| kept.findings), Some(vec![finding]));
        if let Some(tool) = &app.tool {
            tool.close();
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
