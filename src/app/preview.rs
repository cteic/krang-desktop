//! The preview pane: a running simulator or emulator, live, beside the
//! code. `docs/preview.md` says what works on which platform.
//!
//! The picture may show private things. It is kept in memory while the
//! pane is open and goes nowhere.

#[cfg(test)]
mod tests;
mod touch_area;
mod view;
mod window;

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use tokio::sync::Notify;

use crate::preview::devices::{self, Found};
use crate::preview::picture::Picture;
use crate::preview::tools::Tools;
use crate::preview::watch::{Seen, Watch};
use crate::preview::{Device, Power};

use super::Message;

#[derive(Debug, Clone)]
pub enum PreviewMessage {
    /// Read the devices again.
    Look,
    Looked(Tools, Found),
    /// Show this device.
    Watch(String),
    /// From the device with this id.
    Seen(String, Seen),
    /// How many points high the picture is drawn.
    Height(f32),
    /// Ask the device that stopped answering again.
    Again,
}

pub struct PreviewPane {
    pub directory: Option<String>,
    /// None until the first look is done.
    tools: Option<Tools>,
    found: Found,
    looking: bool,
    /// The device on show, by its id.
    watched: Option<String>,
    picture: Option<Picture>,
    /// Why the live picture stopped.
    lost: Option<String>,
    turn: u32,
    tall: u32,
    poke: Arc<Notify>,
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
            picture: None,
            lost: None,
            turn: 0,
            tall: 0,
            poke: Arc::default(),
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

    /// What the live picture needs, or nothing while there is none to show.
    pub fn watch(&self, pane: u64, front: bool, state_dir: &Path) -> Option<Watch> {
        let device = self.device().filter(|device| device.power == Power::On)?;
        if self.lost.is_some() || self.tall == 0 {
            return None;
        }
        Some(Watch {
            pane,
            tools: self.tools.clone()?,
            device: device.clone(),
            state_dir: state_dir.to_path_buf(),
            tall: self.tall,
            front,
            turn: self.turn,
            poke: Arc::clone(&self.poke),
        })
    }

    fn show(&mut self, id: Option<String>) {
        if self.watched != id {
            (self.picture, self.lost) = (None, None);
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
            // The last word of a stream that ended when another was chosen.
            PreviewMessage::Seen(from, _) if self.watched.as_ref() != Some(&from) => {}
            PreviewMessage::Seen(_, Seen::Picture(picture)) => self.picture = Some(picture),
            PreviewMessage::Seen(_, Seen::Lost(why)) => {
                (self.lost, self.picture) = (Some(why), None);
                // It may have been shut down: the list says.
                return look(id, self.tools.clone());
            }
            PreviewMessage::Height(points) => {
                // Two pixels a point, in steps, so dragging a divider does
                // not start the stream again at each point.
                self.tall = ((points / 100.0).ceil() as u32 * 200).clamp(200, 1600);
            }
            PreviewMessage::Again => {
                self.lost = None;
                self.turn += 1;
            }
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
        String::from(match &self.picture {
            Some(_) => "Live",
            _ if self.looking => "Looking",
            _ => "",
        })
    }
}
