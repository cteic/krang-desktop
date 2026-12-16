//! Touch on an iOS simulator: Expo Device Hub beside the app, its page
//! where the picture was. `docs/ios-control.md` has the rules this keeps.
//!
//! Nothing installs or starts without a press, with one exception the
//! person asked for: a hub whose simulator restarted starts again once the
//! simulator is back.

use std::time::Duration;

use iced::Task;
use iced::futures::SinkExt;

use crate::preview::hub::{self, Setup, install, run, stop};
use crate::preview::{Platform, Power};

use super::{Message, PreviewMessage, PreviewPane};

/// How often the devices are read while a hub runs, to see its simulator
/// leave Booted. The picture, which would show it, is off meanwhile.
const LOOK_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    /// The plain picture.
    Off,
    /// Asking Node.js its version, and whether the hub is installed.
    Checking,
    /// Not installed: the question is on show, waiting for a press.
    Asking(Setup),
    Installing,
    Starting,
    On(run::Hub),
    /// The simulator left Booted. The hub starts again when it is back.
    Waiting,
    /// Why there is no touch. The picture is on show.
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum ControlMessage {
    /// The person pressed Control this simulator.
    Ask,
    Checked(Setup, Result<bool, String>),
    /// The person pressed Install.
    Install,
    Installed(Setup, Result<(), String>),
    /// The hub of this start has this process group.
    Spawned(u64, i32),
    Started(u64, Result<run::Hub, String>),
    /// The hub of this start ended.
    Ended(u64),
    /// Back to the plain picture.
    Plain,
    /// Stop the hub and start it again.
    Restart,
    /// Read the devices again, while a hub runs.
    Tick,
}

fn wrap(id: u64) -> impl Fn(ControlMessage) -> Message + Clone {
    move |message| Message::Preview(id, PreviewMessage::Control(message))
}

/// Starts the hub, says when it has a group and when it is ready, then
/// waits for it to end and says that too.
fn launch(id: u64, start: u64, setup: Setup, udid: String) -> Task<Message> {
    let stream = iced::stream::channel(4, async move |mut out| {
        let mut early = out.clone();
        let started = run::start(&setup, &udid, |group| {
            let _ = early.try_send(ControlMessage::Spawned(start, group));
        })
        .await;
        match started {
            Ok((hub, mut child)) => {
                let _ = out.send(ControlMessage::Started(start, Ok(hub))).await;
                let _ = child.wait().await;
                let _ = out.send(ControlMessage::Ended(start)).await;
            }
            Err(why) => {
                let _ = out.send(ControlMessage::Started(start, Err(why))).await;
            }
        }
    });
    Task::stream(stream).map(wrap(id))
}

impl PreviewPane {
    /// Whether the hub's page is on show in place of the picture.
    pub fn hub(&self) -> Option<&run::Hub> {
        match &self.control {
            Control::On(hub) => Some(hub),
            _ => None,
        }
    }

    /// Where touch is: off, asking, starting, on or why not.
    pub fn control(&self) -> &Control {
        &self.control
    }

    /// The hub's process group, from the moment it has one until it is
    /// stopped. The window notes it for the next start.
    pub fn hub_group(&self) -> Option<i32> {
        self.group
    }

    /// Whether the pane holds on to its simulator while it is off.
    pub(super) fn holds_device(&self) -> bool {
        matches!(
            self.control,
            Control::On(_) | Control::Starting | Control::Waiting
        )
    }

    /// Stops the hub, if one runs, and forgets the start it came from. Its
    /// end is then not news.
    pub fn stop_hub(&mut self) {
        self.start += 1;
        if let Some(group) = self.group.take() {
            stop::stop(group);
        }
    }

    fn begin(&mut self, id: u64, setup: Setup) -> Task<Message> {
        let Some(device) = self.device().filter(|device| device.power == Power::On) else {
            self.control = Control::Waiting;
            return Task::none();
        };
        let udid = device.id.clone();
        self.stop_hub();
        self.setup = Some(setup.clone());
        self.control = Control::Starting;
        launch(id, self.start, setup, udid)
    }

