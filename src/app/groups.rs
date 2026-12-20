//! The projects in Home's rail, under their headings, and what being in a
//! held folder means for a chat. Which project goes where is decided in
//! `shell::rail`. This file draws it and keeps the chats on this Mac.

use std::collections::HashMap;

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::{harness, state};
use crate::shell::history::Entry;
use crate::shell::import::ARCHIVE;
use crate::shell::layout::{Axis, EditorMode, PaneKind, PaneSpec, Tree};
use crate::shell::projects as registry;
use crate::shell::rail::Rail;
use crate::style::{self, Icon, size, space};

use super::projects::{ProjectMessage, RECENT};
use super::settings::SettingsMessage;
use super::side::{self, Side};
use super::{App, Body, Message, Pinned};

#[derive(Debug, Clone, PartialEq)]
pub enum GroupMessage {
    /// Open or close a heading, by its key.
    Toggle(String),
    /// Search only the chats in the Archive.
    SearchArchive,
}

/// The keys of the two headings that are not groups.
const APP: &str = "app";
const ARCHIVED: &str = "archive";
/// How many of the Archive's chats the rail lists. Search finds the rest.
const ARCHIVE_SHOWN: usize = 20;

fn key_of(group: &str) -> String {
    format!("group:{group}")
}

/// What a closed App heading says it holds.
fn summary(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    }
}

impl App {
    /// Reads `[rail]` again. An open chat in a folder the file now holds is
    /// held from here on.
    pub(super) fn read_rail(&mut self) {
        let text = self
            .state_dir
            .as_deref()
            .and_then(|dir| std::fs::read_to_string(dir.join(harness::SETTINGS_FILE)).ok())
            .unwrap_or_default();
        let look = || {
            let listed = std::env::var(registry::ENV_ROOTS).ok();
            let roots = registry::roots(listed.as_deref(), dirs::home_dir().as_deref());
            registry::discover(&roots)
        };
        let mut listed = Rail::read(&text, &self.projects, look);
        if listed.refused.is_some() || listed.import_unread {
            listed.keep_holds(&self.listed);
        }
        self.listed = listed;
        self.hold_chats();
    }

    /// Keeps on this Mac every open chat that works in a held folder, or
    /// is in a held project's tab. It runs after every message, so nothing
    /// can be sent from a chat that has not been through it.
    pub(super) fn hold_chats(&mut self) {
        for tab in &self.tabs {
            let project = tab.project.as_deref();
            let held = project.is_some_and(|path| self.listed.holds(path));
            for (_, id) in tab.grid.iter() {
                if let Some(Body::Chat(chat)) = self.panes.get_mut(id).map(|pane| &mut pane.body)
                    && !chat.local_only
                    && (held
                        || chat
                            .directory
                            .as_deref()
                            .is_some_and(|folder| self.listed.holds(folder)))
                {
                    chat.stay_local();
                }
            }
        }
    }

    /// What a project opens with: a chat. A folder with no repository on
    /// the Chat side has its notes and the calendar beside it.
    pub(super) fn project_tree(&self, path: &str) -> Tree {
        let pane = |kind| Tree::Pane(PaneSpec { title: None, kind });
        let chat = pane(PaneKind::Chat {
            agent: harness::preferred(&self.available),
            directory: Some(path.to_string()),
            mode: crate::chat::Mode::ReadOnly,
            trusted: false,
            transcript: Default::default(),
            model: None,
            local_only: Some(false),
            draft: String::new(),
        });
        let repository = std::path::Path::new(path).join(".git").exists();
        if repository || self.listed.side_of(path) == Side::Code {
            return chat;
        }
        let notes = pane(PaneKind::Editor {
            vault: Some(path.to_string()),
            path: None,
            mode: EditorMode::Edit,
        });
        Tree::Split {
            axis: Axis::Vertical,
            ratio: 0.5,
            a: Box::new(chat),
            b: Box::new(Tree::Split {
                axis: Axis::Horizontal,
                ratio: 0.5,
                a: Box::new(notes),
                b: Box::new(pane(PaneKind::Calendar)),
            }),
        }
    }

    pub(super) fn group_update(&mut self, message: GroupMessage) -> Task<Message> {
        match message {
            GroupMessage::Toggle(key) => {
                let open = !self.heading_open(&key);
                self.choose(move |prefs| {
                    prefs.headings.insert(key.clone(), open);
                });
                Task::none()
            }
            GroupMessage::SearchArchive => self.open_search_in(Some(ARCHIVE)),
        }
    }

    /// Groups start open. App and the Archive start closed.
    fn heading_open(&self, key: &str) -> bool {
        let kept = self.prefs.headings.get(key).copied();
        kept.unwrap_or(key != APP && key != ARCHIVED)
    }

