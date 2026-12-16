//! The rail down the left of a wide window: the switch between chats and
//! code, the always-on tabs, and the list for the side that is shown.

use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};
use iced::{Element, Length, Padding, Task};

use crate::chat::{harness, state};
use crate::shell::prefs::{self, Side};
use crate::shell::projects as registry;
use crate::style::{self, measure, size, space};

use super::projects::{self, ProjectMessage};
use super::shortcuts::Action;
use super::{App, Body, Message, NewPane, Pinned, Tab};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RailMessage {
    Side(Side),
    /// The pointer is on the edge, or left it.
    Near(bool),
    Grab,
    /// The pointer is this far from the window's left edge.
    To(f32),
    Drop,
    /// Back to the width it came with.
    Reset,
}

/// What the pointer is doing to the rail's edge, and the tab each side last
/// showed, by one of its panes.
#[derive(Debug, Default)]
pub struct Rail {
    pub held: bool,
    near: bool,
    chat: Option<u64>,
    code: Option<u64>,
}

impl App {
    /// The side a tab is listed on. An always-on tab is on both, so it is on
    /// neither. A tab of chats with no project is a conversation; anything
    /// with a project, an editor or a terminal is code.
    pub(super) fn side_of(&self, tab: &Tab) -> Option<Side> {
        if self.pinned_of(tab).is_some() {
            return None;
        }
        let chats = |id: &u64| {
            matches!(
                self.panes.get(id).map(|pane| &pane.body),
                Some(Body::Chat(_))
            )
        };
        let only_chats = tab.grid.iter().all(|(_, id)| chats(id));
        Some(match tab.project.is_none() && only_chats {
            true => Side::Chat,
            false => Side::Code,
        })
    }

    /// Keeps the rail on the side of the tab that is shown, however it came
    /// to be shown, so the tab in front is always in the list.
    pub(super) fn follow_side(&mut self) {
        let tab = self.tab();
        let Some(side) = self.side_of(tab) else {
            return;
        };
        let pane = tab.grid.iter().map(|(_, id)| *id).next();
        match side {
            Side::Chat => self.rail_state.chat = pane,
            Side::Code => self.rail_state.code = pane,
        }
        if self.prefs.side != side {
            self.choose(|prefs| prefs.side = side);
        }
    }

    /// Changes a preference, here and in the file.
    pub(super) fn choose(&mut self, edit: impl Fn(&mut prefs::Prefs)) {
        edit(&mut self.prefs);
        if let Some(dir) = self.state_dir.as_deref().filter(|_| self.persist)
            && let Err(error) = prefs::change(dir, edit)
        {
            eprintln!("krang-desktop: could not save the preferences: {error}");
        }
    }

    pub(super) fn rail_update(&mut self, message: RailMessage) -> Task<Message> {
        match message {
            RailMessage::Side(side) => return self.show_side(side),
            RailMessage::Near(near) => self.rail_state.near = near,
            RailMessage::Grab => self.rail_state.held = true,
            RailMessage::To(x) => {
                let width = x - measure::RAIL_GRIP / 2.0;
                self.prefs.rail = width.clamp(prefs::RAIL_LEAST, prefs::RAIL_MOST);
            }
            RailMessage::Drop => {
                self.rail_state.held = false;
                let width = self.prefs.rail;
                self.choose(|prefs| prefs.rail = width);
            }
            RailMessage::Reset => {
                self.rail_state.held = false;
                self.choose(|prefs| prefs.rail = prefs::RAIL);
            }
        }
        Task::none()
    }

    /// Goes to the tab a side last showed, or its first. A side with no tab
    /// shows its list, and Chat starts a conversation.
    fn show_side(&mut self, side: Side) -> Task<Message> {
        let last = match side {
            Side::Chat => self.rail_state.chat,
            Side::Code => self.rail_state.code,
        };
        let holds = |tab: &Tab| last.is_some_and(|last| tab.grid.iter().any(|(_, id)| *id == last));
        let here = |tab: &Tab| self.side_of(tab) == Some(side);
        let at = self
            .tabs
            .iter()
            .position(|tab| here(tab) && holds(tab))
            .or_else(|| self.tabs.iter().position(here));
        self.choose(|prefs| prefs.side = side);
        match at {
            Some(index) => {
                self.active = index;
                self.show_tab()
            }
            None if side == Side::Chat => self.new_chat(),
            None => Task::none(),
        }
    }