    fn tick(&mut self, id: u64) -> Task<Message> {
        if self.ticking {
            return Task::none();
        }
        self.ticking = true;
        Task::perform(async { tokio::time::sleep(LOOK_EVERY).await }, move |()| {
            wrap(id)(ControlMessage::Tick)
        })
    }

    /// After the devices were read: a hub whose simulator left Booted is
    /// stopped, and one waiting for its simulator starts again.
    pub(super) fn follow_device(&mut self, id: u64) -> Task<Message> {
        let power = self.device().map(|device| device.power);
        match (&self.control, power) {
            (Control::Off | Control::Failed(_), _) => Task::none(),
            (Control::Waiting, None) => {
                self.control = Control::Off;
                Task::none()
            }
            (Control::Waiting, Some(Power::On)) => match self.setup.clone() {
                Some(setup) => self.begin(id, setup),
                None => Task::none(),
            },
            (Control::Waiting, Some(_)) => self.tick(id),
            (Control::On(_) | Control::Starting, Some(Power::On)) => self.tick(id),
            (Control::On(_) | Control::Starting, _) => {
                self.stop_hub();
                self.control = Control::Waiting;
                self.tick(id)
            }
            _ => Task::none(),
        }
    }

    pub(super) fn steer(&mut self, id: u64, message: ControlMessage) -> Task<Message> {
        let to = wrap(id);
        match message {
            ControlMessage::Ask => {
                let ios = self.device().map(|device| device.platform) == Some(Platform::Ios);
                let Some(state_dir) = self.state_dir.clone().filter(|_| ios) else {
                    return Task::none();
                };
                self.control = Control::Checking;
                return Task::perform(
                    async move {
                        let setup = Setup::find(&state_dir);
                        let checked = hub::check(&setup).await.map(|()| setup.installed());
                        (setup, checked)
                    },
                    move |(setup, checked)| to(ControlMessage::Checked(setup, checked)),
                );
            }
            ControlMessage::Checked(_, Err(why)) => self.control = Control::Failed(why),
            ControlMessage::Checked(setup, Ok(true)) => return self.begin(id, setup),
            ControlMessage::Checked(setup, Ok(false)) => self.control = Control::Asking(setup),
            ControlMessage::Install => {
                let Control::Asking(setup) = &self.control else {
                    return Task::none();
                };
                let setup = setup.clone();
                self.control = Control::Installing;
                return Task::perform(
                    async move {
                        let installed = install::install(&setup).await;
                        (setup, installed)
                    },
                    move |(setup, installed)| to(ControlMessage::Installed(setup, installed)),
                );
            }
            ControlMessage::Installed(setup, Ok(())) => return self.begin(id, setup),
            ControlMessage::Installed(_, Err(why)) => self.control = Control::Failed(why),
            ControlMessage::Spawned(start, group) if start == self.start => {
                self.group = Some(group);
            }
            // A hub from a start since given up: it is not wanted.
            ControlMessage::Spawned(_, group) => stop::stop(group),
            ControlMessage::Started(start, _) if start != self.start => {}
            ControlMessage::Started(_, Ok(hub)) => {
                self.control = Control::On(hub);
                return self.tick(id);
            }
            ControlMessage::Started(_, Err(why)) => {
                self.group = None;
                self.control = Control::Failed(why);
            }
            ControlMessage::Ended(start) if start != self.start => {}
            ControlMessage::Ended(_) => {
                self.group = None;
                self.control = Control::Failed(String::from(
                    "The hub stopped. This is the picture without touch.",
                ));
            }
            ControlMessage::Plain => {
                self.stop_hub();
                self.control = Control::Off;
            }
            ControlMessage::Restart => {
                self.stop_hub();
                return match self.setup.clone() {
                    Some(setup) => self.begin(id, setup),
                    None => self.steer(id, ControlMessage::Ask),
                };
            }
            ControlMessage::Tick => {
                self.ticking = false;
                if matches!(
                    self.control,
                    Control::On(_) | Control::Starting | Control::Waiting
                ) {
                    return self.update(id, PreviewMessage::Look);
                }
            }
        }
        Task::none()
    }
}
