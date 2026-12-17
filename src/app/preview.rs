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
    /// Show this platform's devices only.
    Platform(Platform),
    Start(Device),
    Started(u64, Result<(), String>),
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

struct Launch {
    device: Device,
    request: u64,
    looks: u32,
}

pub struct PreviewPane {
    pub directory: Option<String>,
    /// Only devices of this platform. None for any.
    pub platform: Option<Platform>,
    /// None until the first look is done.
    tools: Option<Tools>,
    found: Found,
    looking: bool,
    /// The device chosen, by its id. It may be off: then the pane offers
    /// to start it.
    watched: Option<String>,
    picture: Option<Picture>,
    /// Why the live picture stopped.
    lost: Option<String>,
    turn: u32,
    tall: u32,
    poke: Arc<Notify>,
    /// The device being started, and how many more times to look for it.
    starting: Option<Launch>,
    launch_request: u64,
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

fn running_as<'a>(selected: &Device, devices: &'a [Device]) -> Option<&'a Device> {
    devices.iter().find(|up| {
        up.power == Power::On
            && up.platform == selected.platform
            && match selected.platform {
                Platform::Ios => up.id == selected.id,
                Platform::Android => up.name == selected.name,
            }
    })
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
            starting: None,
            launch_request: 0,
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
        if self.lost.is_some() || self.tall == 0 || self.hub().is_some() {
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
        let previous = self.device().cloned();
        self.looking = false;
        self.found = found;
        if let Some(mut launch) = self.starting.take() {
            if let Some(up) = running_as(&launch.device, &self.found.devices) {
                self.show(Some(up.id.clone()));
            } else if launch.looks > 0 {
                launch.looks -= 1;
                self.starting = Some(launch);
                return Task::perform(
                    async { tokio::time::sleep(STARTING_LOOK).await },
                    move |()| Message::Preview(id, PreviewMessage::Look),
                );
            } else {
                self.problem = Some(format!("{} did not come up", launch.device.name));
            }
        }
        if !self.holds_device() {
            let platform = self.shown_platform();
            let kept = self.device().filter(|device| device.platform == platform);
            let next = match kept {
                Some(device) => Some(device.id.clone()),
                // One that was off may have been started elsewhere: an
                // emulator then has a new id.
                None => previous
                    .filter(|device| {
                        device.platform == Platform::Android && device.power == Power::Off
                    })
                    .and_then(|device| running_as(&device, &self.found.devices))
                    .map(|up| up.id.clone())
                    .or_else(|| self.first(platform)),
            };
            self.show(next);
            if self
                .device()
                .is_none_or(|device| device.power == Power::Off)
            {
                self.picture = None;
            }
        }
        self.follow_device(id)
    }

    /// The platform whose devices the pane lists: the one chosen, else the
    /// one of the device on show, else the first that runs.
    fn shown_platform(&self) -> Platform {
        self.platform
            .or_else(|| self.device().map(|device| device.platform))
            .or_else(|| self.found.devices.first().map(|device| device.platform))
            .unwrap_or(Platform::Ios)
    }

    /// The first running device of this platform, else its first one.
    fn first(&self, platform: Platform) -> Option<String> {
        let of = |device: &&Device| device.platform == platform;
        let mut devices = self.found.devices.iter().filter(of);
        let running = devices.clone().find(|device| device.power == Power::On);
        running
            .or_else(|| devices.next())
            .map(|device| device.id.clone())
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
                if let Some(chosen) = self.found.devices.iter().find(|found| found.id == device) {
                    self.platform = Some(chosen.platform);
                    if self.watched.as_deref() != Some(device.as_str()) {
                        self.starting = None;
                        self.show(Some(device));
                    }
                }
            }
            PreviewMessage::Platform(platform) => {
                if self.shown_platform() != platform {
                    self.starting = None;
                }
                self.platform = Some(platform);
                if self.device().map(|device| device.platform) != Some(platform) {
                    let first = self.first(platform);
                    self.show(first);
                }
            }
            PreviewMessage::Start(device) => {
                let Some(tools) = self.tools.clone() else {
                    return Task::none();
                };
                let Some(device) = self
                    .device()
                    .filter(|chosen| {
                        chosen.id == device.id
                            && chosen.platform == device.platform
                            && chosen.power == Power::Off
                            && self.starting.is_none()
                    })
                    .cloned()
                else {
                    return Task::none();
                };
                self.problem = None;
                self.launch_request += 1;
                let request = self.launch_request;
                self.starting = Some(Launch {
                    device: device.clone(),
                    request,
                    looks: STARTING_LOOKS,
                });
                return Task::perform(
                    async move { devices::start(&tools, &device).await },
                    move |started| Message::Preview(id, PreviewMessage::Started(request, started)),
                );
            }
            PreviewMessage::Started(request, _)
                if self.starting.as_ref().map(|launch| launch.request) != Some(request) => {}
            PreviewMessage::Started(_, Ok(())) => return look(id, self.tools.clone()),
            PreviewMessage::Started(_, Err(why)) => {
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
