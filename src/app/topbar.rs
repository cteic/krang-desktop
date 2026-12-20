//! The bar across the top. In a wide window it has the name of the place
//! that is open, that place's own tabs, and at the right end the list of
//! projects and search. In a narrow window, which has no rail, it has Home,
//! a tab for each project, search and the settings. The window's own
//! buttons sit at its start, so it is also what the window is moved by.
//! The allowance in use is in the bar along the bottom: see `usage_bar.rs`.

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, Padding, Task, window};

use crate::chat::Agent;
use crate::chat::state::{self, State};
use crate::shell::ledger::{self, Summary};
use crate::shell::projects as registry;
use crate::shell::spend::{Clock, Span, history, outside, standing};
use crate::style::{self, Icon, measure, size, space};

use super::projects::{self, ProjectMessage};
use super::shortcuts::Action;
use super::{App, Body, Message, Pinned, Tab, settings};

/// Where the window is: Home, or a project by its folder.
pub type Place = Option<String>;

#[derive(Debug, Clone)]
pub enum BarMessage {
    Home,
    Close(String),
    Hover(Option<String>),
    /// Open a panel from the right end, or close it when it is open.
    Toggle(Drawer),
    CloseDrawer,
    /// Read the usage files again.
    Look,
    Glance(Box<Glance>),
    /// Move the window, as a title bar does.
    Move,
    Zoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawer {
    Usage,
    Settings,
}

/// What the bar keeps between frames.
#[derive(Debug, Default)]
pub struct Bar {
    pub drawer: Option<Drawer>,
    /// The page Settings is on, kept while the app is open.
    pub settings: settings::Page,
    hover: Option<String>,
    /// A project asked to close while it has several tabs. The second press
    /// closes it.
    closing: Option<String>,
    pub(super) glance: Glance,
}

/// One agent in the usage panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub(super) agent: Agent,
    /// Tokens today in this app, and in the other apps on this Mac.
    pub(super) tokens: u64,
    pub(super) elsewhere: u64,
    pub(super) share: Option<standing::Share>,
    /// Every limit that came with a share, as the CLI ordered them.
    pub(super) shares: Vec<standing::Share>,
    pub(super) level: standing::Level,
    /// How long until an agent that is out may work again, when its CLI
    /// printed that.
    pub(super) back_in: Option<u64>,
    /// Its model runs on this Mac.
    pub(super) local: bool,
    pub(super) says: String,
}

/// Usage at a glance. It holds only what the CLIs reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Glance {
    pub(super) today: u64,
    pub(super) elsewhere: u64,
    /// How long agents ran today in this app, when a turn's length was kept.
    pub(super) seconds: Option<u64>,
    pub(super) lines: Vec<Line>,
}

impl Glance {
    /// Reads this app's own files and, when the person lets it, the token
    /// counts in other apps' records.
    fn read(
        dir: &std::path::Path,
        home: Option<PathBuf>,
        agents: &[Agent],
        now: u64,
        clock: Clock,
    ) -> Self {
        let outside = home.map(|home| outside::read(&home, dir, clock));
        let others = outside
            .as_ref()
            .map(|outside| outside.by_app(Span::Today, clock))
            .unwrap_or_default();
        let elsewhere = |agent: Agent| -> u64 {
            let of = others.iter().filter(|used| used.app.agent() == agent);
            of.map(outside::Used::fresh).sum()
        };
        let entries = ledger::read(dir);
        let today: Vec<ledger::Entry> = entries
            .into_iter()
            .filter(|entry| clock.day(entry.at) == clock.today())
            .collect();
        let used = Summary::of(&today, ledger::Window::All, now);
        let (mut readings, hits) = (history::read(dir), history::read_hits(dir));
        // Codex writes its allowance in its records and nowhere else. It is
        // kept with the others, so a chat and the planner see it too.
        if let Some(limits) = outside.and_then(|outside| outside.limits)
            && history::latest(&readings, limits.agent).is_none_or(|kept| kept.at < limits.at)
        {
            if let Err(error) = history::append(dir, &limits) {
                eprintln!("krang-desktop: could not keep the Codex allowance: {error}");
            }
            readings.push(limits);
        }
        let mut lines: Vec<Line> = agents
            .iter()
            .map(|agent| {
                let local = matches!(agent, Agent::Qwen | Agent::Local);
                let standing = standing::of(*agent, &readings, &hits, now, local);
                let back = standing::out_until(*agent, &readings, &hits, now);
                Line {
                    agent: *agent,
                    tokens: used
                        .rows
                        .iter()
                        .find(|row| row.agent == *agent)
                        .map_or(0, ledger::Row::tokens),
                    elsewhere: elsewhere(*agent),
                    share: standing::share(*agent, &readings, now),
                    shares: standing::shares(*agent, &readings, now),
                    level: standing.level,
                    back_in: back.map(|back| back.saturating_sub(now)),
                    local,
                    says: standing.text,
                }
            })
            .collect();
        // Those with a figure first, the tightest at the top.
        let tight = |line: &Line| line.share.as_ref().map_or(-1.0, |share| share.used);
        lines.sort_by(|a, b| tight(b).total_cmp(&tight(a)));
        let lengths: Vec<u64> = today.iter().filter_map(|entry| entry.seconds).collect();
        Self {
            today: used.tokens(),
            elsewhere: others.iter().map(outside::Used::fresh).sum(),
            seconds: (!lengths.is_empty()).then(|| lengths.iter().sum()),
            lines,
        }
    }
}

