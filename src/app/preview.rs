//! The preview pane: the simulators and emulators on this Mac,
//! beside the code.

#[cfg(test)]
mod tests;
mod view;
mod window;

use iced::Task;

use crate::preview::devices::{self, Found};
use crate::preview::tools::Tools;
use crate::preview::{Device, Power};

use super::Message;

#[derive(Debug, Clone)]
pub enum PreviewMessage {
    /// Read the devices again.
    Look,
    Looked(Tools, Found),
    /// Show this device.
    Watch(String),
}

pub struct PreviewPane {
    pub directory: Option<String>,
    /// None until the first look is done.
    tools: Option<Tools>,
    found: Found,
    looking: bool,
    /// The device on show, by its id.
    watched: Option<String>,
}

fn look(id: u64, known: Option<Tools>) -> Task<Message> {
    Task::perform(
        async move {
            let tools = match known {
                Some(tools) => tools,
                None => Tools::find().await,
            };
            let found = devices::list(&tools).await;
            (tools, found)
        },
        move |(tools, found)| Message::Preview(id, PreviewMessage::Looked(tools, found)),
    )
}

impl PreviewPane {
    pub fn new(id: u64, directory: Option<String>) -> (Self, Task<Message>) {
        let pane = Self {
            directory,
            tools: None,
            found: Found::default(),
            looking: true,
            watched: None,
        };
        (pane, look(id, None))
    }

    fn device(&self) -> Option<&Device> {
        let watched = self.watched.as_deref()?;
        self.found
            .devices
            .iter()
            .find(|device| device.id == watched)
    }

    fn show(&mut self, id: Option<String>) {
        if self.watched != id {
            self.watched = id;
        }
    }

    /// Takes in a list of devices. The one on show stays while it runs.
    /// Otherwise the first that runs is shown.
    fn looked(&mut self, found: Found) {
        self.looking = false;
        self.found = found;
        let on = |device: &&Device| device.power == Power::On;
        let running: Vec<Device> = self.found.devices.iter().filter(on).cloned().collect();
        if !running
            .iter()
            .any(|up| Some(&up.id) == self.watched.as_ref())
        {
            self.show(running.first().map(|up| up.id.clone()));
        }
    }

    pub fn update(&mut self, id: u64, message: PreviewMessage) -> Task<Message> {
        match message {
            PreviewMessage::Look => {
                self.looking = true;
                return look(id, self.tools.clone());
            }
            PreviewMessage::Looked(tools, found) => {
                self.tools = Some(tools);
                self.looked(found);
            }
            PreviewMessage::Watch(device) => self.show(Some(device)),
        }
        Task::none()
    }

    /// What the pane's status line says.
    pub fn context(&self) -> String {
        match self.device() {
            Some(device) if device.system.is_empty() => device.name.clone(),
            Some(device) => format!("{}, {}", device.name, device.system),
            None => String::from("simulators and emulators"),
        }
    }

    pub fn status_note(&self) -> String {
        String::from(if self.looking { "Looking" } else { "" })
    }
}
