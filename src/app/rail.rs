//! The rail down the left of a wide window: the projects in their groups
//! (see `groups.rs`), the panes of the tab on show and the earlier chats of
//! the place that is open. It is where a place is chosen. The place's own
//! tabs are in the top bar: see `topbar.rs`.
//! The app's own pages are in the strip of icons beside it: see `strip.rs`.
//! The Chat and Code switch at its top filters the list: see `side.rs`.

use iced::widget::{button, column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::harness;
use crate::shell::layout::{PaneKind, Tree};
use crate::shell::prefs;
use crate::style::{self, Icon, measure, size, space};

use super::shortcuts::Action;
use super::side::Side;
use super::{App, Message, NewPane};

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
        self.read_rail();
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
                let width = x - measure::STRIP - measure::RAIL_GRIP / 2.0;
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
        if self.place().is_none()
            && self.side() == Side::Chat
            && let Tree::Pane(pane) = &mut spec.tree
            && let PaneKind::Chat { directory, .. } = &mut pane.kind
        {
            *directory = self.chat_folder(None);
        }
        self.open_tab(spec)
    }

    /// One row of the rail: an icon, a name and what stands at its end.
    pub(super) fn rail_row<'a>(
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

    pub(super) fn rail(&self) -> Element<'_, Message> {
        let keys = |keys| Some(style::keys(keys));
        let act = Message::Shortcut;
        let mut list = column![self.group_rows()].spacing(space::XXS);
        if self.tab().grid.len() > 1 {
            list = list
                .push(self.rail_heading("This tab"))
                .push(self.outline());
        }
        let recent = self.recent_chats();
        if !recent.is_empty() {
            let reveal = self.reveal_held(recent.iter().copied());
            let heading = row![container(self.rail_heading("Earlier")).width(Length::Fill)];
            list = list.push(heading.extend(reveal).align_y(Alignment::End));
        }
        let show = self.prefs.show_held;
        list = list.extend(
            recent
                .into_iter()
                .map(|entry| super::groups::kept_row(entry, show)),
        );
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
                Padding::from([space::S, space::XS])
                    .bottom(space::XS)
                    .right(space::XXS),
            )
            .width(self.prefs.rail)
            .into()
    }
}

/// What the rail's list of earlier chats calls a chat. A chat held to
/// models on this Mac is listed without its title, as the sessions list
/// does: the rail is on screen whatever pane is open. `show` is the
/// person's choice to see them.
pub(super) fn shown_title(entry: &crate::shell::history::Entry, show: bool) -> &str {
    if entry.local_only && !show {
        super::sessions::HIDDEN_TITLE
    } else {
        &entry.title
    }
}
