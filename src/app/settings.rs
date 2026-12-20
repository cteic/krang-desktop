//! The settings panel, opened from the top bar. Each choice is kept at once
//! in `preferences.json`, and the window behind the panel shows it.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::alerts::Choice;
use crate::shell::prefs::{Look, Paint, Prefs, SCALES};
use crate::style::{self, Icon, Mode, size, space};

use super::Message;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsMessage {
    Look(Look),
    Paint(Paint),
    Scale(f32),
    Sensitive(bool),
    /// Show the titles and text of chats held to this Mac.
    Held(bool),
    /// Go to a page of the panel.
    Page(Page),
    Outside(bool),
    MenuBar(bool),
    Alert(Choice, bool),
    /// Play the sound and post a banner, as an alert would.
    TestAlert,
    /// Copy the line of the guide for one agent, by its place in the list.
    CopyGuide(usize),
    /// Show the state folder, where `settings.toml` is.
    Folder,
    /// Import past chats from the archive `[import]` names.
    Import,
}

/// The pages of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Look,
    Privacy,
    Alerts,
    Agents,
    Chats,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Look,
        Self::Privacy,
        Self::Alerts,
        Self::Agents,
        Self::Chats,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "Look",
            Self::Privacy => "Privacy",
            Self::Alerts => "Alerts",
            Self::Agents => "Agents",
            Self::Chats => "Chats",
        }
    }
}

/// What the panel says beside the choices themselves.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `KRANG_THEME` fixes light or dark, so the choice here waits.
    pub look_fixed: bool,
    pub billing: super::billing::Facts,
    pub import: ImportFacts,
    /// What is wrong under `[rail]`, when something is.
    pub rail: Option<String>,
}

/// What the panel says about importing past chats.
#[derive(Debug, Clone, Default)]
pub struct ImportFacts {
    /// What the last import did, or why it could not run.
    pub said: Option<String>,
    pub busy: bool,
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

/// The panel, one page of it at a time.
pub fn view(prefs: &Prefs, mode: Mode, page: Page, facts: Facts) -> Element<'static, Message> {
    let pages = Page::ALL.map(|of| {
        let chosen = of == page;
        (String::from(of.name()), chosen, SettingsMessage::Page(of))
    });
    let body = match page {
        Page::Look => look_page(prefs, mode, facts.look_fixed),
        Page::Privacy => privacy_page(prefs),
        Page::Alerts => column![
            section("Alerts", alert_rows(prefs)),
            section("Let an agent in a terminal call you", guide_rows()),
        ],
        Page::Agents => column![section(
            "Who pays for each agent",
            super::billing::section(facts.billing)
        )],
        Page::Chats => chats_page(facts.import, facts.rail),
    };
    let body = scrollable(body.spacing(space::HUGE))
        .id(scroll_id())
        .direction(style::scroll_lane())
        .style(style::scrollbar)
        .height(Length::Fill);
    column![parts(pages), body].spacing(space::XXL).into()
}

type Sections = iced::widget::Column<'static, Message>;

fn look_page(prefs: &Prefs, mode: Mode, fixed: bool) -> Sections {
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
    if fixed {
        light.push(about(
            "KRANG_THEME is set, so it decides until the app starts without it.",
        ));
    }
    let menu_bar = check(
        "Menu bar icon",
        "Brings the window back and says how many chats need you.",
        prefs.menu_bar,
        SettingsMessage::MenuBar,
    );
    column![
        section("Theme", themes.into()),
        section("Light or dark", light),
        section("Size", vec![parts(scale)]),
        section("Mac", vec![menu_bar]),
    ]
}

fn privacy_page(prefs: &Prefs) -> Sections {
    column![
        section(
            "When someone can see your screen",
            vec![
                check(
                    "Show chats held to this Mac",
                    "Their titles and text, in the rail, the sessions list and search. Other agents are never given them.",
                    prefs.show_held,
                    SettingsMessage::Held,
                ),
                check(
                    "Show sensitive titles",
                    "The titles of sensitive issues, on the dashboard.",
                    prefs.show_sensitive,
                    SettingsMessage::Sensitive,
                ),
            ],
        ),
        section(
            "Usage",
            vec![check(
                "Count usage outside this app",
                "Reads token counts from other apps' records on this Mac, never what was said.",
                prefs.outside_usage,
                SettingsMessage::Outside,
            )],
        ),
    ]
}

fn chats_page(import: ImportFacts, rail: Option<String>) -> Sections {
    let press = |words: &'static str, message: Option<SettingsMessage>| {
        button(
            text(words)
                .size(size::BODY)
                .font(style::ui_medium())
                .style(style::inherit),
        )
        .padding(Padding::from([space::M, space::L]))
        .style(style::secondary)
        .on_press_maybe(message.map(Message::Settings))
    };
    let import_now = (!import.busy).then_some(SettingsMessage::Import);
    let mut past = vec![
        about(
            "Copies chats from the archive named under [import] in settings.toml. The archive is only read, and a second import adds nothing.",
        ),
        press("Import past chats", import_now).into(),
    ];
    past.extend(import.said.map(|said| text(said).size(size::META).into()));
    column![section("Past chats", past)]
        .extend(rail.map(|said| {
            let said = text(said).size(size::LABEL);
            section("Projects in the rail", vec![said.into()])
        }))
        .push(section(
            "settings.toml",
            vec![
                about(
                    "Your own file. It names the rail's groups, calendars, breaks, plans and agent paths. The app reads it and never writes it.",
                ),
                press(
                    "Show settings.toml in Finder",
                    Some(SettingsMessage::Folder),
                )
                .into(),
            ],
        ))
}

