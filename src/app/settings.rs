//! The settings pane: what the person can change without a text file. Each
//! choice is kept at once, in `preferences.json`.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::prefs::{Look, Paint, Prefs, SCALES};
use crate::style::{self, measure, size, space};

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

/// What the pane says beside the choices themselves.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `KRANG_THEME` fixes light or dark, so the choice here waits.
    pub look_fixed: bool,
    pub agents: Vec<(&'static str, bool)>,
    pub folder: Option<String>,
}

fn choice<'a>(words: String, chosen: bool, message: SettingsMessage) -> Element<'a, Message> {
    button(text(words).size(size::LABEL).style(style::inherit))
        .padding(Padding::from([space::S, space::XL]))
        .style(style::toggle(chosen))
        .on_press(Message::Settings(message))
        .into()
}

fn choices<'a>(items: impl IntoIterator<Item = Element<'a, Message>>) -> Element<'a, Message> {
    row(items).spacing(space::XS).wrap().into()
}

fn yes_no<'a>(on: bool, message: fn(bool) -> SettingsMessage) -> Element<'a, Message> {
    choices([
        choice(String::from("On"), on, message(true)),
        choice(String::from("Off"), !on, message(false)),
    ])
}

/// One setting: its name, a line on what it does, and its control.
fn setting<'a>(
    name: &'a str,
    about: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![
        column![
            text(name).size(size::BODY).font(style::ui_strong()),
            text(about).size(size::META).style(style::muted),
        ]
        .spacing(space::XS)
        .width(Length::FillPortion(3)),
        container(control).width(Length::FillPortion(3)),
    ]
    .spacing(space::HUGE)
    .align_y(Alignment::Center)
    .into()
}

fn section<'a>(name: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        text(name).size(size::HEADING).font(style::ui_strong()),
        container(column(rows).spacing(space::HUGE))
            .width(Length::Fill)
            .padding(space::XXL)
            .style(style::well(true)),
    ]
    .spacing(space::L)
    .into()
}

pub fn view(prefs: &Prefs, facts: Facts) -> Element<'static, Message> {
    let look = [
        (Look::System, "Match macOS"),
        (Look::Dark, "Dark"),
        (Look::Light, "Light"),
    ]
    .map(|(look, name)| {
        choice(
            String::from(name),
            prefs.look == look,
            SettingsMessage::Look(look),
        )
    });
    let paint = [
        (Paint::Krang, "Krang"),
        (Paint::Graphite, "Graphite"),
        (Paint::Clay, "Clay"),
    ]
    .map(|(paint, name)| {
        choice(
            String::from(name),
            prefs.paint == paint,
            SettingsMessage::Paint(paint),
        )
    });
    let scale = SCALES.map(|scale| {
        choice(
            format!("{:.0}%", scale * 100.0),
            (prefs.scale - scale).abs() < 0.01,
            SettingsMessage::Scale(scale),
        )
    });
    let about_look = match facts.look_fixed {
        true => "KRANG_THEME is set, so it decides until the app starts without it.",
        false => "Match macOS follows the system as it changes.",
    };
    let agents = facts.agents.into_iter().map(|(name, found)| {
        row![
            style::dot(match found {
                true => style::Step::Done,
                false => style::Step::Quiet,
            }),
            text(name).size(size::LABEL),
            Space::new().width(Length::Fill),
            text(if found { "Found" } else { "Not installed" })
                .size(size::META)
                .style(style::muted),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into()
    });
    let folder = facts.folder.unwrap_or_default();
    let page = column![
        text("Settings").size(size::TITLE).font(style::ui_strong()),
        section(
            "Appearance",
            vec![
                setting("Light or dark", about_look, choices(look)),
                setting("Colours", "The surfaces and the accent.", choices(paint)),
                setting("Size", "How large everything is drawn.", choices(scale)),
            ],
        ),
        section(
            "Privacy",
            vec![
                setting(
                    "Show sensitive titles",
                    "On the dashboard. Off hides them in case someone sees your screen.",
                    yes_no(prefs.show_sensitive, SettingsMessage::Sensitive),
                ),
                setting(
                    "Count usage outside this app",
                    "Reads token counts from the other apps' own records on this Mac. Never what was said.",
                    yes_no(prefs.outside_usage, SettingsMessage::Outside),
                ),
            ],
        ),
        section(
            "Mac",
            vec![setting(
                "Menu bar icon",
                "Brings the window back, and says how many chats need you.",
                yes_no(prefs.menu_bar, SettingsMessage::MenuBar),
            )],
        ),
        section("Agents on this Mac", agents.collect()),
        section(
            "Files",
            vec![
                column![
                    text("Plans, calendars, breaks and agent paths are set in settings.toml, in this folder:")
                        .size(size::META)
                        .style(style::muted),
                    text(folder).size(size::MONO).font(style::mono()),
                    choice(
                        String::from("Show in Finder"),
                        false,
                        SettingsMessage::Folder
                    ),
                ]
                .spacing(space::M)
                .into(),
            ],
        ),
    ]
    .spacing(space::HUGE)
    .max_width(measure::PAGE)
    .padding(space::HUGE);
    scrollable(container(page).center_x(Length::Fill))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_a_choice_asks_for_it() {
        let facts = Facts {
            agents: vec![("Claude Code", true), ("Codex", false)],
            folder: Some(String::from("/Users/demo/state")),
            ..Facts::default()
        };
        let mut ui = iced_test::simulator(view(&Prefs::default(), facts));
        assert!(ui.find("Not installed").is_ok());
        assert!(ui.click("Graphite").is_ok());
        assert!(ui.click("125%").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Settings(SettingsMessage::Paint(Paint::Graphite)),
                Message::Settings(SettingsMessage::Scale(scale)),
            ] if *scale == 1.25
        ));
    }
}