/// A count in a few characters: 940, 12.6k, 3.1M.
pub(super) fn short(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{:.1}k", count as f64 / 1e3),
        _ => format!("{:.1}M", count as f64 / 1e6),
    }
}

pub(super) fn tone(level: standing::Level) -> style::Tone {
    match level {
        standing::Level::Out => style::Tone::Bad,
        standing::Level::Near => style::Tone::Wait,
        standing::Level::Clear | standing::Level::Unknown => style::Tone::Accent,
    }
}

/// A button of the bar, its content centred on the bar's line.
fn bar_button<'a>(content: impl Into<Element<'a, Message>>) -> button::Button<'a, Message> {
    button(container(content).center_y(Length::Fill))
        .height(measure::BAR_CONTROL)
        .padding(Padding::from([space::NONE, space::L]))
}

/// How wide a project's tab may be, so every tab fits a bar this wide.
fn tab_width(window: f32, tabs: usize) -> f32 {
    let room = window - measure::TRAFFIC_LIGHTS - measure::BAR_END;
    (room / tabs.max(1) as f32 - space::XS).clamp(measure::BAR_CONTROL * 1.5, measure::PROJECT_TAB)
}

impl App {
    pub(super) fn place(&self) -> Option<&str> {
        self.tab().project.as_deref()
    }

    /// The projects of both sides that may have a tab in the bar: those
    /// with something open, and the favourites.
    pub(super) fn projects_shown(&self) -> Vec<String> {
        let of: Vec<Option<&str>> = self.tabs.iter().map(|tab| tab.project.as_deref()).collect();
        projects::groups(&self.projects, &of)
            .into_iter()
            .filter_map(|group| {
                let path = group.project?;
                let kept = self.projects.get(path).is_some_and(|known| known.favourite);
                (kept || !group.tabs.is_empty()).then(|| path.to_string())
            })
            .collect()
    }

    /// Notes the pane shown at a place, so going back there shows it again.
    pub(super) fn note_place(&mut self) {
        let tab = self.tab();
        let Some(pane) = tab.grid.iter().map(|(_, id)| *id).next() else {
            return;
        };
        let place = tab.project.clone();
        if place.is_none() {
            self.side_homes.insert(self.prefs.side, pane);
        }
        self.last_shown.insert(place, pane);
        self.follow_project();
        let place = self.place().map(String::from);
        self.side_places.insert(self.side(), place);
    }

    /// The tab last shown at a place, or its first.
    pub(super) fn tab_at(&self, place: Option<&str>) -> Option<usize> {
        let here = |tab: &Tab| tab.project.as_deref() == place;
        let last = self.last_shown.get(&place.map(String::from));
        let holds = |tab: &Tab| last.is_some_and(|last| tab.grid.iter().any(|(_, id)| id == last));
        self.tabs
            .iter()
            .position(|tab| here(tab) && holds(tab))
            .or_else(|| self.tabs.iter().position(here))
    }

