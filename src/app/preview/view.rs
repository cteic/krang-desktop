//! What the preview pane shows: the picture, and beside it what can be
//! done with this device and this project.

use iced::widget::{
    Column, button, column, container, image, pick_list, responsive, row, scrollable, stack, text,
    text_input,
};
use iced::{ContentFit, Element, Length, Padding};

use crate::chat::Agent;
use crate::chat::attach::reads_pictures;
use crate::preview::project::{Kind, Metro, Project};
use crate::preview::touch::{self, Act, Key};
use crate::preview::{Device, Platform, Power};
use crate::style::{self, measure, size, space};

use super::super::probe::probe;
use super::touch_area::TouchArea;
use super::{Control, ControlMessage, Launch, Message, PreviewMessage, PreviewPane};

/// One line of the device list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    id: String,
    label: String,
}

impl Choice {
    fn of(device: &Device) -> Self {
        let mut label = device.name.clone();
        if !device.system.is_empty() {
            label.push_str(" · ");
            label.push_str(&device.system);
        }
        match device.power {
            Power::On => {}
            Power::Starting => label.push_str(" · starting"),
            Power::Off => label.push_str(" · off"),
        }
        Self {
            id: device.id.clone(),
            label,
        }
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.label)
    }
}

/// Under this many points wide, what is beside the picture goes below it.
const NARROW: f32 = measure::DOCUMENTS * 2.5;

fn quiet<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

fn press<'a>(words: &'a str, message: Option<Message>) -> Element<'a, Message> {
    button(text(words).size(size::LABEL).style(style::inherit))
        .padding(Padding::from([space::XS, space::XL]))
        .style(style::secondary)
        .on_press_maybe(message)
        .into()
}

fn section<'a>(name: &'a str) -> Column<'a, Message> {
    column![text(name).size(size::BODY).font(style::ui_strong())].spacing(space::M)
}

/// What to say about Metro, and whether it is this project's.
fn metro_line(project: &Project, metro: Metro) -> (String, bool) {
    let address = project.address();
    match metro {
        Metro::Ready => (format!("Metro answers at {address}"), true),
        Metro::Silent => (
            format!("Metro does not answer at {address}. Start it in a terminal."),
            false,
        ),
        Metro::Other => (
            format!("Something else answers at {address}, not Metro."),
            false,
        ),
        Metro::Elsewhere => (
            format!("The Metro at {address} serves another folder."),
            false,
        ),
    }
}

