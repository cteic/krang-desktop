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

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use tokio::sync::Notify;

use crate::preview::devices::{self, Found};
use crate::preview::picture::Picture;
use crate::preview::tools::Tools;
use crate::preview::watch::{Seen, Watch};
use crate::preview::{Device, Power};

use super::Message;

/// How often to look while a device starts, and for how long.
const STARTING_LOOK: Duration = Duration::from_secs(3);
const STARTING_LOOKS: u32 = 60;

#[derive(Debug, Clone)]
pub enum PreviewMessage {
    /// Read the devices again.
    Look,
    Looked(Tools, Found),
    /// Show this device.
    Watch(String),
    /// Show the devices that are off, or the picture again.
    More,
    Start(Device),
    Started(Result<(), String>),
    /// From the device with this id.
    Seen(String, Seen),
    /// How many points high the picture is drawn.
    Height(f32),
    /// Ask the device that stopped answering again.
    Again,
    /// Bring the simulator's own window to the front.
    Window,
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
    /// The person asked for the devices that are off.
    more: bool,
    /// The device being started, and how many more times to look for it.
    starting: Option<(Device, u32)>,
    /// What the last press could not do.
    problem: Option<String>,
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
            more: false,
            starting: None,
            problem: None,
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

    pub fn window_app(&self) -> Option<PathBuf> {
        devices::window_app(self.tools.as_ref()?)
    }

    /// What the live picture needs, or nothing while there is none to show.
    pub fn watch(&self, pane: u64, front: bool, state_dir: &Path) -> Option<Watch> {
        let device = self.device().filter(|device| device.power == Power::On)?;
        if self.lost.is_some() || self.tall == 0 || self.more {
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
            (self.picture, self.lost, self.problem) = (None, None, None);
            self.watched = id;
        }
    }

    /// Takes in a list of devices. The one on show stays while it runs. One
    /// that was being started is shown once it is up. Otherwise the first
    /// that runs is shown: this never starts one.
    fn looked(&mut self, id: u64, found: Found) -> Task<Message> {
        self.looking = false;
        self.found = found;
        let on = |device: &&Device| device.power == Power::On;
        let running: Vec<Device> = self.found.devices.iter().filter(on).cloned().collect();
        if let Some((device, looks)) = self.starting.take() {
            let up = running
                .iter()
                .find(|up| up.platform == device.platform && up.name == device.name);
            if let Some(up) = up {
                self.more = false;
                self.show(Some(up.id.clone()));
            } else if looks > 0 {
                self.starting = Some((device, looks - 1));
                return Task::perform(
                    async { tokio::time::sleep(STARTING_LOOK).await },
                    move |()| Message::Preview(id, PreviewMessage::Look),
                );
            } else {
                self.problem = Some(format!("{} did not come up", device.name));
            }
        }
        if !running
            .iter()
            .any(|up| Some(&up.id) == self.watched.as_ref())
        {
            self.show(running.first().map(|up| up.id.clone()));
        }
        Task::none()
    }

    pub fn update(&mut self, id: u64, message: PreviewMessage) -> Task<Message> {
        match message {
            PreviewMessage::Look => {
                self.looking = true;
                return look(id, self.tools.clone());
            }
            PreviewMessage::Looked(tools, found) => {
                self.tools = Some(tools);
                return self.looked(id, found);
            }
            PreviewMessage::Watch(device) => {
                self.more = false;
                self.show(Some(device));
            }
            PreviewMessage::More => self.more = !self.more,
            PreviewMessage::Start(device) => {
                let Some(tools) = self.tools.clone() else {
                    return Task::none();
                };
                self.problem = None;
                self.starting = Some((device.clone(), STARTING_LOOKS));
                return Task::perform(
                    async move { devices::start(&tools, &device).await },
                    move |started| Message::Preview(id, PreviewMessage::Started(started)),
                );
            }
            PreviewMessage::Started(Ok(())) => return look(id, self.tools.clone()),
            PreviewMessage::Started(Err(why)) => {
                (self.starting, self.problem) = (None, Some(why));
            }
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
            PreviewMessage::Window => match self.window_app() {
                Some(app) => {
                    let _ = open::that_detached(app);
                }
                None => {
                    self.problem = Some(String::from("Xcode's simulator window was not found"));
                }
            },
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
        String::from(match (&self.picture, &self.starting) {
            (_, Some(_)) => "Starting",
            (Some(_), _) => "Live",
            _ if self.looking => "Looking",
            _ => "",
        })
    }
}
