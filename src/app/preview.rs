//! The preview pane: a running simulator or emulator, live, beside the
//! code. `docs/preview.md` says what works on which platform.
//!
//! The picture may show private things. It is kept in memory while the
//! pane is open and goes nowhere, unless the person presses the button that
//! puts it in a chat. That chat is not sent either until they send it.

mod control;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;
mod touch_area;
mod view;
mod window;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use tokio::sync::Notify;

use crate::chat::Agent;
use crate::preview::devices::{self, Found};
use crate::preview::picture::Picture;
use crate::preview::project::{self, Metro, Project};
use crate::preview::tools::Tools;
use crate::preview::touch::{self, Act};
use crate::preview::watch::{Seen, Watch};
use crate::preview::{Device, Platform, Power};
use crate::shell::layout::expand_home;

use super::Message;

pub use control::{Control, ControlMessage};

/// How often to look while a device starts, and for how long.
const STARTING_LOOK: Duration = Duration::from_secs(3);
const STARTING_LOOKS: u32 = 60;
/// The touches that may wait for the one being sent. A person who turns the
/// wheel faster than the device follows loses the extra turns.
const WAITING: usize = 4;

#[derive(Debug, Clone)]
pub enum PreviewMessage {
    /// Read the devices and the project again.
    Look,
    Looked(Tools, Found),
    Project(Option<(Project, Metro)>),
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
    Act(Act),
    Acted(Result<(), String>),
    Typing(String),
    /// Send what is in the box to the device.
    Type,
    /// Ask the device that stopped answering again.
    Again,
    /// Bring the simulator's own window to the front.
    Window,
    /// Open the project's version for a browser beside this pane.
    Web,
    /// Keep this picture and open a chat with it.
    Ask(Agent),
    /// The picture was kept, under the name a message mentions.
    Kept(Agent, Result<String, String>),
    /// Touch through the device hub: see `control`.
    Control(ControlMessage),
    /// Where the hub's page goes in the window.
    Bounds(iced::Rectangle),
}

pub struct PreviewPane {
    pub directory: Option<String>,
    /// Only devices of this platform. None for any.
    pub platform: Option<Platform>,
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
    project: Option<(Project, Metro)>,
    typing: String,
    waiting: VecDeque<Act>,
    sending: bool,
    /// What the last press could not do.
    problem: Option<String>,
    /// The state folder, where the hub is installed.
    pub state_dir: Option<PathBuf>,
    control: Control,
    /// What the last hub was started with, to start it again.
    setup: Option<crate::preview::hub::Setup>,
    /// The running hub's process group.
    group: Option<i32>,
    /// Which start of the hub is the current one.
    start: u64,
    /// A look at the devices is due.
    ticking: bool,
    /// Where the hub's page goes, once the layout has said.
    pub bounds: Option<iced::Rectangle>,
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

fn read_project(id: u64, folder: Option<PathBuf>) -> Task<Message> {
    let read = move || {
        let folder = folder?;
        let project = project::of(&folder)?;
        let metro = project::metro(project.port, &folder);
        Some((project, metro))
    };
    Task::perform(
        async move { tokio::task::spawn_blocking(read).await.ok().flatten() },
        move |read| Message::Preview(id, PreviewMessage::Project(read)),
    )
}

impl PreviewPane {
    pub fn new(id: u64, directory: Option<String>) -> (Self, Task<Message>) {
        let pane = Self {
            directory,
            platform: None,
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
            project: None,
            typing: String::new(),
            waiting: VecDeque::new(),
            sending: false,
            problem: None,
            state_dir: None,
            control: Control::Off,
            setup: None,
            group: None,
            start: 0,
            ticking: false,
            bounds: None,
        };
        let task = Task::batch([look(id, None), read_project(id, pane.folder())]);
        (pane, task)
    }

    fn folder(&self) -> Option<PathBuf> {
        self.directory.as_deref().map(expand_home)
    }

    fn device(&self) -> Option<&Device> {
        let watched = self.watched.as_deref()?;
        self.found
            .devices
            .iter()
            .find(|device| device.id == watched)
    }

    /// What is on the picture now, for a chat about it.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    pub fn web_address(&self) -> Option<String> {
        self.project.as_ref()?.0.web_address()
    }

    pub fn window_app(&self) -> Option<PathBuf> {
        devices::window_app(self.tools.as_ref()?)
    }

    /// What the live picture needs, or nothing while there is none to show.
    pub fn watch(&self, pane: u64, front: bool, state_dir: &Path) -> Option<Watch> {
        let device = self.device().filter(|device| device.power == Power::On)?;
        // The hub's page shows the device meanwhile.
        if self.lost.is_some() || self.tall == 0 || self.more || self.hub().is_some() {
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
            self.stop_hub();
            self.control = Control::Off;
            (self.picture, self.lost, self.problem) = (None, None, None);
            self.waiting.clear();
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
        if !self.holds_device()
            && !running
                .iter()
                .any(|up| Some(&up.id) == self.watched.as_ref())
        {
            let platform = self.platform;
            let first = running
                .iter()
                .find(|up| platform.is_none_or(|only| up.platform == only));
            self.show(first.map(|up| up.id.clone()));
        }
        self.follow_device(id)
    }

    /// Sends the next waiting touch, one at a time and in order.
    fn send(&mut self, id: u64) -> Task<Message> {
        if self.sending {
            return Task::none();
        }
        let (Some(tools), Some(device), Some(picture)) =
            (&self.tools, self.device(), &self.picture)
        else {
            self.waiting.clear();
            return Task::none();
        };
        let (tools, device, screen) = (tools.clone(), device.clone(), picture.screen);
        let Some(act) = self.waiting.pop_front() else {
            return Task::none();
        };
        self.sending = true;
        Task::perform(
            async move { touch::send(&tools, &device, &act, screen).await },
            move |done| Message::Preview(id, PreviewMessage::Acted(done)),
        )
    }

    pub fn update(&mut self, id: u64, message: PreviewMessage) -> Task<Message> {
        match message {
            PreviewMessage::Look => {
                self.looking = true;
                let project = read_project(id, self.folder());
                return Task::batch([look(id, self.tools.clone()), project]);
            }
            PreviewMessage::Looked(tools, found) => {
                self.tools = Some(tools);
                return self.looked(id, found);
            }
            PreviewMessage::Project(read) => self.project = read,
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
            PreviewMessage::Act(act) => {
                self.problem = None;
                if self.waiting.len() < WAITING {
                    self.waiting.push_back(act);
                }
                return self.send(id);
            }
            PreviewMessage::Acted(done) => {
                self.sending = false;
                self.poke.notify_one();
                if let Err(why) = done {
                    self.problem = Some(why);
                }
                return self.send(id);
            }
            PreviewMessage::Typing(words) => self.typing = words,
            PreviewMessage::Type => {
                let words = std::mem::take(&mut self.typing);
                return self.update(id, PreviewMessage::Act(Act::Text(words)));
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
            // The window's own work: see `window`.
            PreviewMessage::Control(message) => return self.steer(id, message),
            PreviewMessage::Bounds(bounds) => self.bounds = Some(bounds),
            PreviewMessage::Web | PreviewMessage::Ask(_) | PreviewMessage::Kept(..) => {}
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
            _ if self.hub().is_some() => "Touch",
            (Some(_), _) => "Live",
            _ if self.looking => "Looking",
            _ => "",
        })
    }
}
