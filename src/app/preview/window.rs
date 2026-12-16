//! What the window does for a preview pane.

use iced::Task;

use super::super::{App, Body, Message};
use super::{PreviewMessage, PreviewPane};

impl App {
    fn preview_pane(&mut self, id: u64) -> Option<&mut PreviewPane> {
        match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Preview(preview)) => Some(preview),
            _ => None,
        }
    }

    pub(in crate::app) fn new_preview(
        &self,
        id: u64,
        directory: Option<String>,
    ) -> (Body, Task<Message>) {
        let (pane, task) = PreviewPane::new(id, directory);
        (Body::Preview(Box::new(pane)), task)
    }

    pub(in crate::app) fn preview(&mut self, id: u64, message: PreviewMessage) -> Task<Message> {
        let Some(pane) = self.preview_pane(id) else {
            return Task::none();
        };
        pane.update(id, message)
    }
}
