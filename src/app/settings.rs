//! The settings panel, opened from the top bar. Each choice is kept at once
//! in `preferences.json`, and the window behind the panel shows it.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::prefs::{Look, Paint, Prefs, SCALES};
use crate::style::{self, Icon, Mode, size, space};

use super::Message;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsMessage {
    Look(Look),
    Paint(Paint),
    Scale(f32),
    Sensitive(bool),
    Outside(bool),
    MenuBar(bool),
    /// Show the state folder, where `settings.toml` is.
    Folder,
}

/// What the panel says beside the choices themselves.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `KRANG_THEME` fixes light or dark, so the choice here waits.
    pub look_fixed: bool,
    pub agents: Vec<(&'static str, bool)>,
    pub billing: super::billing::Facts,
}

pub const PAINTS: [(Paint, &str); 4] = [
    (Paint::Krang, "Krang"),
    (Paint::Midnight, "Midnight"),
    (Paint::Graphite, "Graphite"),
    (Paint::Clay, "Clay"),
];

/// A switch with a few parts, one of them chosen.
fn parts<'a>(
    items: impl IntoIterator<Item = (String, bool, SettingsMessage)>,
) -> Element<'a, Message> {
    let items = items.into_iter().map(|(words, chosen, message)| {
        let words = text(words)
            .size(size::LABEL)
            .font(style::ui_medium())
            .style(style::inherit);
        button(container(words).center_x(Length::Fill))
            .width(Length::Fill)
            .padding(Padding::from([space::XS, space::XS]))
            .style(style::segment(chosen))
            .on_press(Message::Settings(message))
            .into()
    });
    container(row(items).spacing(space::XXS))
        .padding(space::XXS)
        .style(style::segments)
        .into()
}

/// A choice that is on or off, with what it does under its name.
fn check<'a>(
    name: &'a str,
    about: &'a str,
    on: bool,
    message: fn(bool) -> SettingsMessage,
) -> Element<'a, Message> {
    let mark: Element<'a, Message> = match on {
        true => style::icon(Icon::Check).into(),
        false => Space::new().into(),
    };
    button(
        row![
            container(mark)
                .center_x(space::XXL)
                .center_y(space::XXL)
                .style(style::check_box(on)),
            column![
                text(name)
                    .size(size::BODY)
                    .font(style::ui_medium())
                    .style(style::inherit),
                text(about).size(size::META).style(style::muted),
            ]
            .spacing(space::XXS),
        ]
        .spacing(space::L),
    )
    .width(Length::Fill)
    .padding(space::XS)
    .style(style::plain)
    .on_press(Message::Settings(message(!on)))
    .into()
}

fn section<'a>(name: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        text(name).size(size::META).style(style::muted),
        column(rows).spacing(space::M),
    ]
    .spacing(space::M)
    .into()
}

pub fn view(prefs: &Prefs, mode: Mode, facts: Facts) -> Element<'static, Message> {
    let themes = PAINTS.map(|(paint, name)| {
        let chosen = prefs.paint == paint;
        let end: Element<'_, Message> = match chosen {
            true => style::icon(Icon::Check).into(),
            false => Space::new().into(),
        };
        button(
            row![
                style::accent_dot(paint, mode),
                text(name)
                    .size(size::BODY)
                    .font(style::ui_medium())
                    .style(style::inherit)
                    .width(Length::Fill),
                end,
            ]
            .spacing(space::L)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::M, space::L]))
        .style(style::swatch(paint, mode, chosen))
        .on_press(Message::Settings(SettingsMessage::Paint(paint)))
        .into()
    });
    let look = [
        (Look::System, "Match Mac"),
        (Look::Dark, "Dark"),
        (Look::Light, "Light"),
    ]
    .map(|(look, name)| {
        let chosen = prefs.look == look;
        (String::from(name), chosen, SettingsMessage::Look(look))
    });
    let scale = SCALES.map(|scale| {
        (
            format!("{:.0}%", scale * 100.0),
            (prefs.scale - scale).abs() < 0.01,
            SettingsMessage::Scale(scale),
        )
    });
    let mut light = vec![parts(look)];
    if facts.look_fixed {
        light.push(
            text("KRANG_THEME is set, so it decides until the app starts without it.")
                .size(size::META)
                .style(style::muted)
                .into(),
        );
    }
    let agents = facts.agents.into_iter().map(|(name, found)| {
        row![
            text(name).size(size::BODY).width(Length::Fill),
            text(if found { "Found" } else { "Not installed" })
                .size(size::META)
                .style(style::muted),
        ]
        .align_y(Alignment::Center)
        .into()
    });
    let folder = button(
        text("Show settings.toml in Finder")
            .size(size::BODY)
            .font(style::ui_medium())
            .style(style::inherit),
    )
    .padding(Padding::from([space::M, space::L]))
    .style(style::secondary)
    .on_press(Message::Settings(SettingsMessage::Folder));
    let page = column![
        section("Theme", themes.into()),
        section("Light or dark", light),
        section("Size", vec![parts(scale)]),
        section(
            "Privacy",
            vec![
                check(
                    "Show sensitive titles",
                    "On the dashboard. Turn it off when someone can see your screen.",
                    prefs.show_sensitive,
                    SettingsMessage::Sensitive,
                ),
                check(
                    "Count usage outside this app",
                    "Reads token counts from other apps' records on this Mac, never what was said.",
                    prefs.outside_usage,
                    SettingsMessage::Outside,
                ),
            ],
        ),
        section(
            "Mac",
            vec![check(
                "Menu bar icon",
                "Brings the window back and says how many chats need you.",
                prefs.menu_bar,
                SettingsMessage::MenuBar,
            )],
        ),
        section("Agents", agents.collect()),
        section("Billing", super::billing::section(facts.billing)),
        section(
            "Plans, calendars, breaks and agent paths",
            vec![folder.into()],
        ),
    ]
    .spacing(space::HUGE);
    scrollable(page)
        .id(scroll_id())
        .direction(style::scroll_lane())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
}

/// The panel's scroll, so a picture can show its lower sections.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::from(String::from("settings-scroll"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_a_choice_asks_for_it() {
        let facts = Facts {
            agents: vec![("Claude Code", true), ("Codex", false)],
            ..Facts::default()
        };
        let mut ui = iced_test::simulator(view(&Prefs::default(), Mode::Dark, facts));
        assert!(ui.click("Midnight").is_ok());
        assert!(ui.click("125%").is_ok());
        assert!(ui.click("Show sensitive titles").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Settings(SettingsMessage::Paint(Paint::Midnight)),
                Message::Settings(SettingsMessage::Scale(scale)),
                Message::Settings(SettingsMessage::Sensitive(true)),
            ] if *scale == 1.25
        ));
    }
}
