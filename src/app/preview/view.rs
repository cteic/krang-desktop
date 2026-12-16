//! What the preview pane shows: the devices, and the picture of one.

use iced::widget::{button, column, container, image, row, scrollable, stack, text};
use iced::{ContentFit, Element, Length, Padding};

use crate::preview::{Device, Power};
use crate::style::{self, size, space};

use super::touch_area::TouchArea;
use super::{Message, PreviewMessage, PreviewPane};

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

impl PreviewPane {
    pub fn view(&self, id: u64) -> Element<'_, Message> {
        column![self.head(id), self.shown(id)]
            .spacing(space::L)
            .padding(Padding::from([space::L, space::XL]))
            .into()
    }

    /// The devices that run, and a button that looks again.
    fn head(&self, id: u64) -> Element<'_, Message> {
        let on = |device: &&Device| device.power == Power::On;
        let running = self.found.devices.iter().filter(on).map(|device| {
            button(
                text(format!("{} · {}", device.name, device.system))
                    .size(size::LABEL)
                    .style(style::inherit),
            )
            .padding(Padding::from([space::XXS, space::L]))
            .style(style::toggle(self.watched.as_ref() == Some(&device.id)))
            .on_press(Message::Preview(
                id,
                PreviewMessage::Watch(device.id.clone()),
            ))
            .into()
        });
        let plain = |words, message: Option<PreviewMessage>| {
            button(text(words).size(size::LABEL).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::quiet)
                .on_press_maybe(message.map(|message| Message::Preview(id, message)))
        };
        let (look, again) = match self.looking {
            true => ("Looking", None),
            false => ("Look again", Some(PreviewMessage::Look)),
        };
        row![
            container(row(running).spacing(space::XS).wrap()).width(Length::Fill),
            plain(look, again)
        ]
        .into()
    }

    /// The picture, or why there is none.
    fn shown(&self, id: u64) -> Element<'_, Message> {
        let Some(device) = self.device() else {
            return self.all_off();
        };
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
        stack![
            image(picture.handle.clone())
                .content_fit(ContentFit::Contain)
                .width(Length::Fill)
                .height(Length::Fill),
            TouchArea::new(picture.screen, height),
        ]
        .into()
    }

    /// The devices that are off.
    fn all_off(&self) -> Element<'_, Message> {
        if self.tools.is_none() {
            return quiet("Looking for simulators and emulators").into();
        }
        let mut list = column![].spacing(space::M);
        list = list.push(
            text(match self.found.devices.is_empty() {
                true => "No simulator or emulator was found",
                false => "None is running",
            })
            .size(size::HEADING)
            .font(style::ui_strong()),
        );
        for problem in &self.found.problems {
            list = list.push(text(problem).size(size::META).style(style::bad));
        }
        if self.found.devices.is_empty() {
            list = list.push(quiet(
                "Xcode brings iOS simulators, and Android Studio makes emulators.",
            ));
        }
        let off = |device: &&Device| device.power != Power::On;
        for device in self.found.devices.iter().filter(off) {
            list = list.push(
                row![text(&device.name).size(size::BODY), quiet(&device.system),]
                    .spacing(space::L)
                    .align_y(iced::Alignment::Center),
            );
        }
        scrollable(list.width(Length::Fill))
            .style(style::scrollbar)
            .height(Length::Fill)
            .into()
    }
}
