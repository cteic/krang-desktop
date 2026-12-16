//! What the window does for a preview pane: run its live picture while it
//! can be seen, and open a web pane or a chat beside it.

use std::path::{Path, PathBuf};

use iced::{Subscription, Task};

use crate::chat::{Agent, Mode, attach, leftover};
use crate::preview::picture::{self, Picture};
use crate::preview::tools::Tools;
use crate::preview::watch;
use crate::preview::{Platform, hub};
use crate::shell::layout::{self, PaneKind, PaneSpec};

use super::super::{App, Body, Message, NewPane};
use super::{PreviewMessage, PreviewPane};

/// Keeps the picture on show for a chat, and returns how the message
/// mentions it. It has a folder to itself, because an agent may be let
/// into the whole folder an attached file is in.
fn keep(state_dir: &Path, picture: &Picture) -> Result<String, String> {
    let name = format!("{}/screen-{:016x}", attach::ATTACHMENTS_DIR, picture.name());
    let folder = state_dir.join(&name);
    picture.save(&folder.join("screen.png"))?;
    Ok(format!("{name}/screen.png"))
}

/// What the chat opens with, for the person to finish and send.
fn draft(mention: &str, device: &str) -> String {
    format!("@{mention}\nThis is the app on {device}. ")
}

impl App {
    /// Reads the shown project's `package.json` once, when it comes on show.
    pub(in crate::app) fn note_native(&mut self) {
        let place = self.place();
        if self.native.as_ref().map(|(path, _)| path.as_str()) == place {
            return;
        }
        self.native = place.map(|path| {
            let native = crate::preview::project::of(&layout::expand_home(path)).is_some();
            (path.to_string(), native)
        });
    }

    /// Whether the project on show is an Expo or a React Native one.
    pub(in crate::app) fn is_native(&self) -> bool {
        self.native.as_ref().is_some_and(|(_, native)| *native)
    }

    /// Goes to the project's preview, or opens one beside the pane in use.
    pub(in crate::app) fn show_preview(&mut self) -> Task<Message> {
        let place = self.place().map(String::from);
        let open = self.tabs.iter().enumerate().find_map(|(index, tab)| {
            let mut ids = tab.grid.iter().map(|(_, id)| *id);
            let shown = |id: &u64| {
                matches!(
                    self.panes.get(id).map(|pane| &pane.body),
                    Some(Body::Preview(_))
                )
            };
            let id = ids.find(shown).filter(|_| tab.project == place)?;
            Some((index, id))
        });
        let Some((index, id)) = open else {
            return self.split(NewPane::Preview, false);
        };
        self.active = index;
        Task::batch([self.focus_id(id), self.show_tab()])
    }

    /// Looks for Xcode and the Android tools first, away from the window,
    /// to know which of the two panes this Mac can have.
    pub(in crate::app) fn preview_both(&mut self) -> Task<Message> {
        Task::perform(Tools::find(), Message::PreviewBothFound)
    }

    /// An iOS preview, and an Android one beside it taking half its room.
    /// A Mac with only one of the two gets that one, and a line saying why.
    pub(in crate::app) fn preview_both_found(&mut self, tools: &Tools) -> Task<Message> {
        let (ios, android) = (tools.xcrun.is_some(), tools.adb.is_some());
        let platforms: Vec<Platform> = [(Platform::Ios, ios), (Platform::Android, android)]
            .into_iter()
            .filter_map(|(platform, here)| here.then_some(platform))
            .collect();
        let mut beside = self
            .focused_id()
            .or_else(|| self.tab().grid.iter().next().map(|(_, id)| *id));
        let mut tasks = Vec::new();
        for platform in platforms.iter().copied() {
            let Some(next) = beside else { break };
            let mut spec = self.new_pane_spec(NewPane::Preview);
            if let PaneKind::Preview { platform: only, .. } = &mut spec.kind {
                *only = Some(platform.word().to_string());
            }
            let id = self.next_id;
            tasks.push(self.split_beside(next, spec, false, false));
            beside = self.panes.contains_key(&id).then_some(id);
        }
        let missing = match (ios, android) {
            (true, true) => None,
            (true, false) => Some(
                "Android is left out: this Mac has no adb from the Android SDK, so the iOS simulator is shown alone.",
            ),
            (false, true) => Some(
                "iOS is left out: this Mac has no Xcode with simulators, so the Android emulator is shown alone.",
            ),
            (false, false) => Some(
                "Neither is shown: this Mac has no Xcode with simulators and no adb from the Android SDK.",
            ),
        };
        if let Some(why) = missing {
            tasks.push(self.say(why.to_string()));
        }
        Task::batch(tasks)
    }

