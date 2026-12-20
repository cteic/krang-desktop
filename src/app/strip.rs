//! The strip of icons at the far left of a wide window: the app's own
//! pages, and the settings at its foot. Every page is here on both sides
//! of the Chat and Code switch. Going to one still moves the switch to
//! its side: see `side.rs`.

use iced::widget::{Space, button, column, container, stack, text};
use iced::{Alignment, Element, Length, Padding};

use crate::style::{self, Icon, measure, size, space};

use super::topbar::{BarMessage, Drawer};
use super::{App, Body, Message, Pinned};

/// The pages, top to bottom.
pub(super) const PAGES: [Pinned; 8] = [
    Pinned::Dashboard,
    Pinned::Calendar,
    Pinned::Worklog,
    Pinned::Reviews,
    Pinned::Usage,
    Pinned::Graph,
    Pinned::Compare,
    Pinned::Plugins,
];

/// The name a page's icon is found by.
pub(super) fn id_of(pinned: Pinned) -> &'static str {
    match pinned {
        Pinned::Dashboard => "strip-dashboard",
        Pinned::Usage => "strip-usage",
        Pinned::Calendar => "strip-calendar",
        Pinned::Worklog => "strip-worklog",
        Pinned::Reviews => "strip-reviews",
        Pinned::Plugins => "strip-plugins",
        Pinned::Compare => "strip-compare",
        Pinned::Graph => "strip-graph",
    }
}

pub(super) const SETTINGS_ID: &str = "strip-settings";

/// What one icon of the strip says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Page {
    pub pinned: Pinned,
    /// The page is the one on show.
    pub shown: bool,
    /// Reviews: the pull requests that need the person.
    pub count: Option<usize>,
    /// The dashboard: the most urgent state of any chat.
    pub marker: Option<style::Step>,
}

fn icon_button<'a>(icon: Icon, on: bool, message: Message) -> Element<'a, Message> {
    button(
        container(style::icon(icon).size(size::GLYPH))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(measure::BAR_CONTROL)
    .height(measure::BAR_CONTROL)
    .padding(space::NONE)
    .style(style::project_tab(on))
    .on_press(message)
    .into()
}

/// A mark at the icon's top right corner.
fn cornered<'a>(
    control: Element<'a, Message>,
    mark: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let Some(mark) = mark else {
        return control;
    };
    stack![
        control,
        container(mark)
            .align_right(Length::Fill)
            .align_top(Length::Fill)
    ]
    .into()
}

impl App {
    /// How many pull requests need the person, when a Reviews page is
    /// open and has read them. None when none is open: nothing is guessed.
    fn reviews_waiting(&self) -> Option<usize> {
        self.panes.values().find_map(|pane| match &pane.body {
            Body::Reviews(reviews) => reviews.needs_me(),
            _ => None,
        })
    }

    /// Every page, with what its icon says.
    pub(super) fn strip_pages(&self) -> Vec<Page> {
        let shown = self.pinned_of(self.tab());
        let urgent = self.live.headline();
        let waiting = self.reviews_waiting().filter(|count| *count > 0);
        PAGES
            .into_iter()
            .map(|pinned| Page {
                pinned,
                shown: shown == Some(pinned),
                count: waiting.filter(|_| pinned == Pinned::Reviews),
                marker: urgent
                    .filter(|_| pinned == Pinned::Dashboard)
                    .and_then(|(state, _)| super::chat::marker(state)),
            })
            .collect()
    }

    pub(super) fn strip(&self) -> Element<'_, Message> {
        let pages = self.strip_pages().into_iter().map(|page| {
            let icon = icon_button(page.pinned.icon(), page.shown, Message::Pinned(page.pinned));
            let count = page.count.map(|count| {
                let count = text(count.to_string())
                    .size(size::TAG)
                    .font(style::ui_strong())
                    .line_height(text::LineHeight::Relative(1.0));
                container(count)
                    .padding(Padding::from([space::XXS, space::XS]))
                    .style(style::badge)
                    .into()
            });
            let mark = count.or_else(|| page.marker.map(style::dot));
            let icon = container(cornered(icon, mark)).id(id_of(page.pinned));
            style::hint_beside(icon, page.pinned.label(), None)
        });
        let settings = icon_button(
            Icon::Settings,
            self.bar.drawer == Some(Drawer::Settings),
            Message::Bar(BarMessage::Toggle(Drawer::Settings)),
        );
        let settings = style::hint_beside(
            container(settings).id(SETTINGS_ID),
            "Themes and settings",
            Some("Cmd+,"),
        );
        column(pages)
            .push(Space::new().height(Length::Fill))
            .push(settings)
            .spacing(space::XS)
            .padding(Padding::from([space::S, space::NONE]).bottom(space::XS))
            .width(measure::STRIP)
            .align_x(Alignment::Center)
            .into()
    }
}