impl PreviewPane {
    pub fn view(&self, id: u64, available: &[Agent]) -> Element<'_, Message> {
        let agent = available
            .iter()
            .copied()
            .find(|agent| reads_pictures(*agent));
        let body = responsive(move |space| {
            let beside = scrollable(
                container(self.side(id, agent)).padding(Padding::default().right(space::XL)),
            )
            .direction(style::scroll_direction())
            .style(style::scrollbar);
            let shown = self.shown(id);
            if space.width < NARROW {
                column![
                    container(shown).height(Length::FillPortion(3)),
                    beside.height(Length::FillPortion(2)).width(Length::Fill)
                ]
                .spacing(space::L)
                .into()
            } else {
                row![
                    container(shown).width(Length::Fill),
                    beside.width(measure::DOCUMENTS).height(Length::Fill)
                ]
                .spacing(space::XL)
                .into()
            }
        });
        column![self.head(id), body]
            .spacing(space::L)
            .padding(Padding::from([space::L, space::XL]))
            .into()
    }

    /// iOS or Android, the device to show, and a button that looks again.
    fn head(&self, id: u64) -> Element<'_, Message> {
        let platform = self.shown_platform();
        let switch =
            [(Platform::Ios, "iOS"), (Platform::Android, "Android")].map(|(which, word)| {
                button(text(word).size(size::LABEL).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(which == platform))
                    .on_press(Message::Preview(id, PreviewMessage::Platform(which)))
                    .into()
            });
        let choices: Vec<Choice> = self
            .found
            .devices
            .iter()
            .filter(|device| device.platform == platform)
            .map(Choice::of)
            .collect();
        let empty = choices.is_empty();
        let picker = pick_list(
            choices,
            self.device().map(Choice::of),
            move |chosen: Choice| Message::Preview(id, PreviewMessage::Watch(chosen.id)),
        )
        .placeholder(match (platform, empty) {
            (_, false) => "Choose a device",
            (Platform::Ios, true) => "No simulator",
            (Platform::Android, true) => "No emulator",
        })
        .text_size(size::LABEL)
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::picker)
        .menu_style(style::picker_menu);
        let (look, again) = match self.looking {
            true => ("Looking", None),
            false => (
                "Look again",
                Some(Message::Preview(id, PreviewMessage::Look)),
            ),
        };
        let look = button(text(look).size(size::LABEL).style(style::inherit))
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::quiet)
            .on_press_maybe(again);
        row![
            container(
                row![row(switch).spacing(space::XXS), picker]
                    .spacing(space::M)
                    .align_y(iced::Alignment::Center)
                    .wrap()
            )
            .width(Length::Fill),
            look
        ]
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// The picture, or why there is none.
    fn shown(&self, id: u64) -> Element<'_, Message> {
        let off = |device: &&Device| device.power == Power::Off;
        let Some(device) = self.device().filter(|device| !off(device)) else {
            return self.to_start(id);
        };
        if self.starting.is_some() {
            return self.to_start(id);
        }
        // The hub's page is drawn by the system web view over this space.
        if self.hub().is_some() {
            return probe(move |bounds| Message::Preview(id, PreviewMessage::Bounds(bounds)))
                .into();
        }
        if self.control == Control::Waiting {
            return column![
                text(format!("{} is not running", device.name)).size(size::BODY),
                quiet("Touch starts again by itself once it is back."),
            ]
            .spacing(space::M)
            .into();
        }
        if let Some(why) = &self.lost {
            return column![
                text(format!("{} stopped answering", device.name)).size(size::BODY),
                quiet(why.as_str()),
                press(
                    "Try again",
                    Some(Message::Preview(id, PreviewMessage::Again))
                ),
            ]
            .spacing(space::M)
            .into();
        }
        let height = move |points| Message::Preview(id, PreviewMessage::Height(points));
        let Some(picture) = &self.picture else {
            return stack![
                container(quiet("Waiting for the first picture"))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
                TouchArea::new((1, 2), height),
            ]
            .into();
        };
        let mut touches = TouchArea::new(picture.screen, height);
        if touch::works_on(device.platform) {
            touches = touches.on_touch(move |gesture| {
                Message::Preview(id, PreviewMessage::Act(Act::Gesture(gesture)))
            });
        }
        stack![
            image(picture.handle.clone())
                .content_fit(ContentFit::Contain)
                .width(Length::Fill)
                .height(Length::Fill),
            touches,
        ]
        .into()
    }

    /// The chosen device is off, or there is none. Nothing starts without
    /// a press.
    fn to_start(&self, id: u64) -> Element<'_, Message> {
        if self.tools.is_none() {
            return quiet("Looking for simulators and emulators").into();
        }
        let mut list = column![].spacing(space::M);
        if let Some(Launch { device, .. }) = &self.starting {
            let first = match device.platform {
                Platform::Ios => "It takes a minute or so the first time.",
                Platform::Android => "The emulator opens a window of its own too.",
            };
            return list
                .push(text(format!("Starting {}", device.name)).size(size::BODY))
                .push(quiet(first))
                .into();
        }
        let heading = |words: String| text(words).size(size::HEADING).font(style::ui_strong());
        match self.device() {
            Some(device) => {
                list = list
                    .push(heading(format!("{} is off", device.name)))
                    .push(quiet(match device.system.is_empty() {
                        true => String::from("Start it here, or choose a running one above."),
                        false => format!(
                            "{}. Start it here, or choose a running one above.",
                            device.system
                        ),
                    }))
                    .push(press(
                        "Start",
                        Some(Message::Preview(id, PreviewMessage::Start(device.clone()))),
                    ));
            }
            None => {
                let (none, hint) = match self.shown_platform() {
                    Platform::Ios => ("No iOS simulator was found", "Xcode brings iOS simulators."),
                    Platform::Android => (
                        "No Android emulator was found",
                        "Android Studio makes emulators.",
                    ),
                };
                list = list.push(heading(String::from(none))).push(quiet(hint));
            }
        }
        for problem in &self.found.problems {
            list = list.push(text(problem).size(size::META).style(style::bad));
        }
        scrollable(list.width(Length::Fill))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .into()
    }

    fn side(&self, id: u64, agent: Option<Agent>) -> Element<'_, Message> {
        let mut side = column![].spacing(space::HUGE).width(Length::Fill);
        if let Some(problem) = &self.problem {
            side = side.push(text(problem).size(size::META).style(style::bad));
        }
        let shown = self.picture.is_some() || self.control != Control::Off;
        if shown && let Some(device) = self.device() {
            side = side.push(match device.platform {
                Platform::Ios => self.ios_touch(id),
                Platform::Android => self.keys(id),
            });
        }
        side = side.push(self.app(id));
        if self.picture.is_some() {
            let ask = agent.map(|agent| Message::Preview(id, PreviewMessage::Ask(agent)));
            let note = match agent {
                Some(agent) => format!(
                    "Opens a read-only {} chat with this picture. Nothing is sent until you send it.",
                    agent.label()
                ),
                None => String::from("No installed agent can read a picture."),
            };
            side = side.push(
                section("Ask")
                    .push(press("Ask about this screen", ask))
                    .push(quiet(note)),
            );
        }
        side.into()
    }

    /// Touch on a simulator, through the device hub. Each step says what
    /// happens before it happens.
    fn ios_touch(&self, id: u64) -> Column<'_, Message> {
        let control = |message| Some(Message::Preview(id, PreviewMessage::Control(message)));
        let window = press(
            "Show its window",
            Some(Message::Preview(id, PreviewMessage::Window)),
        );
        let offer = press("Control this simulator", control(ControlMessage::Ask));
        let section = section("Touch");
        match &self.control {
            Control::Off => section
                .push(quiet(
                    "The picture here is to look at. Expo Device Hub, run beside this app, lets you tap, scroll and type on it.",
                ))
                .push(row![offer, window].spacing(space::S).wrap()),
            Control::Failed(why) => section
                .push(text(why).size(size::META).style(style::bad))
                .push(row![offer, window].spacing(space::S).wrap()),
            Control::Checking => section.push(quiet("Looking for Node.js")),
            Control::Asking(setup) => section
                .push(text("Install Expo Device Hub?").size(size::LABEL))
                .push(quiet(crate::preview::hub::install::question()))
                .extend(crate::preview::hub::install::folder_shown(setup).map(|folder| quiet(folder).into()))
                .push(
                    row![
                        press("Install", control(ControlMessage::Install)),
                        press("Not now", control(ControlMessage::Plain)),
                    ]
                    .spacing(space::S),
                ),
            Control::Installing => section.push(quiet("Installing. It takes a minute or so.")),
            Control::Starting => section.push(quiet("Starting the hub. The picture stays until it answers.")),
            Control::On(_) | Control::Waiting => section
                .push(quiet(
                    "Tap, drag, scroll and type on the page. It runs on this Mac only, and stops when this pane closes.",
                ))
                .push(
                    row![
                        press("Back to the picture", control(ControlMessage::Plain)),
                        press("Restart control", control(ControlMessage::Restart)),
                    ]
                    .spacing(space::S)
                    .wrap(),
                ),
        }
    }

    /// The emulator's keys, and a box for words.
    fn keys(&self, id: u64) -> Column<'_, Message> {
        let act = move |act| Message::Preview(id, PreviewMessage::Act(act));
        let keys = [
            ("Back", Key::Back),
            ("Home", Key::Home),
            ("Enter", Key::Enter),
            ("Delete", Key::Delete),
        ]
        .map(|(name, key)| press(name, Some(act(Act::Key(key)))));
        section("Touch")
            .push(quiet("Press, drag and scroll on the picture."))
            .push(
                text_input("Type here, then Return", &self.typing)
                    .size(size::LABEL)
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::input)
                    .on_input(move |words| Message::Preview(id, PreviewMessage::Typing(words)))
                    .on_submit(Message::Preview(id, PreviewMessage::Type)),
            )
            .push(row(keys).spacing(space::S).wrap())
    }

    /// The project, its Metro and its version for a browser.
    fn app(&self, id: u64) -> Element<'_, Message> {
        let Some((project, metro)) = &self.project else {
            return section("App")
                .push(quiet(
                    "No Expo or React Native project in this tab's folder.",
                ))
                .into();
        };
        let (line, ready) = metro_line(project, *metro);
        let name = match project.kind {
            Kind::Expo => "Expo project",
            Kind::ReactNative => "React Native project",
        };
        let mut app = section("App").push(text(name).size(size::LABEL)).push(
            row![
                style::dot(match ready {
                    true => style::Step::Done,
                    false => style::Step::Quiet,
                }),
                quiet(line).width(Length::Fill),
            ]
            .spacing(space::M),
        );
        let watched = self.device().map(|device| device.platform);
        if watched == Some(Platform::Android) && self.picture.is_some() {
            let key = |key| Some(Message::Preview(id, PreviewMessage::Act(Act::Key(key))));
            app = app.push(
                row![
                    press("Reload", key(Key::Reload)),
                    press("Developer menu", key(Key::Menu)),
                ]
                .spacing(space::S)
                .wrap(),
            );
        } else {
            app = app.push(quiet(
                "To reload, press r in Metro's terminal. d opens the developer menu.",
            ));
        }
        if project.web {
            let open = project.web_address().filter(|_| ready);
            let note = match (project.kind, ready) {
                (Kind::Expo, true) => "The same app through React Native Web.",
                (Kind::Expo, false) => "The web version needs Metro.",
                (Kind::ReactNative, _) => {
                    "It has React Native Web on a server of its own. Open a web pane at its address."
                }
            };
            app = app
                .push(press(
                    "Open the web version",
                    open.map(|_| Message::Preview(id, PreviewMessage::Web)),
                ))
                .push(quiet(note));
        }
        app.into()
    }
}

#[cfg(test)]
mod choice_tests {
    use super::*;

    #[test]
    fn each_line_names_the_device_its_system_and_whether_it_runs() {
        let mut device = Device {
            platform: Platform::Ios,
            id: String::from("A"),
            name: String::from("iPhone 17"),
            system: String::from("iOS 27.0"),
            power: Power::On,
        };
        assert_eq!(Choice::of(&device).to_string(), "iPhone 17 · iOS 27.0");
        device.power = Power::Off;
        assert_eq!(
            Choice::of(&device).to_string(),
            "iPhone 17 · iOS 27.0 · off"
        );
        device.power = Power::Starting;
        device.system = String::new();
        assert_eq!(Choice::of(&device).to_string(), "iPhone 17 · starting");
    }
}