    /// The most urgent state of the chats open in a project.
    fn project_state(&self, path: &str) -> state::State {
        let tabs = self.tabs.iter();
        state::most_urgent(
            tabs.filter(|tab| tab.project.as_deref() == Some(path))
                .flat_map(|tab| tab.grid.iter())
                .filter_map(|(_, id)| self.pane_state(*id)),
        )
    }

    /// The projects in no group on this side: open ones, favourites, and
    /// the few opened last.
    fn ungrouped(&self, side: Side) -> Vec<&str> {
        let loose = |path: &str| !self.listed.places(path) && self.listed.side_of(path) == side;
        let open = |path: &str| {
            let mut tabs = self.tabs.iter();
            tabs.any(|tab| tab.project.as_deref() == Some(path))
        };
        let mut recent = 0;
        let mut rest: Vec<&str> = Vec::new();
        for project in self.projects.ordered() {
            if !loose(&project.path) {
                continue;
            }
            if !project.favourite && !open(&project.path) {
                recent += 1;
                if recent > RECENT {
                    continue;
                }
            }
            rest.push(&project.path);
        }
        for path in self.tabs.iter().filter_map(|tab| tab.project.as_deref()) {
            if loose(path) && !rest.contains(&path) {
                rest.push(path);
            }
        }
        rest
    }