fn about(words: &'static str) -> Element<'static, Message> {
    text(words).size(size::META).style(style::muted).into()
}

/// The panel's scroll, so a picture can show its lower sections.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::from(String::from("settings-scroll"))
}

/// A switch for one of the alert choices.
fn alert<'a>(prefs: &Prefs, choice: Choice, name: &'a str, about: &'a str) -> Element<'a, Message> {
    let on = prefs.alerts.get(choice);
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
    .on_press(Message::Settings(SettingsMessage::Alert(choice, !on)))
    .into()
}

fn small_button<'a>(words: &'a str, message: SettingsMessage) -> Element<'a, Message> {
    button(
        text(words)
            .size(size::LABEL)
            .font(style::ui_medium())
            .style(style::inherit),
    )
    .padding(Padding::from([space::XS, space::L]))
    .style(style::secondary)
    .on_press(Message::Settings(message))
    .into()
}

fn alert_rows(prefs: &Prefs) -> Vec<Element<'static, Message>> {
    let heading = |words: &'static str| -> Element<'static, Message> {
        text(words)
            .size(size::LABEL)
            .font(style::ui_strong())
            .into()
    };
    vec![
        heading("When an agent or a terminal needs you"),
        alert(
            prefs,
            Choice::NeedsBanner,
            "Banner",
            "Names the agent or says a terminal. Never what was said.",
        ),
        alert(
            prefs,
            Choice::NeedsSound,
            "Sound",
            "The Glass sound, at most once in five seconds.",
        ),
        alert(
            prefs,
            Choice::NeedsDock,
            "Dock",
            "Bounces once when the app is behind others, and shows how many wait. No bounce with Reduce Motion.",
        ),
        alert(
            prefs,
            Choice::BellBanner,
            "Banner for a plain bell too",
            "Off, because shells ring the bell for tab completion. A bell still marks the terminal.",
        ),
        heading("When a turn finishes"),
        alert(
            prefs,
            Choice::FinishedBanner,
            "Banner",
            "After a turn of at least after_seconds in settings.toml.",
        ),
        alert(
            prefs,
            Choice::FinishedSound,
            "Sound",
            "The Tink sound, softer than the one for needs you.",
        ),
        heading("Quiet times"),
        alert(
            prefs,
            Choice::QuietOnBreak,
            "Quiet during a break",
            "No sound, banner or bounce. The marks still show.",
        ),
        alert(
            prefs,
            Choice::QuietInFocus,
            "Quiet during a focus block",
            "A Pomodoro or deep work block in the worklog.",
        ),
        row![
            small_button("Test", SettingsMessage::TestAlert),
            text("[notifications] enabled = false in settings.toml turns every banner off.")
                .size(size::META)
                .style(style::muted),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center)
        .into(),
    ]
}

fn guide_rows() -> Vec<Element<'static, Message>> {
    let mut rows: Vec<Element<'static, Message>> = vec![
        text("Each line goes in that agent's own settings file. The app changes no agent's settings.")
            .size(size::META)
            .style(style::muted)
            .into(),
    ];
    for (index, (agent, file, line)) in super::alerts::GUIDE.iter().enumerate() {
        rows.push(
            row![
                column![
                    text(*agent).size(size::BODY).font(style::ui_medium()),
                    text(*file).size(size::META).style(style::muted),
                    text(*line).size(size::META).font(style::mono()),
                ]
                .spacing(space::XXS)
                .width(Length::Fill),
                small_button("Copy", SettingsMessage::CopyGuide(index)),
            ]
            .spacing(space::L)
            .align_y(Alignment::Center)
            .into(),
        );
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_a_choice_asks_for_it() {
        let draw = |page| view(&Prefs::default(), Mode::Dark, page, Facts::default());
        let mut ui = iced_test::simulator(draw(Page::Look));
        assert!(ui.click("Midnight").is_ok());
        assert!(ui.click("125%").is_ok());
        assert!(ui.find("Show sensitive titles").is_err());
        assert!(ui.click("Privacy").is_ok());
        let mut sent: Vec<Message> = ui.into_messages().collect();
        let mut ui = iced_test::simulator(draw(Page::Privacy));
        assert!(ui.click("Show chats held to this Mac").is_ok());
        assert!(ui.click("Show sensitive titles").is_ok());
        sent.extend(ui.into_messages());
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Settings(SettingsMessage::Paint(Paint::Midnight)),
                Message::Settings(SettingsMessage::Scale(scale)),
                Message::Settings(SettingsMessage::Page(Page::Privacy)),
                Message::Settings(SettingsMessage::Held(true)),
                Message::Settings(SettingsMessage::Sensitive(true)),
            ] if *scale == 1.25
        ));
    }

    #[test]
    fn the_alert_switches_ask_for_their_choice() {
        let page = column(
            alert_rows(&Prefs::default())
                .into_iter()
                .chain(guide_rows()),
        );
        let mut ui = iced_test::simulator(page);
        assert!(ui.click("Banner for a plain bell too").is_ok());
        assert!(ui.click("Quiet during a focus block").is_ok());
        assert!(ui.click("Test").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Settings(SettingsMessage::Alert(Choice::BellBanner, true)),
                Message::Settings(SettingsMessage::Alert(Choice::QuietInFocus, true)),
                Message::Settings(SettingsMessage::TestAlert),
            ]
        ));
    }
}
