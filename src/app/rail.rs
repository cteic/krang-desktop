//! The rail down the left of a wide window: what belongs to the place that
//! is open in the top bar. Home has the always-on tabs and the chats with
//! no project. A project has its documents, chats, editors and terminals.
//! The Chat and Code switch at its top filters Home's list: see `side.rs`.

use iced::widget::{button, column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::harness;
use crate::shell::layout::{PaneKind, Tree};
use crate::shell::prefs;
use crate::shell::projects as registry;
use crate::style::{self, Icon, measure, size, space};

use super::projects::ProjectMessage;
use super::shortcuts::Action;
use super::side::{self, Side};
use super::{App, Body, Message, NewPane, Pinned, Tab};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RailMessage {
    /// The pointer is on the edge, or left it.
    Near(bool),
    Grab,
    /// The pointer is this far from the window's left edge.
    To(f32),
    Drop,
    /// Back to the width it came with.
    Reset,
}

/// What the pointer does to the rail while its edge is held.
pub(super) fn held_message(event: &iced::Event) -> Option<Message> {
    use iced::mouse::{Button, Event};
    Some(Message::Rail(match event {
        iced::Event::Mouse(Event::CursorMoved { position }) => RailMessage::To(position.x),
        iced::Event::Mouse(Event::ButtonReleased(Button::Left)) => RailMessage::Drop,
        _ => return None,
    }))
}

/// What the pointer is doing to the rail's edge.
#[derive(Debug, Default)]
pub struct Rail {
    pub held: bool,
    near: bool,
}

impl App {
    /// Takes up what another part of the app wrote to the file since.
    pub(super) fn reread_choices(&mut self) {
        if let Some(dir) = self.state_dir.as_deref().filter(|_| self.persist) {
            self.prefs = prefs::Prefs::load(dir);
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

    /// A new chat where the window is: in the project, at Home on Chat
    /// in a folder of its own, at Home on Code where the focused pane works.
    pub(super) fn new_chat(&mut self) -> Task<Message> {
        let agent = harness::preferred(&self.available);
        let mut spec = self.new_tab_spec(NewPane::Chat(agent));
        if self.side() == Side::Chat
            && let Tree::Pane(pane) = &mut spec.tree
            && let PaneKind::Chat { directory, .. } = &mut pane.kind
        {
            *directory = self.chat_folder(None);
        }
        self.open_tab(spec)
    }

    /// One row of the rail: an icon, a name and what stands at its end.
    fn rail_row<'a>(
        &self,
        icon: Icon,
        name: &'a str,
        end: Option<Element<'a, Message>>,
        shown: bool,
        message: Message,
    ) -> Element<'a, Message> {
        let name = text(name)
            .size(size::BODY)
            .font(style::ui_medium())
            .style(style::inherit)
            .width(Length::Fill);
        button(
            row![style::icon(icon), name]
                .extend(end)
                .spacing(space::L)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::L]))
        .style(style::outline_item(shown))
        .on_press(message)
        .into()
    }

    fn rail_heading<'a>(&self, name: &'a str) -> Element<'a, Message> {
        container(text(name).size(size::META).style(style::muted))
            .padding(Padding::from([space::S, space::L]).top(space::XL))
            .into()
    }

    /// Whether a tab has a chat in it, alone or beside other panes.
    fn has_chat(&self, tab: &Tab) -> bool {
        tab.grid.iter().any(|(_, id)| {
            matches!(
                self.panes.get(id).map(|pane| &pane.body),
                Some(Body::Chat(_))
            )
        })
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

    /// The project's name at the head of its rail, and the star that keeps
    /// its tab in the top bar.
    fn project_heading(&self, path: &str) -> Element<'_, Message> {
        let favourite = self.projects.get(path).is_some_and(|known| known.favourite);
        let name = text(registry::name_of(path))
            .size(size::HEADING)
            .font(style::ui_strong())
            .wrapping(text::Wrapping::None);
        let star = button(
            container(style::icon(Icon::Star))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(measure::CONTROL)
        .height(measure::CONTROL)
        .padding(space::NONE)
        .style(style::star(favourite))
        .on_press(Message::Project(ProjectMessage::Favourite(
            path.to_string(),
        )));
        let says = match favourite {
            true => "Stop keeping this tab",
            false => "Keep this tab in the bar",
        };
        row![
            container(name).width(Length::Fill).clip(true),
            style::hint(star, says, None),
        ]
        .spacing(space::S)
        .padding(Padding::from([space::S, space::L]))
        .align_y(Alignment::Center)
        .into()
    }

    /// The always-on tabs. The dashboard's row says when a chat has
    /// something to report: the most urgent state, and how many are in it.
    fn pinned_rows(&self) -> Element<'_, Message> {
        let shown = self.pinned_of(self.tab());
        let listed = Pinned::ALL
            .into_iter()
            .filter(|pinned| shown == Some(*pinned) || self.on_side(side::pinned_side(*pinned)));
        let rows = listed.map(|pinned| {
            let urgent = self
                .live
                .headline()
                .filter(|_| pinned == Pinned::Dashboard)
                .and_then(|(state, count)| Some((super::chat::marker(state)?, count)));
            let end = urgent.map(|(marker, count)| {
                let count = text(count.to_string())
                    .size(size::META)
                    .style(style::inherit);
                row![style::dot(marker), count]
                    .spacing(space::S)
                    .align_y(Alignment::Center)
                    .into()
            });
            self.rail_row(
                pinned.icon(),
                pinned.label(),
                end,
                shown == Some(pinned),
                Message::Pinned(pinned),
            )
        });
        column(rows).spacing(space::XXS).into()
    }

    /// Tabs by their place in the window, the shown one with its panes
    /// under it when it has more than one.
    fn tab_rows(&self, tabs: Vec<usize>) -> Element<'_, Message> {
        let mut list = column![].spacing(space::XXS);
        for index in tabs {
            list = list.push(self.tab_button(index, &self.tabs[index], true));
            if index == self.active && self.tabs[index].grid.len() > 1 {
                list = list.push(self.outline());
            }
        }
        list.into()
    }

    pub(super) fn rail(&self) -> Element<'_, Message> {
        let place = self.place();
        let keys = |keys| Some(style::keys(keys));
        let act = Message::Shortcut;
        // The tab on show is always listed, whatever the switch says.
        let here: Vec<usize> = (0..self.tabs.len())
            .filter(|index| {
                let tab = &self.tabs[*index];
                tab.project.as_deref() == place
                    && self.pinned_of(tab).is_none()
                    && (*index == self.active || self.on_side(self.tab_side(tab)))
            })
            .collect();
        let (chats, others): (Vec<usize>, Vec<usize>) = here
            .into_iter()
            .partition(|index| self.has_chat(&self.tabs[*index]));
        let mut list = column![].spacing(space::XXS);
        match place {
            None => {
                list = list.push(self.pinned_rows());
                let plugins = self.pinned_of(self.tab()) == Some(Pinned::Plugins);
                if plugins || self.on_side(side::pinned_side(Pinned::Plugins)) {
                    list = list.push(self.plugins_row());
                }
            }
            Some(_) => {
                list = list.push(self.rail_row(
                    Icon::Document,
                    "Documents",
                    None,
                    false,
                    Message::Documents,
                ));
            }
        }
        if !chats.is_empty() {
            list = list
                .push(self.rail_heading("Chats"))
                .push(self.tab_rows(chats));
        }
        if !others.is_empty() {
            list = list
                .push(self.rail_heading("Files and terminals"))
                .push(self.tab_rows(others));
        }
        let recent = self.recent_chats();
        if !recent.is_empty() {
            list = list.push(self.rail_heading("Earlier"));
        }
        for entry in recent {
            // Clipped by the row, not cut by a count of letters, so a
            // title uses the width the rail has.
            let line = container(
                text(shown_title(entry))
                    .size(size::LABEL)
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true);
            list = list.push(
                button(line)
                    .width(Length::Fill)
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::outline_item(false))
                    .on_press(Message::Reopen(entry.id.clone())),
            );
        }
        let new = column![
            self.rail_row(
                Icon::Add,
                "New chat",
                keys("Cmd+N"),
                false,
                act(Action::NewChat)
            ),
            self.rail_row(
                Icon::Terminal,
                "New terminal",
                keys("Cmd+T"),
                false,
                act(Action::NewTab)
            ),
        ]
        .extend((!self.recent.is_empty()).then(|| {
            self.rail_row(
                Icon::Search,
                "Search chats",
                keys("Cmd+Y"),
                false,
                act(Action::SearchChats),
            )
        }))
        .extend(self.is_native().then(|| {
            self.rail_row(
                Icon::Phone,
                "Preview the app",
                None,
                false,
                Message::ShowPreview,
            )
        }))
        .extend(self.is_native().then(|| {
            self.rail_row(
                Icon::Phone,
                "Preview on both",
                None,
                false,
                Message::PreviewBoth,
            )
        }))
        .spacing(space::XXS);
        column![self.side_switch()]
            .extend(place.map(|path| self.project_heading(path)))
            .push(new)
            .push(
                scrollable(list)
                    .direction(style::scroll_lane())
                    .style(style::scrollbar)
                    .height(Length::Fill),
            )
            .push(self.notice_line())
            .push(container(self.add_pane_button(true)).width(Length::Fill))
            .spacing(space::L)
            .padding(
                Padding::from([space::S, space::L])
                    .bottom(space::L)
                    .right(space::XXS),
            )
            .width(self.prefs.rail)
            .into()
    }
}

/// What the rail's list of earlier chats calls a chat. A chat held to
/// models on this Mac is listed without its title, as the sessions list
/// does: the rail is on screen whatever pane is open.
fn shown_title(entry: &crate::shell::history::Entry) -> &str {
    if entry.local_only {
        super::sessions::HIDDEN_TITLE
    } else {
        &entry.title
    }
}