    /// A heading that opens and closes what is under it.
    fn fold<'a>(
        &self,
        key: String,
        name: &'a str,
        end: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let chevron = match self.heading_open(&key) {
            true => Icon::ChevronDown,
            false => Icon::ChevronRight,
        };
        let words = |words| container(text(words).size(size::META).wrapping(text::Wrapping::None));
        button(
            row![
                style::icon(chevron).size(size::META).style(style::muted),
                words(name).width(Length::Fill).clip(true),
            ]
            .extend(end)
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::L]))
        .style(style::quiet)
        .on_press(Message::Group(GroupMessage::Toggle(key)))
        .into()
    }

    /// A closed heading's end: what it holds, and a dot when a chat in it
    /// waits for the person.
    fn fold_end<'a>(&self, says: String, state: state::State) -> Element<'a, Message> {
        row![]
            .extend(super::chat::marker(state).map(style::dot))
            .push(text(says).size(size::META).style(style::muted))
            .spacing(space::S)
            .align_y(Alignment::Center)
            .into()
    }

    fn project_row(
        &self,
        icon: Icon,
        path: &str,
        counts: &HashMap<&str, usize>,
    ) -> Element<'_, Message> {
        let name = registry::name_of(path);
        let count = counts.get(name.as_str()).copied().unwrap_or(0);
        let lock = self
            .listed
            .holds(path)
            .then(|| style::icon(Icon::Lock).size(size::META).style(style::muted));
        let dot = super::chat::marker(self.project_state(path)).map(style::dot);
        let name = text(name)
            .size(size::BODY)
            .font(style::ui_medium())
            .style(style::inherit)
            .wrapping(text::Wrapping::None);
        button(
            row![
                style::icon(icon),
                container(name).width(Length::Fill).clip(true)
            ]
            .extend(dot)
            .extend(lock.map(Element::from))
            .extend((count > 0).then(|| {
                let count = text(count.to_string());
                count.size(size::META).style(style::muted).into()
            }))
            .spacing(space::L)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::L]))
        .style(style::outline_item(false))
        .on_press(Message::Project(ProjectMessage::Open(path.to_string())))
        .into()
    }

    fn group<'a>(
        &'a self,
        name: &'a str,
        projects: &[&str],
        counts: &HashMap<&str, usize>,
    ) -> Option<Element<'a, Message>> {
        if projects.is_empty() {
            return None;
        }
        let key = key_of(name);
        let open = self.heading_open(&key);
        let end = (!open).then(|| {
            let states = projects.iter().map(|path| self.project_state(path));
            let says = match projects.len() {
                1 => String::from("1 project"),
                count => format!("{count} projects"),
            };
            self.fold_end(says, state::most_urgent(states))
        });
        let rows = projects.iter().filter(|_| open);
        let rows = rows.map(|path| self.project_row(Icon::Folder, path, counts));
        Some(
            column![self.fold(key, name, end)]
                .extend(rows)
                .spacing(space::XXS)
                .into(),
        )
    }

    /// Dashboard, then the app's other pages under one heading. The page
    /// on show is listed even when the heading is closed.
    pub(super) fn app_rows(&self) -> Element<'_, Message> {
        let shown = self.pinned_of(self.tab());
        let listed =
            |pinned: &Pinned| shown == Some(*pinned) || self.on_side(side::pinned_side(*pinned));
        let pages = Pinned::ALL.into_iter().chain([Pinned::Plugins]);
        let (dashboard, pages): (Vec<Pinned>, Vec<Pinned>) = pages
            .filter(listed)
            .partition(|pinned| *pinned == Pinned::Dashboard);
        let open = self.heading_open(APP);
        let end = (!open).then(|| {
            let names: Vec<&str> = pages.iter().map(|pinned| pinned.label()).collect();
            self.fold_end(summary(&names), state::State::Idle)
        });
        let rows = pages
            .into_iter()
            .filter(|pinned| open || shown == Some(*pinned))
            .map(|pinned| match pinned {
                Pinned::Plugins => self.plugins_row(),
                pinned => self.pinned_row(pinned),
            });
        column(dashboard.into_iter().map(|pinned| self.pinned_row(pinned)))
            .push(self.fold(String::from(APP), "App", end))
            .extend(rows)
            .spacing(space::XXS)
            .into()
    }

    /// The pinned projects, the groups of this side and the Archive.
    pub(super) fn group_rows(&self) -> Element<'_, Message> {
        let side = self.side();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for entry in self.recent.iter().filter(|entry| !entry.noise()) {
            if let Some(project) = entry.project.as_deref() {
                *counts.entry(project).or_default() += 1;
            }
        }
        let mut list = column![].spacing(space::S);
        if side == Side::Chat && !self.listed.pinned.is_empty() {
            let rows = self.listed.pinned.iter();
            let rows = rows.map(|path| self.project_row(Icon::Pin, path, &counts));
            list = list.push(column(rows).spacing(space::XXS));
        }
        let groups = self.listed.groups.iter().filter(|group| group.side == side);
        for group in groups {
            let projects: Vec<&str> = group.projects.iter().map(String::as_str).collect();
            list = list.extend(self.group(&group.name, &projects, &counts));
        }
        list = list.extend(self.group(self.listed.rest, &self.ungrouped(side), &counts));
        let archived = counts.get(ARCHIVE).copied().unwrap_or(0);
        if side == Side::Chat && archived > 0 {
            list = list.push(self.archive_rows(archived));
        }
        list.into()
    }

    /// The imported chats that belong to no project, the newest of them
    /// listed while the heading is open.
    fn archive_rows(&self, count: usize) -> Element<'_, Message> {
        let says = match count {
            1 => String::from("1 chat"),
            count => format!("{count} chats"),
        };
        let end = self.fold_end(says, state::State::Idle);
        let list = column![self.fold(String::from(ARCHIVED), ARCHIVE, Some(end))];
        if !self.heading_open(ARCHIVED) {
            return list.into();
        }
        let chats = self
            .recent
            .iter()
            .filter(|entry| entry.project.as_deref() == Some(ARCHIVE) && !entry.noise());
        list.push(self.rail_row(
            Icon::Search,
            "Search the Archive",
            None,
            false,
            Message::Group(GroupMessage::SearchArchive),
        ))
        .extend(self.reveal_held(chats.clone().take(ARCHIVE_SHOWN)))
        .extend(
            chats
                .take(ARCHIVE_SHOWN)
                .map(|entry| kept_row(entry, self.prefs.show_held)),
        )
        .spacing(space::XXS)
        .into()
    }

    /// The way to see the titles a list hides, when it hides any. The
    /// choice is also in Settings, under Privacy.
    pub(super) fn reveal_held<'a>(
        &self,
        mut listed: impl Iterator<Item = &'a Entry>,
    ) -> Option<Element<'a, Message>> {
        let hides = !self.prefs.show_held && listed.any(|entry| entry.local_only);
        hides.then(|| {
            button(text("Show titles").size(size::META).style(style::inherit))
                .padding(Padding::from([space::S, space::L]))
                .style(style::quiet)
                .on_press(Message::Settings(SettingsMessage::Held(true)))
                .into()
        })
    }
}

/// A chat that is not open, by its title. A press opens it. `show` gives
/// the title of one held to this Mac.
pub(super) fn kept_row(entry: &Entry, show: bool) -> Element<'_, Message> {
    // Clipped by the row, not cut by a count of letters, so a title uses
    // the width the rail has.
    let line = container(
        text(super::rail::shown_title(entry, show))
            .size(size::LABEL)
            .style(style::inherit)
            .wrapping(text::Wrapping::None),
    )
    .width(Length::Fill)
    .clip(true);
    button(line)
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::L]))
        .style(style::outline_item(false))
        .on_press(Message::Reopen(entry.id.clone()))
        .into()
}