    fn preview_pane(&mut self, id: u64) -> Option<&mut PreviewPane> {
        match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Preview(preview)) => Some(preview),
            _ => None,
        }
    }

    fn preview_dir(&self) -> PathBuf {
        self.state_dir.clone().unwrap_or_else(std::env::temp_dir)
    }

    /// A new preview pane. The first one clears away any picture a run that
    /// was cut off left behind.
    pub(in crate::app) fn new_preview(
        &self,
        id: u64,
        directory: Option<String>,
        platform: Option<Platform>,
    ) -> (Body, Task<Message>) {
        let open = |pane: &super::super::Pane| matches!(pane.body, Body::Preview(_));
        if !self.panes.values().any(open) {
            picture::sweep(&self.preview_dir());
        }
        let (mut pane, task) = PreviewPane::new(id, directory);
        pane.state_dir = Some(self.preview_dir());
        pane.platform = platform;
        (Body::Preview(Box::new(pane)), task)
    }

    /// The live picture of each preview pane that can be seen now. Leaving
    /// one out of this list is what stops it.
    pub(in crate::app) fn previews(&self) -> Subscription<Message> {
        let dir = self.preview_dir();
        Subscription::batch(self.panes.iter().filter_map(|(id, pane)| {
            let Body::Preview(preview) = &pane.body else {
                return None;
            };
            let seen = self.is_visible(*id) && !self.breaks.blocking();
            let watch = preview
                .watch(*id, self.window_focused, &dir)
                .filter(|_| seen)?;
            let from = (*id, watch.device.id.clone());
            Some(Subscription::run_with(watch, watch::stream).with(from).map(
                |((id, device), seen)| Message::Preview(id, PreviewMessage::Seen(device, seen)),
            ))
        }))
    }

    pub(in crate::app) fn preview(&mut self, id: u64, message: PreviewMessage) -> Task<Message> {
        let dir = self.preview_dir();
        let Some(pane) = self.preview_pane(id) else {
            return Task::none();
        };
        match message {
            PreviewMessage::Web => {
                let Some(url) = pane.web_address() else {
                    return Task::none();
                };
                let spec = PaneSpec {
                    title: None,
                    kind: PaneKind::Web { url },
                };
                self.split_beside(id, spec, false, true)
            }
            PreviewMessage::Ask(agent) => {
                let Some(picture) = pane.picture().cloned() else {
                    return Task::none();
                };
                let kept = move || keep(&dir, &picture);
                Task::perform(
                    async move {
                        let kept = tokio::task::spawn_blocking(kept).await;
                        kept.unwrap_or_else(|error| Err(error.to_string()))
                    },
                    move |kept| Message::Preview(id, PreviewMessage::Kept(agent, kept)),
                )
            }
            PreviewMessage::Kept(_, Err(why)) => {
                self.say(format!("The picture was not attached: {why}"))
            }
            PreviewMessage::Kept(agent, Ok(mention)) => {
                let (device, folder) = (pane.context(), pane.folder());
                self.ask_about(id, agent, draft(&mention, &device), folder)
            }
            message => {
                let task = pane.update(id, message);
                self.place_hub(id);
                self.note_hubs();
                task
            }
        }
    }

    /// Puts the hub's page over the pane while a hub runs, and takes it
    /// away when none does.
    fn place_hub(&mut self, id: u64) {
        let Some(pane) = self.preview_pane(id) else {
            return;
        };
        let place = pane.hub().map(|hub| (hub.page().to_string(), hub.origin()));
        let bounds = pane.bounds;
        match (place, bounds) {
            (Some((page, origin)), Some(bounds)) if self.web.is_ready() => {
                if !self.web.has(id)
                    && let Err(error) = self.web.create_locked(id, &page, &origin)
                {
                    eprintln!("krang-desktop: the hub's page did not open: {error}");
                    return;
                }
                self.web.set_bounds(id, bounds);
            }
            (Some(_), _) => {}
            (None, _) => {
                if let Some(pane) = self.preview_pane(id) {
                    pane.bounds = None;
                }
                self.web.close(id);
            }
        }
        self.sync_web();
    }

    /// Keeps the list of running hubs that the next start reads, so a hub
    /// this app leaves behind by crashing is ended then.
    pub(in crate::app) fn note_hubs(&mut self) {
        let groups: Vec<i32> = self
            .panes
            .values()
            .filter_map(|pane| match &pane.body {
                Body::Preview(preview) => preview.hub_group(),
                _ => None,
            })
            .collect();
        if leftover::update(&mut self.hubs, &groups)
            && let Some(dir) = &self.state_dir
            && let Err(error) = leftover::note_in(dir, hub::stop::HUBS, &self.hubs)
        {
            eprintln!("krang-desktop: the running device hubs were not noted: {error}");
        }
    }

    /// Stops every preview pane's hub, as quitting does.
    pub(in crate::app) fn stop_hubs(&mut self) {
        for pane in self.panes.values_mut() {
            if let Body::Preview(preview) = &mut pane.body {
                preview.stop_hub();
            }
        }
        self.note_hubs();
    }

    /// Stops a closing pane's hub and takes its page away. The hub gets
    /// its minute to end in a process of its own: nothing waits here.
    pub(in crate::app) fn close_preview(&mut self, id: u64, preview: &mut PreviewPane) {
        preview.stop_hub();
        self.web.close(id);
    }

    /// Opens a read-only chat beside the pane with the words typed in and
    /// not sent.
    fn ask_about(
        &mut self,
        id: u64,
        agent: Agent,
        draft: String,
        folder: Option<PathBuf>,
    ) -> Task<Message> {
        let spec = PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent,
                directory: self.chat_folder(folder),
                mode: Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(false),
                draft,
            },
        };
        self.split_beside(id, spec, false, true)
    }
}