    /// Home, on the side that is on show.
    pub(super) fn go_home(&mut self) -> Task<Message> {
        match self.home_tab(self.side()).or_else(|| self.tab_at(None)) {
            Some(index) => {
                self.active = index;
                self.show_tab()
            }
            None => self.show_pinned(Pinned::Dashboard),
        }
    }

    /// The `index`th tab of the top bar: Home, then this side's projects.
    pub(super) fn go_to_place(&mut self, index: usize) -> Task<Message> {
        if index == 0 {
            return self.go_home();
        }
        match self.bar_projects().get(index - 1).cloned() {
            Some(path) => self.open_project(&path),
            None => Task::none(),
        }
    }

    /// Reads the usage files off the window's thread.
    pub(super) fn read_glance(&self) -> Task<Message> {
        let Some(dir): Option<PathBuf> = self.state_dir.clone() else {
            return Task::none();
        };
        let agents = self.available.clone();
        let home = std::env::home_dir().filter(|_| self.prefs.outside_usage);
        let (now, clock) = (super::usage::now(), super::usage::clock());
        Task::perform(
            async move { Box::new(Glance::read(&dir, home, &agents, now, clock)) },
            |glance| Message::Bar(BarMessage::Glance(glance)),
        )
    }

    pub(super) fn bar_update(&mut self, message: BarMessage) -> Task<Message> {
        match message {
            BarMessage::Home => return self.go_home(),
            BarMessage::Hover(path) => {
                if path.is_none() {
                    self.bar.closing = None;
                }
                self.bar.hover = path;
            }
            BarMessage::Toggle(drawer) => {
                let open = self.bar.drawer != Some(drawer);
                self.bar.drawer = open.then_some(drawer);
                self.reread_choices();
                self.sync_web();
                if open && drawer == Drawer::Usage {
                    return self.read_glance();
                }
            }
            BarMessage::CloseDrawer => {
                self.bar.drawer = None;
                self.sync_web();
            }
            BarMessage::Look => {
                self.reread_choices();
                return self.read_glance();
            }
            BarMessage::Glance(glance) => self.bar.glance = *glance,
            BarMessage::Close(path) => return self.close_project(path),
            BarMessage::Move => {
                return self.window.map_or_else(Task::none, window::drag);
            }
            BarMessage::Zoom => {
                return self.window.map_or_else(Task::none, window::toggle_maximize);
            }
        }
        Task::none()
    }

    /// Closes every tab of a project. One with a chat at work stays, and
    /// one with several tabs asks for a second press.
    fn close_project(&mut self, path: String) -> Task<Message> {
        let here = |tab: &Tab| tab.project.as_deref() == Some(path.as_str());
        let name = registry::name_of(&path);
        let tabs = self.tabs.iter().filter(|tab| here(tab));
        let working = tabs.flat_map(|tab| tab.grid.iter()).any(|(_, id)| {
            matches!(self.panes.get(id).map(|pane| &pane.body), Some(Body::Chat(chat)) if matches!(chat.state(), State::Running | State::NeedsInput))
        });
        if working {
            return self.say(format!(
                "A chat in {name} is working or waiting for you. Stop it first, then close {name}."
            ));
        }
        let count = self.tabs.iter().filter(|tab| here(tab)).count();
        if count > 1 && self.bar.closing.as_deref() != Some(path.as_str()) {
            self.bar.closing = Some(path);
            return self.say(format!("Press again to close {name} and its {count} tabs."));
        }
        self.bar.closing = None;
        if self
            .projects
            .get(&path)
            .is_some_and(|known| known.favourite)
        {
            self.projects.toggle_favourite(&path);
            self.save_projects();
        }
        let mut tasks = Vec::new();
        if self.place() == Some(path.as_str()) {
            tasks.push(self.go_home());
        }
        while let Some(index) = self.tabs.iter().position(here) {
            tasks.push(self.close_tab(index));
        }
        Task::batch(tasks)
    }