    /// A chat on the side that is shown: in the project in front, or in a
    /// folder of its own.
    pub(super) fn new_chat(&mut self) -> Task<Message> {
        let agent = harness::preferred(&self.available);
        let mut spec = self.new_tab_spec(NewPane::Chat(agent));
        if self.prefs.side == Side::Chat {
            spec.project = None;
            if let crate::shell::layout::Tree::Pane(pane) = &mut spec.tree
                && let crate::shell::layout::PaneKind::Chat { directory, .. } = &mut pane.kind
            {
                *directory = self.chat_folder(None);
            }
        }
        self.open_tab(spec)
    }

    /// Chat and Code. The side that is not shown says when a chat on it has
    /// something to report.
    fn side_switch(&self) -> Element<'_, Message> {
        let part = |name: &'static str, side: Side| {
            let shown = self.prefs.side == side;
            let urgent = state::most_urgent(
                self.tabs
                    .iter()
                    .filter(|tab| !shown && self.side_of(tab) == Some(side))
                    .flat_map(|tab| tab.grid.iter())
                    .filter_map(|(_, id)| match &self.panes.get(id)?.body {
                        Body::Chat(chat) => Some(chat.state()),
                        _ => None,
                    }),
            );
            let mut label = row![text(name).size(size::BODY).style(style::inherit)]
                .spacing(space::S)
                .align_y(iced::Alignment::Center);
            if let Some(marker) = super::chat::marker(urgent) {
                label = label.push(style::dot(marker));
            }
            button(container(label).center_x(Length::Fill))
                .width(Length::Fill)
                .padding(Padding::from([space::XS, space::L]))
                .style(style::segment(shown))
                .on_press(Message::Rail(RailMessage::Side(side)))
        };
        container(row![part("Chat", Side::Chat), part("Code", Side::Code)].spacing(space::XXS))
            .padding(space::XXS)
            .style(style::segments)
            .into()
    }

    fn new_button(&self) -> Element<'_, Message> {
        let part = |name: &'static str, keys: &'static str, action: Action| {
            button(
                row![
                    text(name).size(size::BODY).style(style::inherit),
                    Space::new().width(Length::Fill),
                    style::keys(keys),
                ]
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([space::S, space::L]))
            .style(style::tab(false))
            .on_press(Message::Shortcut(action))
        };
        let terminal =
            (self.prefs.side == Side::Code).then(|| part("New terminal", "Cmd+T", Action::NewTab));
        column![part("New chat", "Cmd+N", Action::NewChat)]
            .extend(terminal.map(Element::from))
            .spacing(space::XXS)
            .into()
    }

    /// The rail's edge. It is dragged to size the rail, and a double click
    /// puts the width back.
    pub(super) fn rail_grip(&self) -> Element<'_, Message> {
        let lit = self.rail_state.held || self.rail_state.near;
        let say = |message| Message::Rail(message);
        mouse_area(
            container(style::grip(lit))
                .center_x(measure::RAIL_GRIP)
                .height(Length::Fill),
        )
        .interaction(iced::mouse::Interaction::ResizingHorizontally)
        .on_enter(say(RailMessage::Near(true)))
        .on_exit(say(RailMessage::Near(false)))
        .on_press(say(RailMessage::Grab))
        .on_double_click(say(RailMessage::Reset))
        .into()
    }

    /// A project's heading in the rail: its name, which goes to it, and a
    /// star that keeps it listed.
    fn project_heading(&self, path: &str) -> Element<'_, Message> {
        let current = self.tab().project.as_deref() == Some(path);
        let favourite = self.projects.get(path).is_some_and(|known| known.favourite);
        let name = text(registry::name_of(path))
            .size(size::LABEL)
            .font(style::ui_strong())
            .style(style::inherit)
            .wrapping(text::Wrapping::None);
        let star = text(if favourite { "★" } else { "☆" })
            .size(size::LABEL)
            .style(style::inherit);
        // The star shows where it is set, and on the project that is open.
        let star = (favourite || current).then(|| {
            button(
                container(star)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(measure::CONTROL)
            .height(measure::CONTROL)
            .padding(space::NONE)
            .style(style::quiet)
            .on_press(Message::Project(ProjectMessage::Favourite(
                path.to_string(),
            )))
        });
        row![
            button(container(name).width(Length::Fill).clip(true))
                .width(Length::Fill)
                .padding(Padding::from([space::S, space::L]))
                .style(style::tab(current))
                .on_press(Message::Project(ProjectMessage::Open(path.to_string()))),
        ]
        .extend(star.map(Element::from))
        .spacing(space::XXS)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// The rail down the left of a wide window: each project with its tabs
    /// under it, then the tabs that belong to no project. The shown tab
    /// lists its panes.
    pub(super) fn rail(&self) -> Element<'_, Message> {
        let of: Vec<Option<&str>> = self.tabs.iter().map(|tab| tab.project.as_deref()).collect();
        let groups = projects::groups(&self.projects, &of);
        let grouped = groups.iter().any(|group| group.project.is_some());
        let side = self.prefs.side;
        let mut tabs = column![].spacing(space::XXS);
        // The always-on tabs come first and are never in the list below.
        let shown = self.pinned_of(self.tab());
        for pinned in Pinned::ALL {
            let selected = shown == Some(pinned);
            let label = text(pinned.label())
                .size(size::BODY)
                .font(if selected {
                    style::ui_strong()
                } else {
                    style::ui()
                })
                .style(style::inherit);
            // The dashboard's row says when a chat has something to
            // report: the most urgent state, and how many chats are in it.
            let urgent = self
                .live
                .headline()
                .filter(|_| pinned == Pinned::Dashboard)
                .and_then(|(state, count)| Some((super::chat::marker(state)?, count)));
            let mut label = row![label]
                .spacing(space::S)
                .align_y(iced::Alignment::Center);
            if let Some((marker, count)) = urgent {
                label = label
                    .push(Space::new().width(Length::Fill))
                    .push(style::dot(marker))
                    .push(
                        text(count.to_string())
                            .size(size::META)
                            .style(style::inherit),
                    );
            }
            tabs = tabs.push(
                button(label)
                    .width(Length::Fill)
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::tab(selected))
                    .on_press(Message::Pinned(pinned)),
            );
        }
        for mut group in groups {
            group
                .tabs
                .retain(|index| self.side_of(&self.tabs[*index]) == Some(side));
            if side == Side::Chat && group.project.is_some() {
                continue;
            }
            if group.tabs.is_empty() && group.project.is_none() {
                continue;
            }
            match group.project {
                Some(path) => {
                    tabs = tabs.push(self.project_heading(path));
                    if self.tab().project.as_deref() == Some(path) {
                        let label = text("Documents").size(size::LABEL).style(style::inherit);
                        let row = button(label)
                            .width(Length::Fill)
                            .padding(Padding::from([space::XS, space::L]))
                            .style(style::outline_item(false))
                            .on_press(Message::Documents);
                        tabs = tabs.push(container(row).padding(Padding::default().left(space::L)));
                    }
                }
                None if grouped && side == Side::Code => {
                    tabs = tabs.push(
                        container(text("No project").size(size::META).style(style::muted))
                            .padding(Padding::from([space::S, space::L]).top(space::L)),
                    );
                }
                None => {}
            }
            let indent = if grouped && side == Side::Code {
                space::L
            } else {
                space::NONE
            };
            for index in group.tabs {
                let mut under = column![self.tab_button(index, &self.tabs[index], true)];
                if index == self.active {
                    under = under.push(self.outline());
                }
                tabs = tabs.push(container(under).padding(Padding::default().left(indent)));
            }
        }
        let recent = self.recent_chats();
        if !recent.is_empty() {
            tabs = tabs.push(
                container(text("Recent chats").size(size::META).style(style::muted))
                    .padding(Padding::from([space::S, space::L]).top(space::L)),
            );
        }
        for entry in recent {
            // Clipped by the row, not cut by a count of letters, so a
            // title uses the width the rail has.
            let line = container(
                text(entry.title.as_str())
                    .size(size::LABEL)
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true);
            tabs = tabs.push(
                button(line)
                    .width(Length::Fill)
                    .padding(Padding::from([space::XS, space::L]))
                    .style(style::outline_item(false))
                    .on_press(Message::Reopen(entry.id.clone())),
            );
        }
        let open = button(
            row![
                text("Open project")
                    .size(size::BODY)
                    .font(style::ui_strong())
                    .style(style::inherit),
                Space::new().width(Length::Fill),
                style::keys("Cmd+Shift+O"),
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([space::M, space::L]))
        .style(style::secondary)
        .on_press(Message::Shortcut(Action::Projects));
        let open = (side == Side::Code).then(|| container(open).width(Length::Fill).into());
        let settings = button(text("Settings").size(size::BODY).style(style::inherit))
            .width(Length::Fill)
            .padding(Padding::from([space::S, space::L]))
            .style(style::tab(shown == Some(Pinned::Settings)))
            .on_press(Message::Pinned(Pinned::Settings));
        column![
            self.side_switch(),
            self.new_button(),
            scrollable(tabs)
                .direction(style::scroll_lane())
                .style(style::scrollbar)
                .height(Length::Fill),
            self.notice_line(),
        ]
        .extend(open)
        .push(container(self.add_pane_button(true)).width(Length::Fill))
        .push(settings)
        .spacing(space::L)
        .padding(
            Padding::from([space::XL, space::L])
                .bottom(space::L)
                .right(space::XXS),
        )
        .width(self.prefs.rail)
        .into()
    }
}
