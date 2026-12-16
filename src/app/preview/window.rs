//! What the window does for a preview pane: run its live picture while it
//! can be seen, and open a web pane beside it.

use std::path::PathBuf;

use iced::{Subscription, Task};

use crate::preview::picture;
use crate::preview::watch;
use crate::shell::layout::{PaneKind, PaneSpec};

use super::super::{App, Body, Message};
use super::{PreviewMessage, PreviewPane};

impl App {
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
    ) -> (Body, Task<Message>) {
        let open = |pane: &super::super::Pane| matches!(pane.body, Body::Preview(_));
        if !self.panes.values().any(open) {
            picture::sweep(&self.preview_dir());
        }
        let (pane, task) = PreviewPane::new(id, directory);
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
            message => pane.update(id, message),
        }
    }
}