    fn project_tab(&self, path: String, width: f32) -> Element<'_, Message> {
        let shown = self.place() == Some(path.as_str());
        let urgent = state::most_urgent(
            self.tabs
                .iter()
                .filter(|tab| !shown && tab.project.as_deref() == Some(path.as_str()))
                .flat_map(|tab| tab.grid.iter())
                .filter_map(|(_, id)| self.pane_state(*id)),
        );
        let name = text(registry::name_of(&path))
            .size(size::BODY)
            .font(style::ui_medium())
            .style(style::inherit)
            .wrapping(text::Wrapping::None);
        let over = shown || self.bar.hover.as_deref() == Some(path.as_str());
        let end: Option<Element<'_, Message>> = match super::chat::marker(urgent) {
            _ if over => Some(
                button(
                    container(style::close_mark())
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                )
                .width(measure::CONTROL)
                .height(measure::CONTROL)
                .padding(space::NONE)
                .style(style::quiet)
                .on_press(Message::Bar(BarMessage::Close(path.clone())))
                .into(),
            ),
            Some(marker) => Some(
                container(style::dot(marker))
                    .center_x(measure::CONTROL)
                    .into(),
            ),
            None => Some(Space::new().width(measure::CONTROL).into()),
        };
        let tab = bar_button(
            row![
                container(name)
                    .clip(true)
                    .max_width(width - measure::CONTROL - space::XL)
            ]
            .extend(end)
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([space::NONE, space::S]).left(space::L))
        .style(style::project_tab(shown))
        .on_press(Message::Project(ProjectMessage::Open(path.clone())));
        mouse_area(tab)
            .on_enter(Message::Bar(BarMessage::Hover(Some(path))))
            .on_exit(Message::Bar(BarMessage::Hover(None)))
            .into()
    }

    /// The tabs of the place that is open, by their place in the window.
    /// At Home the switch filters them, and the tab on show is always
    /// listed. The app's own pages are in the strip and are left out.
    pub(super) fn place_tabs(&self) -> Vec<usize> {
        let place = self.place();
        (0..self.tabs.len())
            .filter(|index| {
                let tab = &self.tabs[*index];
                tab.project.as_deref() == place
                    && self.pinned_of(tab).is_none()
                    && (*index == self.active || self.on_side(self.tab_side(tab)))
            })
            .collect()
    }

    /// The name of the place that is open. A project has the star that
    /// keeps it listed, and the mark that closes it with all its tabs.
    fn place_head(&self) -> Element<'_, Message> {
        let name = |name: String| {
            text(name)
                .size(size::BODY)
                .font(style::ui_strong())
                .wrapping(text::Wrapping::None)
        };
        let Some(path) = self.place() else {
            return container(name(String::from("Home"))).clip(true).into();
        };
        let small = |content: iced::widget::Text<'static>| {
            button(
                container(content)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(measure::CONTROL)
            .height(measure::CONTROL)
            .padding(space::NONE)
        };
        let favourite = self.projects.get(path).is_some_and(|known| known.favourite);
        let star = small(style::icon(Icon::Star))
            .style(style::star(favourite))
            .on_press(Message::Project(ProjectMessage::Favourite(
                path.to_string(),
            )));
        let says = match favourite {
            true => "Stop keeping this project listed",
            false => "Keep this project listed",
        };
        let close = small(style::close_mark())
            .style(style::quiet)
            .on_press(Message::Bar(BarMessage::Close(path.to_string())));
        row![
            container(name(registry::name_of(path)))
                .width(Length::Fill)
                .clip(true),
            style::hint(star, says, None),
            style::hint(close, "Close this project and its tabs", None),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        .into()
    }

    /// The bar of a wide window: the place's name over the rail, then the
    /// place's own tabs. The rail is where another place is chosen.
    fn place_bar(&self) -> Element<'_, Message> {
        let control = |icon: Icon, message: Message| {
            button(
                container(style::icon(icon))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(measure::BAR_CONTROL)
            .height(measure::BAR_CONTROL)
            .padding(space::NONE)
            .style(style::project_tab(false))
            .on_press(message)
        };
        let lights = match cfg!(target_os = "macos") {
            true => measure::TRAFFIC_LIGHTS,
            false => space::L,
        };
        // The tabs start where the panes do.
        let over_rail = measure::STRIP + self.prefs.rail + measure::RAIL_GRIP - lights - space::L;
        let mut tabs = row![].spacing(space::XS).align_y(Alignment::Center);
        for index in self.place_tabs() {
            let tab = container(self.tab_button(index, &self.tabs[index]))
                .padding(Padding::default().right(space::XS))
                .style(style::place_tab(index == self.active));
            tabs = tabs.push(tab);
        }
        let tabs = iced::widget::scrollable(tabs)
            .direction(style::scroll_direction_across())
            .style(style::scrollbar);
        let end = row![
            style::hint(
                control(Icon::Folder, Message::Shortcut(Action::Projects)),
                "Open a project",
                Some("Cmd+Shift+O"),
            ),
            style::hint(
                control(Icon::Search, Message::Shortcut(Action::Palette)),
                "Search and commands",
                Some("Cmd+K"),
            ),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        let bar = row![
            container(self.place_head())
                .width(over_rail.max(measure::BAR_CONTROL * 3.0))
                .padding(Padding::default().right(space::M)),
            tabs,
            style::hint(
                control(Icon::Add, Message::Shortcut(Action::NewChat)),
                "New chat",
                Some("Cmd+N"),
            ),
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_press(Message::Bar(BarMessage::Move))
                .on_double_click(Message::Bar(BarMessage::Zoom)),
            end,
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        container(bar)
            .height(measure::BAR)
            .padding(Padding::from([space::NONE, space::L]).left(lights))
            .into()
    }

    /// The bar. Its empty part moves the window, and a double click on it
    /// zooms the window, as on any Mac title bar.
    pub(super) fn top_bar(&self) -> Element<'_, Message> {
        if self.width >= measure::NARROW {
            return self.place_bar();
        }
        let shown = self.bar_projects();
        let width = tab_width(self.width, shown.len() + 1);
        let home = bar_button(
            row![
                style::icon(Icon::Home),
                text("Home")
                    .size(size::BODY)
                    .font(style::ui_medium())
                    .style(style::inherit)
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .style(style::project_tab(self.place().is_none()))
        .on_press(Message::Bar(BarMessage::Home));
        let control = |icon: Icon, on: bool, message: Message| {
            button(
                container(style::icon(icon))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(measure::BAR_CONTROL)
            .height(measure::BAR_CONTROL)
            .padding(space::NONE)
            .style(style::project_tab(on))
            .on_press(message)
        };
        let mut tabs = row![home].spacing(space::XS).align_y(Alignment::Center);
        for path in shown {
            tabs = tabs.push(self.project_tab(path, width));
        }
        let tabs = tabs
            .push(style::hint(
                control(Icon::Add, false, Message::Shortcut(Action::Projects)),
                "Open a project",
                Some("Cmd+Shift+O"),
            ))
            .push(
                mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Bar(BarMessage::Move))
                    .on_double_click(Message::Bar(BarMessage::Zoom)),
            );
        let open = |drawer| Message::Bar(BarMessage::Toggle(drawer));
        let end = row![
            style::hint(
                control(Icon::Search, false, Message::Shortcut(Action::Palette)),
                "Search and commands",
                Some("Cmd+K"),
            ),
            style::hint(
                control(
                    Icon::Settings,
                    self.bar.drawer == Some(Drawer::Settings),
                    open(Drawer::Settings),
                ),
                "Themes and settings",
                Some("Cmd+,"),
            ),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        let lights = match cfg!(target_os = "macos") {
            true => measure::TRAFFIC_LIGHTS,
            false => space::L,
        };
        container(
            row![container(tabs).width(Length::Fill), end]
                .spacing(space::L)
                .align_y(Alignment::Center),
        )
        .height(measure::BAR)
        .padding(Padding::from([space::NONE, space::L]).left(lights))
        .into()
    }

    /// The panel that is open at the right, if one is.
    pub(super) fn drawer(&self) -> Option<Element<'_, Message>> {
        let drawer = self.bar.drawer?;
        let (name, body) = match drawer {
            Drawer::Usage => ("Usage", usage_panel(&self.bar.glance)),
            Drawer::Settings => (
                "Settings",
                settings::view(
                    &self.prefs,
                    self.mode,
                    self.bar.settings,
                    self.settings_facts(),
                ),
            ),
        };
        let head = row![
            text(name)
                .size(size::HEADING)
                .font(style::ui_strong())
                .width(Length::Fill),
            button(
                container(style::close_mark())
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
            )
            .width(measure::CONTROL)
            .height(measure::CONTROL)
            .padding(space::NONE)
            .style(style::quiet)
            .on_press(Message::Bar(BarMessage::CloseDrawer)),
        ]
        .align_y(Alignment::Center);
        let panel = container(column![head, body].spacing(space::XL))
            .width(measure::DRAWER)
            .height(Length::Fill)
            .padding(space::XL)
            .style(style::well(true));
        Some(
            container(panel)
                .padding(Padding::default().right(space::L).bottom(space::XS))
                .into(),
        )
    }
}

fn usage_panel(glance: &Glance) -> Element<'_, Message> {
    let split = format!(
        "Today: {} in this app, {} in other apps",
        short(glance.today),
        short(glance.elsewhere)
    );
    let total = column![
        row![
            text(short(glance.today + glance.elsewhere))
                .size(size::FIGURE)
                .font(style::ui_strong()),
            text("tokens").size(size::HEADING).style(style::muted),
        ]
        .spacing(space::S)
        .align_y(Alignment::End),
        text(split).size(size::META).style(style::muted),
    ]
    .spacing(space::XS);
    // An agent with no share and nothing used today is only named.
    let (told, silent): (Vec<&Line>, Vec<&Line>) = glance
        .lines
        .iter()
        .partition(|line| line.share.is_some() || line.tokens + line.elsewhere > 0);
    let silent = (!silent.is_empty()).then(|| {
        let names: Vec<&str> = silent.iter().map(|line| line.agent.label()).collect();
        text(format!("Nothing today: {}.", names.join(", ")))
            .size(size::META)
            .style(style::muted)
            .into()
    });
    let lines = told.into_iter().map(|line| {
        let tokens = match line.tokens + line.elsewhere {
            0 => String::new(),
            tokens => format!("{} today", short(tokens)),
        };
        let head = row![
            text(line.agent.label())
                .size(size::BODY)
                .font(style::ui_medium())
                .width(Length::Fill),
            text(tokens).size(size::META).style(style::muted),
        ]
        .align_y(Alignment::Center);
        let body: Element<'_, Message> = match &line.share {
            Some(share) => {
                let resets = share.resets_in.map_or_else(String::new, |left| {
                    format!(" · resets in {}", standing::span(left))
                });
                let says = format!("{:.0}% used · {}{resets}", share.used * 100.0, share.window);
                let age = format!("Read {} ago", standing::span(share.age));
                column![
                    style::gauge(share.used as f32, tone(share.level)),
                    text(says).size(size::META).style(style::muted),
                    text(age).size(size::META).style(style::muted),
                ]
                .spacing(space::S)
                .into()
            }
            None => text(line.says.as_str())
                .size(size::META)
                .style(style::muted)
                .into(),
        };
        column![head, body].spacing(space::S).into()
    });
    let more = button(
        row![
            text("All usage and costs")
                .size(size::BODY)
                .font(style::ui_medium())
                .style(style::inherit)
                .width(Length::Fill),
            style::icon(Icon::ChevronRight),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([space::M, space::L]))
    .style(style::secondary)
    .on_press(Message::Pinned(Pinned::Usage));
    let page = column![total]
        .push(column(lines).spacing(space::XXL))
        .extend(silent)
        .push(more)
        .spacing(space::XXL);
    iced::widget::scrollable(page)
        .direction(style::scroll_lane())
        .style(style::scrollbar)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_narrow_to_fit_and_stop_at_a_size_that_can_be_pressed() {
        assert_eq!(tab_width(1600.0, 2), measure::PROJECT_TAB);
        assert!(tab_width(1000.0, 8) < 100.0);
        assert!(tab_width(1000.0, 80) >= measure::BAR_CONTROL);
    }
}
