//! The Chat and Code switch at the top of the rail. Each side has its own
//! place: a switch goes back to where that side was left. It filters what
//! the rail and the top bar list at Home. Nothing is closed, and the tab on
//! show is always listed. A project's rail is the side its group is on, and
//! its top bar lists every tab in the project.

use std::path::Path;

use iced::widget::{button, container, row, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::{guard, state};
use crate::shell::history::Entry;
use crate::shell::layout;
pub use crate::shell::prefs::Side;
use crate::style::{self, measure, size, space};

use super::{App, Body, Message, Pinned, Tab};

/// Whether a chat works in a folder of its own: not none, not the home
/// folder, and not the folder kept for chats with no project.
pub(super) fn has_folder(
    directory: Option<&str>,
    home: Option<&Path>,
    loose: Option<&Path>,
) -> bool {
    let Some(directory) = directory.filter(|directory| !directory.trim().is_empty()) else {
        return false;
    };
    let path = layout::expand_home(directory);
    if home.is_some_and(|home| path == home) {
        return false;
    }
    !loose.is_some_and(|loose| path.starts_with(loose))
}

/// The side an always-on tab is listed on. Usage and Graph are on both.
pub(super) fn pinned_side(pinned: Pinned) -> Option<Side> {
    match pinned {
        Pinned::Dashboard | Pinned::Calendar | Pinned::Worklog => Some(Side::Chat),
        Pinned::Reviews | Pinned::Compare | Pinned::Plugins => Some(Side::Code),
        Pinned::Usage | Pinned::Graph => None,
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::Chat => Side::Code,
        Side::Code => Side::Chat,
    }
}

impl App {
    /// The side the rail lists: the switch at Home, and in a project the
    /// side that project is listed on.
    pub(super) fn side(&self) -> Side {
        match self.place() {
            Some(path) => self.listed.side_of(path),
            None => self.prefs.side,
        }
    }

    /// Whether the rail lists something of this side. `None` is both. A
    /// project's rail leaves nothing out.
    pub(super) fn on_side(&self, side: Option<Side>) -> bool {
        self.place().is_some() || side.is_none_or(|side| side == self.side())
    }

    fn chat_has_folder(&self, directory: Option<&str>) -> bool {
        let home = dirs::home_dir();
        let loose = self.state_dir.as_deref().map(guard::loose_path);
        has_folder(directory, home.as_deref(), loose.as_deref())
    }

    /// Code when the tab holds a terminal, a file pane or a chat with a
    /// folder; Chat when its only work is chats with none; else both.
    pub(super) fn tab_side(&self, tab: &Tab) -> Option<Side> {
        if let Some(pinned) = self.pinned_of(tab) {
            return pinned_side(pinned);
        }
        let mut side = None;
        for (_, id) in tab.grid.iter() {
            match self.panes.get(id).map(|pane| &pane.body) {
                Some(Body::Chat(chat)) if self.chat_has_folder(chat.directory.as_deref()) => {
                    return Some(Side::Code);
                }
                Some(Body::Chat(_)) => side = Some(Side::Chat),
                Some(
                    Body::Terminal(_)
                    | Body::Editor(_)
                    | Body::Files(_)
                    | Body::Work(_)
                    | Body::Preview(_)
                    | Body::Reviews(_)
                    | Body::Compare(_)
                    | Body::Plugins(_),
                ) => return Some(Side::Code),
                _ => {}
            }
        }
        side
    }

    /// The side a kept chat is listed on.
    pub(super) fn entry_side(&self, entry: &Entry) -> Side {
        match entry.project.is_some() || self.chat_has_folder(entry.directory.as_deref()) {
            true => Side::Code,
            false => Side::Chat,
        }
    }

    /// Sets the switch, keeps it, and goes back to where that side was
    /// left.
    pub(super) fn switch_side(&mut self, side: Side) -> Task<Message> {
        let from = self.side();
        if from == side {
            return Task::none();
        }
        let place = self.place().map(String::from);
        self.side_places.insert(from, place);
        self.choose(move |prefs| prefs.side = side);
        match self.left_at(side) {
            Some(index) => {
                self.active = index;
                self.save();
                self.show_tab()
            }
            None if self.place().is_some() => self.go_home(),
            None => Task::none(),
        }
    }

    /// The tab a side was left at. With none, as after a restart: a tab of
    /// its own at Home, or else its first open project.
    fn left_at(&self, side: Side) -> Option<usize> {
        let project = |path: &str| self.tab_at(Some(path)).filter(|_| self.of_side(path, side));
        match self.side_places.get(&side) {
            Some(Some(path)) => project(path).or_else(|| self.home_tab(side)),
            Some(None) => self.home_tab(side),
            None => self.home_tab(side).or_else(|| {
                let shown = self.projects_shown();
                shown.iter().find_map(|path| project(path))
            }),
        }
    }

    /// The tab at Home last shown on a side, or the first that is that
    /// side's alone.
    pub(super) fn home_tab(&self, side: Side) -> Option<usize> {
        let home = |tab: &Tab| tab.project.is_none();
        let last = self.side_homes.get(&side);
        let holds = |tab: &Tab| last.is_some_and(|last| tab.grid.iter().any(|(_, id)| id == last));
        let mut tabs = self.tabs.iter();
        tabs.position(|tab| home(tab) && holds(tab)).or_else(|| {
            let mut tabs = self.tabs.iter();
            tabs.position(|tab| home(tab) && self.tab_side(tab) == Some(side))
        })
    }

    fn of_side(&self, path: &str, side: Side) -> bool {
        self.listed.side_of(path) == side
    }

    /// The projects with a tab in the bar: the ones of the side on show. A
    /// narrow window has no rail, so no switch, and its bar has them all.
    pub(super) fn bar_projects(&self) -> Vec<String> {
        let side = self.side();
        let narrow = self.width < measure::NARROW;
        let mut shown = self.projects_shown();
        shown.retain(|path| narrow || self.of_side(path, side));
        shown
    }

    /// A project takes the switch to its side, so Home from there is that
    /// side's Home.
    pub(super) fn follow_project(&mut self) {
        let side = self.side();
        if self.prefs.side != side {
            self.choose(move |prefs| prefs.side = side);
        }
    }

    /// The most urgent state among the chats of a side, so its part of the
    /// switch can say that one waits there.
    fn side_state(&self, side: Side) -> state::State {
        let there = |tab: &&Tab| match tab.project.as_deref() {
            Some(path) => self.of_side(path, side),
            None => self.tab_side(tab) == Some(side),
        };
        let panes = self.tabs.iter().filter(there);
        state::most_urgent(
            panes
                .flat_map(|tab| tab.grid.iter())
                .filter_map(|(_, id)| self.pane_state(*id)),
        )
    }

    /// A page of one side takes the switch with it.
    pub(super) fn follow_side(&mut self, pinned: Pinned) {
        if let Some(side) = pinned_side(pinned).filter(|side| *side != self.prefs.side) {
            self.choose(move |prefs| prefs.side = side);
        }
    }

    /// The key and the palette: to the side not shown.
    pub(super) fn toggle_side(&mut self) -> Task<Message> {
        self.switch_side(other(self.side()))
    }

    /// The two-way switch at the top of the rail.
    pub(super) fn side_switch(&self) -> Element<'_, Message> {
        let shown = self.side();
        let parts = [(Side::Chat, "Chat"), (Side::Code, "Code")].map(|(side, words)| {
            let words = text(words)
                .size(size::LABEL)
                .font(style::ui_medium())
                .style(style::inherit);
            let dot = (side != shown)
                .then(|| super::chat::marker(self.side_state(side)))
                .flatten();
            let words = row![words]
                .extend(dot.map(style::dot))
                .spacing(space::S)
                .align_y(Alignment::Center);
            button(container(words).center_x(Length::Fill))
                .width(Length::Fill)
                .padding(Padding::from([space::XS, space::XS]))
                .style(style::segment(side == shown))
                .on_press(Message::Side(side))
                .into()
        });
        container(row(parts).spacing(space::XXS))
            .padding(space::XXS)
            .style(style::segments)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_chat_has_a_folder_unless_it_is_none_home_or_the_loose_one() {
        let home = PathBuf::from("/home/demo");
        let loose = PathBuf::from("/state/chats-without-a-project");
        let rule = |directory| has_folder(directory, Some(&home), Some(&loose));
        assert!(!rule(None));
        assert!(!rule(Some("")));
        assert!(!rule(Some("/home/demo")));
        assert!(!rule(Some("/home/demo/")));
        assert!(!rule(Some("/state/chats-without-a-project")));
        assert!(!rule(Some("/state/chats-without-a-project/one")));
        assert!(rule(Some("/home/demo/src/tide-times")));
        assert!(rule(Some("/state")));
        // A path written from the home folder is read the same way.
        let real = dirs::home_dir();
        assert!(!has_folder(Some("~"), real.as_deref(), None));
        assert!(has_folder(Some("~/src/tide-times"), real.as_deref(), None));
    }

    #[test]
    fn each_always_on_tab_has_its_side() {
        assert_eq!(pinned_side(Pinned::Dashboard), Some(Side::Chat));
        assert_eq!(pinned_side(Pinned::Calendar), Some(Side::Chat));
        assert_eq!(pinned_side(Pinned::Worklog), Some(Side::Chat));
        assert_eq!(pinned_side(Pinned::Reviews), Some(Side::Code));
        assert_eq!(pinned_side(Pinned::Compare), Some(Side::Code));
        assert_eq!(pinned_side(Pinned::Plugins), Some(Side::Code));
        assert_eq!(pinned_side(Pinned::Usage), None);
        assert_eq!(pinned_side(Pinned::Graph), None);
    }
}
