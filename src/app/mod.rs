//! The window: tabs of tiling panes, the command palette, and the routing
//! of every message to the pane it is for.

mod alerts;
#[cfg(test)]
mod alerts_tests;
mod billing;
mod breaks;
mod calendar;
mod chat;
mod compare;
#[cfg(test)]
mod compare_tests;
mod dashboard;
mod documents;
mod editor;
mod feed;
mod files;
mod graph;
mod groups;
#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod imported_tests;
#[cfg(test)]
mod keeping_tests;
mod palette;
#[cfg(test)]
mod places_tests;
mod plugins;
mod preview;
mod probe;
mod projects;
mod rail;
mod reviews;
mod running;
mod scroll;
mod search;
mod search_scene;
mod search_view;
pub mod selftest;
mod sessions;
mod settings;
mod shortcuts;
mod side;
#[cfg(test)]
mod side_tests;
mod terminal;
mod tool;
mod topbar;
mod tour;
mod usage;
mod web;
mod work;
mod worklog;
mod worktrees;
#[cfg(test)]
mod worktrees_tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::event::Event as TermSignal;
use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, stack, text, text_input,
};
use iced::{Element, Length, Padding, Size, Subscription, Task, Theme, keyboard, window};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::chat::handoff;
use crate::chat::leftover;
use crate::chat::note;
use crate::chat::runner::RunEvent;
use crate::chat::state;
use crate::files::kind::{Kind, Opens};
use crate::kd::protocol::{self as kd, Response};
use crate::shell::layout::{
    self, Axis, EditorMode, PaneKind, PaneSpec, TabSpec, Tree, WORKSPACE_VERSION, Workspace,
};
use crate::shell::prefs::{Look, Prefs};
use crate::shell::projects::{self as registry, Projects};
use crate::shell::saver::Saver;
use crate::shell::{history, import, ledger, notify, paths, store, tabs, worktree};
use crate::style::{self, Icon, Mode, measure, size, space};
use crate::term::events::{self, TermEvent};
use crate::term::palette::Scheme;
use crate::term::session::GridSize;
use crate::term::view::{Input, cell_size};
use crate::vault::index::Index;
use crate::web::host::{self, ParentWindow, WebEvent, WebHost};

use chat::{ChatMessage, ChatPane};
use dashboard::{DashboardMessage, DashboardPane};
use editor::{EditorMessage, EditorPane};
use feed::Feed;
use files::{Effect, FilesMessage, FilesPane, Nav};
use palette::{Command, NewPane, Palette};
use preview::{PreviewMessage, PreviewPane};
use projects::{ProjectMessage, Switcher};
use reviews::{ReviewsMessage, ReviewsPane};
use shortcuts::Action;
use terminal::TerminalPane;
use tool::{Tool, ToolCall};
use web::{WebMessage, WebPane};
use work::{WorkMessage, WorkPane};

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub layouts: Vec<PathBuf>,
    /// Start empty instead of restoring the saved workspace.
    pub fresh: bool,
    pub selftest: Option<selftest::Plan>,
    /// Where the state is kept. None is `store::state_dir`.
    pub state_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowReady(window::Id, Option<ParentWindow>),
    CloseRequested(window::Id),
    /// macOS is ending the process: Cmd+Q, the Dock, a logout. Nothing
    /// runs after this message.
    Quit,
    Shortcut(Action),
    Term(TermEvent),
    Terminal(u64, Input),
    RestartTerminal(u64),
    Run(RunEvent),
    Chat(u64, ChatMessage),
    WebEvent(WebEvent),
    Web(u64, WebMessage),
    WebPump,
    Editor(u64, EditorMessage),
    Files(u64, FilesMessage),
    Work(u64, WorkMessage),
    Graph(u64, graph::GraphMessage),
    Reviews(u64, ReviewsMessage),
    Preview(u64, PreviewMessage),
    /// Go to the project's preview pane, or open one beside the pane in use.
    ShowPreview,
    /// Open an iOS and an Android preview side by side.
    PreviewBoth,
    PreviewBothFound(crate::preview::tools::Tools),
    /// Open a conversation from the chat history, by its name there.
    Reopen(String),
    /// The panel that searches the chat history.
    Search(search::SearchMessage),
    /// The window came to the front, or left it.
    WindowFocus(bool),
    /// Show one of the tabs that are always on offer.
    Pinned(Pinned),
    /// The switch at the top of the rail: Chat or Code.
    Side(side::Side),
    Usage(u64, usage::UsageMessage),
    Plugins(u64, plugins::PluginsMessage),
    Compare(u64, compare::CompareMessage),
    Worktrees(u64, worktrees::WorktreesMessage),
    /// Show the worktrees of the project a pane is in, or of the one on show.
    ShowWorktrees(Option<u64>),
    Worklog(u64, worklog::WorklogMessage),
    Calendar(u64, calendar::CalendarMessage),
    /// Time passed, for a worklog's running timer.
    WorklogTick,
    /// The work timer's clock, and the cover over the window in a break.
    Break(breaks::BreakMessage),
    Dashboard(u64, DashboardMessage),
    /// From the sessions list, or a shortcut that acts on it.
    Sessions(sessions::SessionsMessage),
    /// A key that moves through a list, for the pane that has the keyboard.
    Nav(Nav),
    /// A request from `kd` in a terminal pane.
    Tool(ToolCall),
    /// Allow once or Deny, for a command `kd` wants to run.
    RunAnswer(running::RunAnswer),
    VaultOpened(PathBuf, std::sync::Arc<std::sync::Mutex<Option<Index>>>),
    /// A status line control: the action runs on that pane, focused first.
    PaneAction(u64, Action),
    /// The system went light or dark.
    SystemTheme(iced::theme::Mode),
    Resized(Size),
    PaneClicked(pane_grid::Pane),
    PaneResized(pane_grid::ResizeEvent),
    PaneDragged(pane_grid::DragEvent),
    ClosePane(u64),
    SelectTab(usize),
    CloseTab(usize),
    /// The pointer went down on a tab: it is shown, and held for a drag.
    TabPressed(usize),
    TabEntered(usize),
    TabExited(usize),
    TabReleased,
    RenameTab(usize),
    RenameDraft(String),
    RenameDone,
    NoticeExpired(u64),
    PaletteQuery(String),
    PaletteRun(Option<Command>),
    Project(ProjectMessage),
    /// The rail's edge.
    Rail(rail::RailMessage),
    Group(groups::GroupMessage),
    Bar(topbar::BarMessage),
    Settings(settings::SettingsMessage),
    /// An import of past chats ended: what it did, or why it did not.
    Imported(Result<String, String>),
    Billing(billing::BillingMessage),
    /// Show the documents of the tab's project.
    Documents,
    /// Up or down in whichever list is open: the palette or the quick switcher.
    Step(i32),
    Frame(Instant),
    SelfTest(selftest::Step),
}

enum Body {
    Terminal(TerminalPane),
    Editor(Box<EditorPane>),
    Web(WebPane),
    Chat(ChatPane),
    Files(FilesPane),
    Usage(usage::UsagePane),
    Worklog(Box<worklog::WorklogPane>),
    Calendar(Box<calendar::CalendarPane>),
    Work(WorkPane),
    Dashboard(Box<DashboardPane>),
    Reviews(Box<ReviewsPane>),
    Preview(Box<PreviewPane>),
    Plugins(Box<plugins::PluginsPane>),
    Compare(Box<compare::ComparePane>),
    Worktrees(Box<worktrees::WorktreesPane>),
    Graph(Box<graph::GraphPane>),
}

struct Pane {
    title: Option<String>,
    body: Body,
}

struct Tab {
    title: String,
    /// The person named the tab, so it no longer shows its pane's title.
    named: bool,
    grid: pane_grid::State<u64>,
    focus: Option<pane_grid::Pane>,
    /// The folder of the project the tab belongs to, when it has one.
    project: Option<String>,
}

pub struct App {
    window: Option<window::Id>,
    tabs: Vec<Tab>,
    active: usize,
    panes: HashMap<u64, Pane>,
    next_id: u64,
    term_sender: events::Sender,
    run_sender: UnboundedSender<RunEvent>,
    term_feed: Feed<TermEvent>,
    run_feed: Feed<RunEvent>,
    web_feed: Feed<WebEvent>,
    tool_feed: Feed<ToolCall>,
    /// Commands `kd` wants to run, until the person answers.
    commands: running::Commands,
    /// The project on show, and whether it is an Expo or React Native one.
    native: Option<(String, bool)>,
    /// The `kd` socket, when it could be opened.
    tool: Option<Tool>,
    web: WebHost,
    vaults: HashMap<PathBuf, Option<Index>>,
    palette: Option<Palette>,
    /// The agents whose programs are on this machine, found at start.
    available: Vec<crate::chat::Agent>,
    /// The projects the person has opened, and the list that opens one.
    projects: Projects,
    switcher: Option<Switcher>,
    /// The panel that searches the chat history, while it is open.
    search: Option<search::Search>,
    /// The chat history, newest first, read again after each save.
    recent: Vec<history::Entry>,
    /// Whether the window is in front, which decides if a turn's end is
    /// worth a notification.
    window_focused: bool,
    /// Every open chat with its state, for the dashboard.
    live: sessions::Board,
    /// The note the person is writing in the sessions list, and for which chat.
    note_draft: Option<(u64, String)>,
    /// What the alerts remember between updates.
    alerts: alerts::Watch,
    persist: bool,
    saver: Option<Saver>,
    /// The agents that run, as the state folder has them.
    running: Vec<leftover::Agent>,
    /// The device hubs that preview panes run, for the same reason.
    hubs: Vec<leftover::Agent>,
    state_dir: Option<PathBuf>,
    default_vault: PathBuf,
    selftest: Option<selftest::SelfTest>,
    /// Light or dark, fixed by `KRANG_THEME` or else following the system.
    mode: Mode,
    theme_setting: Option<Mode>,
    theme: Theme,
    /// What the person chose in the app, as it is kept.
    prefs: Prefs,
    billing: billing::Panel,
    rail_state: rail::Rail,
    bar: topbar::Bar,
    /// The pane last shown at each place of the top bar.
    last_shown: HashMap<topbar::Place, u64>,
    /// The place each side of the switch was left at, and the pane each
    /// side last showed at Home.
    side_places: HashMap<side::Side, topbar::Place>,
    side_homes: HashMap<side::Side, u64>,
    /// The window's width, which decides where the tabs go.
    width: f32,
    /// The tab whose name is being typed, and the name so far.
    renaming: Option<(usize, String)>,
    /// The tab the pointer holds, which follows the pointer over the others.
    tab_drag: Option<usize>,
    tab_hover: Option<usize>,
    /// A line that says what a command just did, and which one it is.
    notice: Option<(u64, String)>,
    notices: u64,
    /// What the last import of past chats did, and whether one is going.
    import_said: Option<String>,
    /// The projects Home's rail lists, and the folders held to this Mac.
    listed: crate::shell::rail::Rail,
    importing: bool,
    /// The work timer, and the break it may be on.
    breaks: breaks::Breaks,
}

const PALETTE_INPUT: &str = "palette-input";
const RENAME_INPUT: &str = "tab-name-input";
/// How many closed conversations the rail lists.
const RECENT_CHATS: usize = 8;
const PROJECT_INPUT: &str = "project-input";
/// The longest quitting may take.
const SHUT_WITHIN: Duration = Duration::from_secs(2);
/// How long a notice stays up.
const NOTICE_FOR: std::time::Duration = std::time::Duration::from_secs(6);
const NOWHERE: &str = "no-widget";

/// The window's size at start: `KRANG_WINDOW_SIZE`, written `1280x800`, or
/// the default.
fn window_size() -> (f32, f32) {
    style::window_size(std::env::var("KRANG_WINDOW_SIZE").ok().as_deref())
        .unwrap_or(style::DEFAULT_WINDOW)
}

/// A window with no title bar of its own: the app's top bar runs to the
/// top edge, with the window's buttons over its start.
fn window_settings() -> window::Settings {
    let (width, height) = window_size();
    window::Settings {
        size: iced::Size::new(width, height),
        min_size: Some(style::LEAST_WINDOW),
        #[cfg(target_os = "macos")]
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        },
        ..window::Settings::default()
    }
}

pub fn run(options: Options) -> iced::Result {
    iced_winit::set_exit_message(Message::Quit);
    iced::application(move || App::boot(options.clone()), App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(|app: &App| app.theme.clone())
        .style(|_: &App, theme: &Theme| {
            let tokens = style::tokens(theme);
            iced::theme::Style {
                background_color: tokens.bg,
                text_color: tokens.ink,
            }
        })
        .default_font(style::ui())
        .scale_factor(|app: &App| match std::env::var("KRANG_SCALE") {
            Ok(set) => style::scale(Some(&set)),
            Err(_) => app.prefs.scale,
        })
        .settings(iced::Settings {
            default_text_size: style::default_text_size(),
            ..iced::Settings::default()
        })
        .exit_on_close_request(false)
        .window(window_settings())
        .run()
}

fn default_size() -> GridSize {
    let cell = cell_size(terminal::FONT_SIZE);
    GridSize {
        columns: 80,
        lines: 24,
        cell_width: cell.width.round() as u16,
        cell_height: cell.height.round() as u16,
    }
}

fn axis(axis: Axis) -> pane_grid::Axis {
    match axis {
        Axis::Vertical => pane_grid::Axis::Vertical,
        Axis::Horizontal => pane_grid::Axis::Horizontal,
    }
}

/// Light or dark when something fixes it: `KRANG_THEME`, or else the
/// person's choice. None follows the system.
fn settled_mode(prefs: &Prefs) -> Option<Mode> {
    Mode::from_env().or(match prefs.look {
        Look::System => None,
        Look::Dark => Some(Mode::Dark),
        Look::Light => Some(Mode::Light),
    })
}

impl App {
    fn boot(options: Options) -> (Self, Task<Message>) {
        let (term_sender, term_receiver) = events::queue();
        let (run_sender, run_receiver) = unbounded_channel();
        let (web_sender, web_receiver) = unbounded_channel();
        let (tool_sender, tool_receiver) = unbounded_channel();
        let state_dir = options.state_dir.or_else(store::state_dir);
        let tool = match Tool::start(state_dir.as_deref(), tool_sender) {
            Ok(tool) => Some(tool),
            Err(error) => {
                eprintln!("krang-desktop: kd is off, the socket could not open: {error}");
                None
            }
        };
        let mut persist = options.layouts.is_empty();
        let saved = state_dir
            .as_deref()
            .filter(|_| persist)
            .and_then(store::load);
        // Before anything is read or saved in their place.
        let aside = state_dir
            .as_deref()
            .filter(|_| persist)
            .map(|dir| store::set_aside_unreadable(dir, saved.is_some()));
        let aside = match aside {
            Some(Ok(told)) => told.join(" "),
            Some(Err(problem)) => {
                persist = false;
                problem
            }
            None => String::new(),
        };
        // Before a chat can be resumed beside an agent still on its session.
        let left = state_dir.as_deref().map_or(0, leftover::end);
        // Returns at once: each hub gets its minute to end on its own.
        let hubs = state_dir
            .as_deref()
            .map_or(0, crate::preview::hub::stop::end_left);
        let aside = match hubs {
            0 => aside,
            _ => format!(
                "Device hubs a run that did not quit left are being stopped: {hubs}. {aside}"
            ),
        };
        let aside = match left {
            0 => aside,
            _ => format!(
                "Krang Desktop ended without quitting, and agents it had started still ran. Stopped now: {left}. {aside}"
            ),
        };
        let home = dirs::home_dir();
        let started_in = std::env::current_dir().ok();
        // Opened from the Dock, the app starts in `/`. Panes start at home.
        if started_in
            .as_deref()
            .is_some_and(|dir| dir.parent().is_none())
            && let Some(home) = &home
        {
            let _ = std::env::set_current_dir(home);
        }
        let obsidian_list = dirs::config_dir()
            .and_then(|dir| std::fs::read_to_string(dir.join("obsidian/obsidian.json")).ok());
        let default_vault = crate::vault::default_root(
            std::env::var_os("KRANG_VAULT").map(PathBuf::from),
            started_in,
            home.as_deref(),
            obsidian_list.as_deref(),
        );
        let prefs = state_dir
            .as_deref()
            .filter(|_| persist)
            .map(Prefs::load)
            .unwrap_or_default();
        style::set_paint(prefs.paint);
        let theme_setting = settled_mode(&prefs);
        let mut app = Self {
            window: None,
            tabs: Vec::new(),
            active: 0,
            panes: HashMap::new(),
            next_id: 1,
            term_sender,
            run_sender,
            term_feed: Feed::new("terminals", term_receiver),
            run_feed: Feed::new("runs", run_receiver),
            web_feed: Feed::new("web", web_receiver),
            tool_feed: Feed::new("kd", tool_receiver),
            commands: running::Commands::default(),
            native: None,
            tool,
            web: WebHost::new(web_sender),
            vaults: HashMap::new(),
            palette: None,
            available: crate::chat::harness::available(),
            projects: state_dir
                .as_deref()
                .filter(|_| persist)
                .map(Projects::load)
                .unwrap_or_default(),
            switcher: None,
            search: None,
            window_focused: true,
            live: sessions::Board::default(),
            note_draft: None,
            alerts: alerts::Watch::default(),
            recent: state_dir.as_deref().map(history::list).unwrap_or_default(),
            breaks: breaks::Breaks::open(state_dir.clone(), worklog::zone(), None),
            persist,
            running: Vec::new(),
            hubs: Vec::new(),
            saver: state_dir.clone().and_then(Saver::new),
            state_dir,
            default_vault,
            selftest: options.selftest.map(selftest::SelfTest::new),
            mode: Mode::choose(theme_setting, iced::theme::Mode::None),
            theme_setting,
            theme: Mode::choose(theme_setting, iced::theme::Mode::None).theme(),
            billing: billing::Panel::load(&prefs),
            prefs,
            rail_state: rail::Rail::default(),
            bar: topbar::Bar::default(),
            last_shown: HashMap::new(),
            side_places: HashMap::new(),
            side_homes: HashMap::new(),
            width: window_size().0,
            renaming: None,
            tab_drag: None,
            tab_hover: None,
            // It stays until something else is said.
            notice: (!aside.is_empty()).then_some((0, aside)),
            import_said: None,
            listed: Default::default(),
            importing: false,
            notices: 0,
        };

        let mut tasks = vec![window::oldest().and_then(|id| {
            window::run(id, move |window| {
                Message::WindowReady(id, ParentWindow::from_window(window))
            })
        })];
        if theme_setting.is_none() {
            tasks.push(iced::system::theme().map(Message::SystemTheme));
        }
        tasks.push(app.read_glance());
        app.read_rail();
        if app.listed.refused.is_some()
            && let Some(said) = app.listed.said()
        {
            tasks.push(app.say(said));
        }
        let mut specs: Vec<TabSpec> = Vec::new();
        let mut active = 0;
        for path in &options.layouts {
            let path = &store::resolve_layout(app.state_dir.as_deref(), path);
            match std::fs::read_to_string(path)
                .map_err(|error| error.to_string())
                .and_then(|source| layout::parse_layout(&source))
            {
                Ok(tab) => specs.push(tab),
                Err(error) => eprintln!("krang-desktop: {}: {error}", path.display()),
            }
        }
        if specs.is_empty()
            && !options.fresh
            && let Some(saved) = saved
        {
            active = saved.active;
            specs = saved.tabs;
        }
        if specs.is_empty() {
            specs.push(app.new_tab_spec(app.first_pane()));
        }
        for spec in specs {
            let (tab, task) = app.build_tab(spec);
            app.tabs.push(tab);
            tasks.push(task);
        }
        app.active = active.min(app.tabs.len() - 1);
        app.hold_chats();
        tasks.push(app.show_tab());
        if let Some((_, count)) = app.state_dir.as_deref().and_then(store::rescued) {
            tasks.push(app.say(format!(
                "{count} rescued {} not looked at yet. Cmd+K, then \"rescued\", opens them.",
                if count == 1 { "edit is" } else { "edits are" }
            )));
        }
        if let Some(selftest) = app.selftest.as_mut() {
            tasks.push(selftest.start());
        }
        (app, Task::batch(tasks))
    }

    fn title(&self) -> String {
        let pane = self.focused_id().and_then(|id| self.pane_title(id));
        let project = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.project.as_deref());
        [pane, project.map(registry::name_of)]
            .into_iter()
            .flatten()
            .chain([String::from("Krang Desktop")])
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// What an empty window opens with: a chat on the first installed
    /// agent, or a terminal when `KRANG_START=terminal`.
    fn first_pane(&self) -> NewPane {
        if std::env::var("KRANG_START").as_deref() == Ok("terminal") {
            NewPane::Terminal
        } else {
            NewPane::Chat(crate::chat::harness::preferred(&self.available))
        }
    }

    fn new_tab_spec(&self, kind: NewPane) -> TabSpec {
        TabSpec {
            title: String::from("shell"),
            named: false,
            tree: Tree::Pane(self.new_pane_spec(kind)),
            focus: Some(0),
            maximized: false,
            project: self
                .tabs
                .get(self.active)
                .and_then(|tab| tab.project.clone()),
        }
    }

    /// A new pane of a kind, starting where the focused pane is working.
    fn new_pane_spec(&self, kind: NewPane) -> PaneSpec {
        let project = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.project.clone());
        let directory = self
            .focused_id()
            .and_then(|id| self.pane_directory(id))
            .or(project.clone().map(PathBuf::from));
        let kind = match kind {
            NewPane::Terminal => PaneKind::Terminal {
                directory: directory.map(|dir| dir.to_string_lossy().into_owned()),
                commands: Vec::new(),
            },
            NewPane::Editor => PaneKind::Editor {
                vault: Some(self.default_vault.to_string_lossy().into_owned()),
                path: None,
                mode: EditorMode::Edit,
            },
            NewPane::Web => PaneKind::Web { url: String::new() },
            NewPane::Usage => PaneKind::Usage,
            NewPane::Dashboard => PaneKind::Dashboard,
            NewPane::Reviews => PaneKind::Reviews,
            NewPane::Preview => PaneKind::Preview {
                directory: project.or_else(|| Some(directory?.to_string_lossy().into_owned())),
                platform: None,
            },
            NewPane::Work => PaneKind::Work {
                directory: project.clone(),
                everything: project.is_none(),
            },
            NewPane::Files => PaneKind::Files {
                directory: Some(
                    directory
                        .unwrap_or_else(|| self.default_vault.clone())
                        .to_string_lossy()
                        .into_owned(),
                ),
                expanded: Vec::new(),
                hidden: false,
            },
            NewPane::Chat(agent) => PaneKind::Chat {
                agent,
                directory: self.chat_folder(directory),
                mode: crate::chat::Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(false),
                draft: String::new(),
            },
        };
        PaneSpec { title: None, kind }
    }

    /// Where a new chat works: the folder it was opened from, or a folder
    /// of its own when that is the home folder, which holds everything.
    fn chat_folder(&self, directory: Option<PathBuf>) -> Option<String> {
        let home = dirs::home_dir();
        directory
            .filter(|dir| Some(dir) != home.as_ref())
            .or_else(|| crate::chat::guard::loose_folder(self.state_dir.as_deref()?).ok())
            .map(|dir| dir.to_string_lossy().into_owned())
    }

    fn pane_directory(&self, id: u64) -> Option<PathBuf> {
        match &self.panes.get(&id)?.body {
            Body::Terminal(pane) => pane.working_directory(),
            Body::Editor(pane) => Some(pane.root.clone()),
            Body::Chat(pane) => pane.directory.as_deref().map(layout::expand_home),
            Body::Files(pane) => Some(pane.tree.root().to_path_buf()),
            Body::Work(pane) => pane.directory.as_deref().map(layout::expand_home),
            Body::Web(_) | Body::Usage(_) | Body::Dashboard(_) | Body::Worklog(_) => None,
            Body::Reviews(_) | Body::Calendar(_) | Body::Plugins(_) | Body::Compare(_) => None,
            Body::Graph(_) => None,
            Body::Preview(pane) => pane.directory.as_deref().map(layout::expand_home),
            Body::Worktrees(pane) => Some(pane.folder.clone()),
        }
    }

    fn create_pane(&mut self, spec: PaneSpec) -> (u64, Task<Message>) {
        let id = self.next_id;
        self.next_id += 1;
        let mut task = Task::none();
        let body = match spec.kind {
            PaneKind::Terminal {
                directory,
                commands,
            } => {
                let directory = directory.as_deref().map(layout::expand_home);
                Body::Terminal(TerminalPane::start(
                    id,
                    directory,
                    default_size(),
                    &self.term_sender,
                    &commands,
                    self.mode,
                    self.tool_env(id),
                ))
            }
            PaneKind::Editor { vault, path, mode } => {
                let (body, open) = self.editor_body(vault, path, mode);
                task = open;
                body
            }
            PaneKind::Files {
                directory,
                expanded,
                hidden,
            } => {
                let root = directory
                    .as_deref()
                    .map(layout::expand_home)
                    .unwrap_or_else(|| self.default_vault.clone());
                let root = std::fs::canonicalize(&root).unwrap_or(root);
                let (pane, load) = FilesPane::new(id, root, hidden, expanded);
                task = load;
                Body::Files(pane)
            }
            PaneKind::Web { url } => Body::Web(WebPane::new(&url)),
            PaneKind::Chat {
                agent,
                directory,
                mode,
                trusted,
                transcript,
                model,
                local_only,
                draft,
            } => {
                let held = history::held_to_local(
                    self.state_dir.as_deref(),
                    local_only,
                    agent,
                    spec.title.as_deref(),
                    directory.as_deref(),
                    transcript.chat.as_deref(),
                );
                let mut chat = ChatPane::new(agent, directory, mode, trusted, transcript);
                chat.restore_model(model);
                chat.draft = iced::widget::text_editor::Content::with_text(&draft);
                chat.available = self.available.clone();
                // A chat that began on a sensitive issue stays on this Mac.
                if held {
                    chat.keep_local();
                }
                // Nor does one in a folder the rail holds.
                let folder = chat.directory.as_deref();
                if folder.is_some_and(|folder| self.listed.holds_really(folder)) {
                    chat.stay_local();
                }
                chat.read_standing(self.state_dir.as_deref(), usage::now());
                // The folder for chats with no project is never a checkout,
                // even when the home folder around it is one.
                let loose = self
                    .state_dir
                    .as_deref()
                    .map(crate::chat::guard::loose_path);
                if let (Some(loose), Some(folder)) = (loose, &chat.directory)
                    && layout::expand_home(folder).starts_with(loose)
                {
                    chat.checkout = None;
                }
                Body::Chat(chat)
            }
            PaneKind::Usage => {
                let (pane, load) = usage::UsagePane::new(id);
                task = load;
                Body::Usage(pane)
            }
            PaneKind::Worklog => {
                let (pane, load) = worklog::WorklogPane::new(id);
                task = load;
                Body::Worklog(Box::new(pane))
            }
            PaneKind::Calendar => {
                let (pane, load) = calendar::CalendarPane::new(id);
                task = load;
                Body::Calendar(Box::new(pane))
            }
            PaneKind::Dashboard => {
                let (pane, load) = DashboardPane::new(id, self.state_dir.clone());
                task = load;
                Body::Dashboard(Box::new(pane))
            }
            PaneKind::Graph { view } => {
                let side = match view {
                    Some(view) => view.side(),
                    None => Some(self.side()),
                };
                let (pane, load) = graph::GraphPane::new(id, side);
                task = load;
                Body::Graph(Box::new(pane))
            }
            PaneKind::Plugins => {
                let (pane, load) = plugins::PluginsPane::new(id);
                task = load;
                Body::Plugins(Box::new(pane))
            }
            PaneKind::Worktrees { directory } => {
                let folder = directory.as_deref().map(layout::expand_home);
                let folder = folder.unwrap_or_else(|| self.default_vault.clone());
                let (pane, load) = worktrees::WorktreesPane::new(id, folder);
                task = load;
                Body::Worktrees(Box::new(pane))
            }
            PaneKind::Compare => Body::Compare(Box::new(compare::ComparePane::new(
                self.state_dir.clone(),
                self.available.clone(),
            ))),
            PaneKind::Reviews => {
                let (pane, load) = ReviewsPane::new(id, self.review_folders());
                task = load;
                Body::Reviews(Box::new(pane))
            }
            PaneKind::Preview {
                directory,
                platform,
            } => {
                let platform = platform
                    .as_deref()
                    .and_then(crate::preview::Platform::from_word);
                let (body, look) = self.new_preview(id, directory, platform);
                task = look;
                body
            }
            PaneKind::Work {
                directory,
                everything,
            } => {
                let (pane, load) = WorkPane::new(id, directory, everything);
                task = load;
                Body::Work(pane)
            }
        };
        self.panes.insert(
            id,
            Pane {
                title: spec.title,
                body,
            },
        );
        (id, task)
    }

    /// An editor on a vault, with a note open when one is named. The vault
    /// is the one given, or the one the note is in, or the default.
    fn editor_body(
        &mut self,
        vault: Option<String>,
        path: Option<String>,
        mode: EditorMode,
    ) -> (Body, Task<Message>) {
        let mut task = Task::none();
        let path = path.map(|path| layout::expand_home(&path));
        let root = vault
            .map(|vault| layout::expand_home(&vault))
            // `/` is no vault: a layout saved by an older build may name it.
            .filter(|vault| vault.parent().is_some())
            .or_else(|| path.as_deref().and_then(|path| self.vault_root_for(path)))
            .unwrap_or_else(|| self.default_vault.clone());
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let mut pane = EditorPane::new(root.clone(), mode);
        if let Some(relative) = path
            .and_then(|path| std::fs::canonicalize(&path).ok())
            .and_then(|path| crate::vault::index::relative(&root, &path))
        {
            task = pane.open(&relative);
        }
        if let Some(Some(index)) = self.vaults.get(&root) {
            pane.sync_tree(index);
        } else if !self.vaults.contains_key(&root) {
            self.vaults.insert(root.clone(), None);
            let project = self.is_project(&root);
            task = Task::batch([task, documents::read_folder(root, project)]);
        }
        (Body::Editor(Box::new(pane)), task)
    }

    fn build_tab(&mut self, spec: TabSpec) -> (Tab, Task<Message>) {
        let mut tasks = Vec::new();
        let mut leaves = Vec::new();
        let configuration = self.configuration(spec.tree, &mut tasks, &mut leaves);
        let grid = pane_grid::State::with_configuration(configuration);
        let focus_id = spec
            .focus
            .and_then(|index| leaves.get(index).copied())
            .or(leaves.first().copied());
        let focus = grid
            .iter()
            .find(|(_, id)| Some(**id) == focus_id)
            .map(|(pane, _)| *pane);
        let mut tab = Tab {
            title: spec.title,
            named: spec.named,
            grid,
            focus,
            project: spec.project,
        };
        if spec.maximized
            && let Some(focus) = focus
        {
            tab.grid.maximize(focus);
        }
        (tab, Task::batch(tasks))
    }

    fn configuration(
        &mut self,
        tree: Tree,
        tasks: &mut Vec<Task<Message>>,
        leaves: &mut Vec<u64>,
    ) -> pane_grid::Configuration<u64> {
        match tree {
            Tree::Pane(spec) => {
                let (id, task) = self.create_pane(spec);
                tasks.push(task);
                leaves.push(id);
                pane_grid::Configuration::Pane(id)
            }
            Tree::Split {
                axis: split,
                ratio,
                a,
                b,
            } => pane_grid::Configuration::Split {
                axis: axis(split),
                ratio,
                a: Box::new(self.configuration(*a, tasks, leaves)),
                b: Box::new(self.configuration(*b, tasks, leaves)),
            },
        }
    }

    fn pane_spec(&self, id: u64) -> Option<PaneSpec> {
        let pane = self.panes.get(&id)?;
        let kind = match &pane.body {
            Body::Terminal(terminal) => PaneKind::Terminal {
                directory: terminal
                    .working_directory()
                    .map(|dir| dir.to_string_lossy().into_owned()),
                commands: Vec::new(),
            },
            Body::Editor(editor) => PaneKind::Editor {
                vault: Some(editor.root.to_string_lossy().into_owned()),
                path: editor
                    .path
                    .as_ref()
                    .map(|path| editor.absolute(path).to_string_lossy().into_owned()),
                mode: editor.mode,
            },
            Body::Web(web) => PaneKind::Web {
                url: web.url.clone(),
            },
            Body::Files(files) => PaneKind::Files {
                directory: Some(files.tree.root().to_string_lossy().into_owned()),
                expanded: files.tree.expanded(),
                hidden: files.tree.show_hidden(),
            },
            Body::Chat(chat) => PaneKind::Chat {
                agent: chat.agent,
                directory: chat.directory.clone(),
                mode: chat.mode,
                trusted: chat.trusted,
                transcript: chat.transcript.clone(),
                model: chat.model.clone(),
                local_only: Some(chat.local_only),
                draft: chat.typed(),
            },
            Body::Usage(_) => PaneKind::Usage,
            Body::Worklog(_) => PaneKind::Worklog,
            Body::Calendar(_) => PaneKind::Calendar,
            Body::Dashboard(_) => PaneKind::Dashboard,
            Body::Reviews(_) => PaneKind::Reviews,
            Body::Plugins(_) => PaneKind::Plugins,
            Body::Compare(_) => PaneKind::Compare,
            Body::Worktrees(pane) => PaneKind::Worktrees {
                directory: Some(pane.folder.to_string_lossy().into_owned()),
            },
            Body::Graph(graph) => PaneKind::Graph {
                view: Some(layout::GraphView::of(graph.filter.side)),
            },
            Body::Preview(preview) => PaneKind::Preview {
                directory: preview.directory.clone(),
                platform: preview.platform.map(|platform| platform.word().to_string()),
            },
            Body::Work(work) => PaneKind::Work {
                directory: work.directory.clone(),
                everything: work.everything,
            },
        };
        Some(PaneSpec {
            title: pane.title.clone(),
            kind,
        })
    }

    fn tree_of(&self, grid: &pane_grid::State<u64>, node: &pane_grid::Node) -> Option<Tree> {
        Some(match node {
            pane_grid::Node::Pane(pane) => Tree::Pane(self.pane_spec(*grid.get(*pane)?)?),
            pane_grid::Node::Split {
                axis: split,
                ratio,
                a,
                b,
                ..
            } => Tree::Split {
                axis: if *split == pane_grid::Axis::Vertical {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                ratio: *ratio,
                a: Box::new(self.tree_of(grid, a)?),
                b: Box::new(self.tree_of(grid, b)?),
            },
        })
    }

    fn workspace(&self) -> Workspace {
        let tabs = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let tree = self.tree_of(&tab.grid, tab.grid.layout())?;
                let leaves = leaf_ids(&tab.grid, tab.grid.layout());
                let focus = tab
                    .focus
                    .and_then(|pane| tab.grid.get(pane))
                    .and_then(|id| leaves.iter().position(|leaf| leaf == id));
                Some(TabSpec {
                    title: tab.title.clone(),
                    named: tab.named,
                    tree,
                    focus,
                    maximized: tab.grid.maximized().is_some(),
                    project: tab.project.clone(),
                })
            })
            .collect();
        Workspace {
            version: WORKSPACE_VERSION,
            tabs,
            active: self.active,
        }
    }

    /// Ends everything the window runs and saves, for every way out of the
    /// app. When it returns no agent runs, every waiting permission
    /// request was answered no, and the files are written. It takes
    /// [`SHUT_WITHIN`] at most, whatever an agent does.
    fn shut(&mut self) {
        let end = Instant::now() + SHUT_WITHIN;
        let mut groups = Vec::new();
        for pane in self.panes.values_mut() {
            if let Body::Chat(chat) = &mut pane.body {
                groups.extend(chat.group());
                chat.stop();
            }
            if let Body::Compare(compare) = &mut pane.body {
                groups.extend(compare.groups());
                compare.stop();
            }
        }
        // Before the panes go, and once: a second way out, such as Cmd+Q
        // while the window closes, must not save an empty window.
        self.save();
        self.persist = false;
        for id in self.panes.keys().copied().collect::<Vec<_>>() {
            self.keep_chat(id);
            self.drop_pane(id);
        }
        if let Some(tool) = &self.tool {
            tool.close();
        }
        // The last quarter is for the save, which has been going meanwhile.
        crate::chat::runner::end_groups(&groups, end - SHUT_WITHIN / 4);
        let left = end.saturating_duration_since(Instant::now());
        if self.saver.as_ref().is_some_and(|saver| !saver.settle(left)) {
            eprintln!("krang-desktop: the last save was not finished in time");
        }
    }

    /// Keeps the list of running agents that the next start reads.
    fn note_running(&mut self) {
        let group = |pane: &Pane| match &pane.body {
            Body::Chat(chat) => chat.group().into_iter().collect(),
            Body::Compare(compare) => compare.groups(),
            _ => Vec::new(),
        };
        let groups: Vec<i32> = self.panes.values().flat_map(group).collect();
        if leftover::update(&mut self.running, &groups)
            && let Some(dir) = &self.state_dir
            && let Err(error) = leftover::note(dir, &self.running)
        {
            eprintln!("krang-desktop: the running agents were not noted: {error}");
        }
    }

    /// Hands the workspace as it is now to the thread that writes it.
    fn save(&self) {
        if let Some(saver) = self.saver.as_ref().filter(|_| self.persist) {
            saver.save(self.workspace());
        }
    }

    /// Goes light or dark: the theme, and every terminal's colours.
    fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.repaint();
    }

    /// Draws with the colours as they are now set.
    fn repaint(&mut self) {
        let mode = self.mode;
        self.theme = mode.theme();
        let scheme = Scheme::of(mode);
        for pane in self.panes.values_mut() {
            if let Body::Terminal(TerminalPane {
                session: Some(session),
                ..
            }) = &mut pane.body
            {
                session.set_scheme(scheme);
            }
        }
    }

    /// The mark in the Mac's menu bar, with how many chats wait for the
    /// person. A self-test leaves the menu bar alone.
    fn show_in_menu_bar(&self) {
        use crate::chat::state::State;
        if !self.persist || notify::quiet() {
            return;
        }
        let waits = |state| matches!(state, State::NeedsInput | State::Blocked | State::Ready);
        let waiting = self.live.rows.iter().filter(|row| waits(row.state)).count()
            + self.commands.len()
            + self.live.calls.len();
        crate::shell::menu_bar::show(self.prefs.menu_bar.then_some(waiting));
    }

    fn settings_facts(&self) -> settings::Facts {
        settings::Facts {
            look_fixed: Mode::from_env().is_some(),
            billing: self.billing.facts(&self.prefs, &self.available),
            rail: self.listed.said(),
            import: settings::ImportFacts {
                said: self.import_said.clone(),
                busy: self.importing,
            },
        }
    }

    /// Imports the archive `[import]` names, on a thread of its own. The
    /// archive is only read.
    fn import_past_chats(&mut self) -> Task<Message> {
        if self.importing {
            return Task::none();
        }
        let Some(dir) = self.state_dir.clone() else {
            return Task::none();
        };
        let text = std::fs::read_to_string(dir.join(crate::chat::harness::SETTINGS_FILE))
            .unwrap_or_default();
        let settings = match import::settings::configured(&text) {
            Ok(settings) => settings,
            Err(refused) => {
                self.import_said = Some(format!(
                    "[import] in settings.toml was not used: {refused}."
                ));
                return Task::none();
            }
        };
        let Some(archive) = settings.archive.clone() else {
            self.import_said = Some(String::from(
                "No archive is named. Add archive under [import] in settings.toml.",
            ));
            return Task::none();
        };
        let subjects = match settings.subjects {
            Ok(subjects) => subjects,
            Err(refused) => {
                self.import_said = Some(format!("Nothing was imported: {refused}."));
                return Task::none();
            }
        };
        let listed = std::env::var(registry::ENV_ROOTS).ok();
        let roots = registry::roots(listed.as_deref(), dirs::home_dir().as_deref());
        let known = self
            .projects
            .list
            .iter()
            .map(|project| project.path.clone());
        let rules = import::place::Rules {
            projects: known
                .chain(registry::discover(&roots))
                .map(|path| (registry::name_of(&path), path))
                .rev()
                .collect(),
            aliases: settings.folders,
            sources: settings.sources,
            held: self.listed.held_names.iter().cloned().collect(),
            subjects,
        };
        self.importing = true;
        self.import_said = Some(String::from("Importing past chats…"));
        Task::perform(
            async move {
                let run = move || import::run::import(&dir, &archive, &rules);
                tokio::task::spawn_blocking(run)
                    .await
                    .unwrap_or_else(|error| Err(format!("The import stopped: {error}")))
                    .map(|report| report.summary())
            },
            Message::Imported,
        )
    }

    fn settings(&mut self, message: settings::SettingsMessage) -> Task<Message> {
        use settings::SettingsMessage as Set;
        match message {
            Set::Look(look) => {
                self.choose(|prefs| prefs.look = look);
                self.theme_setting = settled_mode(&self.prefs);
                return match self.theme_setting {
                    Some(mode) => {
                        self.set_mode(mode);
                        Task::none()
                    }
                    None => iced::system::theme().map(Message::SystemTheme),
                };
            }
            Set::Paint(paint) => {
                self.choose(|prefs| prefs.paint = paint);
                style::set_paint(paint);
                self.repaint();
            }
            Set::Scale(scale) => self.choose(|prefs| prefs.scale = scale),
            Set::Sensitive(show) => {
                self.choose(|prefs| prefs.show_sensitive = show);
                let open: Vec<u64> = self
                    .panes
                    .iter()
                    .filter(|(_, pane)| matches!(pane.body, Body::Dashboard(_)))
                    .map(|(id, _)| *id)
                    .collect();
                let tell = |id| Message::Dashboard(id, DashboardMessage::Sensitive(show));
                return Task::batch(open.into_iter().map(|id| Task::done(tell(id))));
            }
            Set::Held(show) => self.choose(|prefs| prefs.show_held = show),
            Set::Page(page) => self.bar.settings = page,
            Set::Outside(count) => {
                self.choose(|prefs| prefs.outside_usage = count);
                return self.read_glance();
            }
            Set::MenuBar(on) => {
                self.choose(|prefs| prefs.menu_bar = on);
                self.show_in_menu_bar();
            }
            Set::Alert(choice, on) => self.choose(|prefs| prefs.alerts.set(choice, on)),
            Set::TestAlert => self.test_alerts(),
            Set::CopyGuide(index) => {
                if let Some((_, _, line)) = alerts::GUIDE.get(index) {
                    return iced::clipboard::write(String::from(*line));
                }
            }
            Set::Import => return self.import_past_chats(),
            Set::Folder => {
                if let Some(dir) = &self.state_dir {
                    reveal(&dir.join(crate::chat::harness::SETTINGS_FILE));
                }
            }
        }
        Task::none()
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn focused_id(&self) -> Option<u64> {
        let tab = self.tabs.get(self.active)?;
        tab.focus.and_then(|pane| tab.grid.get(pane)).copied()
    }

    fn pane_title(&self, id: u64) -> Option<String> {
        let pane = self.panes.get(&id)?;
        if let Some(title) = &pane.title {
            return Some(title.clone());
        }
        Some(match &pane.body {
            Body::Terminal(terminal) => terminal
                .title
                .clone()
                .or_else(|| {
                    let folder = self.pane_directory(id)?;
                    Some(folder.file_name()?.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| String::from("terminal")),
            Body::Editor(editor) => editor.title(),
            Body::Web(web) => web
                .title
                .clone()
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| String::from("web")),
            // A chat is known by what was first asked in it, as in the
            // history. An empty one is known by its agent.
            Body::Chat(chat) if chat.transcript.items.is_empty() => {
                format!("New chat · {}", chat.agent.label())
            }
            Body::Chat(chat) => history::title_of(&chat.transcript, None),
            Body::Files(files) => files.title(),
            Body::Usage(_) => String::from("usage"),
            Body::Worklog(_) => String::from("worklog"),
            Body::Calendar(_) => String::from("calendar"),
            Body::Work(_) => String::from("work"),
            Body::Dashboard(_) => String::from("dashboard"),
            Body::Reviews(_) => String::from("reviews"),
            Body::Preview(_) => String::from("preview"),
            Body::Plugins(_) => String::from("plugins"),
            Body::Compare(_) => String::from("compare"),
            Body::Worktrees(_) => String::from("worktrees"),
            // Never a node's title: an agent may read this with `kd panes`.
            Body::Graph(_) => String::from("graph"),
        })
    }

    /// Whether a pane is on screen now: in the shown tab, and not hidden
    /// behind a magnified pane.
    fn is_visible(&self, id: u64) -> bool {
        let tab = self.tab();
        match tab.grid.maximized() {
            Some(pane) => tab.grid.get(pane) == Some(&id),
            None => tab.grid.iter().any(|(_, known)| *known == id),
        }
    }

    fn sync_web(&mut self) {
        let drawer = self.bar.drawer.is_some() && self.width < measure::NARROW;
        let covered = self.palette.is_some() || self.switcher.is_some() || self.search.is_some();
        let covered = covered || drawer || self.breaks.blocking();
        let shown: Vec<u64> = if covered {
            Vec::new()
        } else {
            self.panes
                .iter()
                .filter(|(id, pane)| {
                    let page = match &pane.body {
                        Body::Web(_) => true,
                        Body::Preview(preview) => preview.hub().is_some(),
                        _ => false,
                    };
                    page && self.is_visible(**id)
                })
                .map(|(id, _)| *id)
                .collect()
        };
        self.web.show_only(&|id| shown.contains(&id));
    }

    /// Brings the shown tab's terminals up to date and gives the focused
    /// pane the keyboard.
    fn show_tab(&mut self) -> Task<Message> {
        self.note_place();
        let ids: Vec<u64> = self.tab().grid.iter().map(|(_, id)| *id).collect();
        for id in ids {
            if let Some(Pane {
                body:
                    Body::Terminal(TerminalPane {
                        session: Some(session),
                        ..
                    }),
                ..
            }) = self.panes.get_mut(&id)
            {
                session.show();
            }
        }
        self.focus_task()
    }

    fn focus_task(&self) -> Task<Message> {
        let Some(id) = self.focused_id() else {
            return Task::none();
        };
        for (other, pane) in &self.panes {
            if *other != id && (matches!(pane.body, Body::Web(_)) || self.web.has(*other)) {
                self.web.blur(*other);
            }
        }
        match self.panes.get(&id).map(|pane| &pane.body) {
            Some(Body::Editor(_)) => iced::widget::operation::focus(EditorPane::editor_id(id)),
            Some(Body::Chat(_)) => iced::widget::operation::focus(ChatPane::input_id(id)),
            Some(Body::Web(_)) => {
                self.web.focus(id);
                iced::widget::operation::focus(NOWHERE)
            }
            _ => iced::widget::operation::focus(NOWHERE),
        }
    }

    fn focus(&mut self, pane: pane_grid::Pane) -> Task<Message> {
        self.catch_up();
        self.tab_mut().focus = Some(pane);
        Task::batch([self.refresh_files(), self.focus_task()])
    }

    /// Where a pane is: its tab, and its place in that tab's grid.
    fn locate(&self, id: u64) -> Option<(usize, pane_grid::Pane)> {
        self.tabs.iter().enumerate().find_map(|(index, tab)| {
            tab.grid
                .iter()
                .find(|(_, known)| **known == id)
                .map(|(pane, _)| (index, *pane))
        })
    }

    /// Gives a pane the keyboard within its tab. The tab is not brought to
    /// the front: a pane in a hidden tab has the keyboard when it is shown.
    fn focus_id(&mut self, id: u64) -> Task<Message> {
        match self.locate(id) {
            Some((tab, pane)) if tab == self.active => self.focus(pane),
            Some((tab, pane)) => {
                self.tabs[tab].focus = Some(pane);
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// The files pane with the keyboard reads its folder again. There is no
    /// watcher, so this is how it catches up when the person comes back.
    fn refresh_files(&mut self) -> Task<Message> {
        let Some(id) = self.focused_id() else {
            return Task::none();
        };
        match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            Some(Body::Files(files)) => files.refresh(id),
            _ => Task::none(),
        }
    }

    fn files_effect(&mut self, id: u64, effect: Option<Effect>) -> Task<Message> {
        match effect {
            Some(Effect::Open(path)) => self.open_file(id, path),
            Some(Effect::Changed) => {
                self.save();
                Task::none()
            }
            None => Task::none(),
        }
    }

    fn files(&mut self, id: u64, message: FilesMessage) -> Task<Message> {
        let Some(Pane {
            body: Body::Files(files),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let (task, effect) = files.update(id, message);
        Task::batch([task, self.files_effect(id, effect)])
    }

    /// A dashboard's message. A link or a copy from the briefing carries no
    /// pane id, and needs none. Opening a work pane or the usage tab from
    /// the dashboard is not wired yet: those two messages do nothing here.
    fn dashboard(&mut self, id: u64, message: DashboardMessage) -> Task<Message> {
        match message {
            DashboardMessage::Link(url) => {
                let _ = open::that_detached(url);
                Task::none()
            }
            DashboardMessage::Copy(copied) => Task::batch([
                iced::clipboard::write(copied),
                self.say(String::from("Copied")),
            ]),
            DashboardMessage::OpenUsage => self.show_pinned(Pinned::Usage),
            // A project's work opens in a tab of its own, so the
            // dashboard stays one pane.
            DashboardMessage::OpenWork { folder, .. } => {
                let known = folder
                    .as_deref()
                    .filter(|folder| self.projects.get(folder).is_some())
                    .map(str::to_string);
                let (tab, task) = self.build_tab(TabSpec {
                    title: String::from("Work"),
                    named: false,
                    tree: Tree::Pane(PaneSpec {
                        title: None,
                        kind: PaneKind::Work {
                            everything: folder.is_none(),
                            directory: folder,
                        },
                    }),
                    focus: Some(0),
                    maximized: false,
                    project: known,
                });
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                self.save();
                Task::batch([task, self.show_tab()])
            }
            message => match self.panes.get_mut(&id) {
                Some(Pane {
                    body: Body::Dashboard(pane),
                    ..
                }) => pane.update(id, message),
                _ => Task::none(),
            },
        }
    }

    /// A work pane's message. Starting on an issue opens a chat beside the
    /// pane with the issue typed in and not sent: the person reads it and
    /// presses Send. The chat is read only until they say otherwise.
    fn work(&mut self, id: u64, message: WorkMessage) -> Task<Message> {
        let Some(Pane {
            body: Body::Work(pane),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let (issue, agent, place) = match &message {
            WorkMessage::Start(issue, agent) => (issue.clone(), *agent, None),
            WorkMessage::Placed(issue, agent, place) => {
                (issue.clone(), *agent, Some(place.clone()))
            }
            _ => {
                let task = pane.update(id, message);
                self.save();
                return task;
            }
        };
        let (Some(issue), project) = (pane.issue(&issue).cloned(), pane.directory.clone()) else {
            // The list was read again while the worktree was made.
            pane.not_starting();
            let made =
                place.and_then(|place| Some(place.as_ref().as_ref().ok()?.path().to_owned()));
            return self.say(match made {
                Some(path) => format!(
                    "{issue} is no longer on the list, so no chat opened. Its folder is {}",
                    path.display()
                ),
                None => format!("{issue} is no longer on the list"),
            });
        };
        let _ = pane.update(id, message);
        // Checked on both steps: the list a button came from may be stale.
        if !crate::work::agents_for(&issue, &self.available).contains(&agent) {
            pane.not_starting();
            return self.say(format!("{} may not be given {}", agent.label(), issue.id));
        }
        let Some(place) = place else {
            // Every session on an issue gets its own worktree and branch,
            // made off the window's thread because git checks out files.
            let (folder, title) = (
                project.map(|folder| layout::expand_home(&folder)),
                issue.title.clone(),
            );
            let name = issue.id.clone();
            return Task::perform(
                async move {
                    let made = tokio::task::spawn_blocking(move || match folder {
                        Some(folder) => {
                            worktree::start(&folder, &name, &title, &worktree::Settings::load())
                        }
                        None => Err(String::from("the work pane has no project folder")),
                    });
                    made.await.unwrap_or_else(|error| Err(error.to_string()))
                },
                move |made| {
                    Message::Work(
                        id,
                        WorkMessage::Placed(issue.id.clone(), agent, Arc::new(made)),
                    )
                },
            );
        };
        // No worktree, no session: an agent never starts in the project's
        // own checkout because making its worktree failed.
        let place = match &*place {
            Ok(place) => place.clone(),
            Err(error) => return self.say(format!("{} was not started: {error}", issue.id)),
        };
        let chat = PaneKind::Chat {
            agent,
            directory: Some(place.path().to_string_lossy().into_owned()),
            mode: crate::chat::Mode::ReadOnly,
            trusted: false,
            transcript: Default::default(),
            model: None,
            local_only: Some(false),
            draft: String::new(),
        };
        let opened = self.next_id;
        let spec = PaneSpec {
            title: Some(format!("{} · {}", issue.id, agent.label())),
            kind: chat,
        };
        let task = self.split_beside(id, spec, false, true);
        if let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&opened)
        {
            if issue.sensitive {
                chat.keep_local();
            }
            chat.draft =
                iced::widget::text_editor::Content::with_text(&crate::work::brief(&issue, agent));
        }
        let told = match &place {
            worktree::Place::Worktree(plan) if plan.fetch_stopped => self.say(format!(
                "{} works on branch {}, from what was on disk: the fetch took over a minute and was stopped",
                issue.id, plan.branch
            )),
            worktree::Place::Worktree(plan) => {
                self.say(format!("{} works on branch {}", issue.id, plan.branch))
            }
            worktree::Place::Folder(_) => self.say(format!(
                "{} works in the project folder: it is not a git repository",
                issue.id
            )),
        };
        Task::batch([task, told])
    }

    fn files_nav(&mut self, id: u64, nav: Nav) -> Task<Message> {
        let Some(Pane {
            body: Body::Files(files),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let (task, effect) = files.nav(id, nav);
        Task::batch([task, self.files_effect(id, effect)])
    }

    /// Opens a file chosen in a files pane, in the pane for its type: a web
    /// page in a web pane, anything else in an editor. A pane of that kind
    /// in the same tab is used again; otherwise one opens beside the files.
    /// Opens a path that a terminal or a chat showed, where its kind
    /// belongs: a note as it reads, code in the editor, a folder in the
    /// files pane. Anything else is shown in the Finder, not run.
    fn open_found(&mut self, from: u64, found: &paths::Found) -> Task<Message> {
        let Some(folder) = self.pane_directory(from) else {
            return Task::none();
        };
        let Some(resolved) = paths::resolve(found, &folder) else {
            return self.say(format!("No file at {}", found.text));
        };
        let address = resolved.path.to_string_lossy().into_owned();
        match paths::how_to_open(resolved.kind) {
            paths::Open::InEditorPreview => {
                self.open_file_as(from, resolved.path, EditorMode::Preview)
            }
            paths::Open::InEditor | paths::Open::InWeb => self.open_file(from, resolved.path),
            paths::Open::InFiles => self.split_beside(
                from,
                PaneSpec {
                    title: None,
                    kind: PaneKind::Files {
                        directory: Some(address),
                        expanded: Vec::new(),
                        hidden: false,
                    },
                },
                false,
                true,
            ),
            paths::Open::WithSystem if resolved.kind == paths::Kind::Image => {
                let _ = open::that_detached(address);
                Task::none()
            }
            paths::Open::WithSystem => {
                reveal(&resolved.path);
                Task::none()
            }
        }
    }

    fn open_file(&mut self, from: u64, path: PathBuf) -> Task<Message> {
        self.open_file_as(from, path, EditorMode::Edit)
    }

    fn open_file_as(&mut self, from: u64, path: PathBuf, mode: EditorMode) -> Task<Message> {
        let Some((tab, _)) = self.locate(from) else {
            return Task::none();
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ids = leaf_ids(&self.tabs[tab].grid, self.tabs[tab].grid.layout());
        let address = path.to_string_lossy().into_owned();
        match Kind::of(&name).opens() {
            Opens::Web => self.show_page(from, address),
            Opens::Editor => {
                let editor = ids.into_iter().find(|id| {
                    matches!(
                        self.panes.get(id).map(|pane| &pane.body),
                        Some(Body::Editor(_))
                    )
                });
                match editor {
                    Some(id) => {
                        let shown = self.show_in_editor(id, &path);
                        // An editor already there keeps its own mode for
                        // code. A note asked for as it reads is shown so.
                        let read = match mode {
                            EditorMode::Edit => Task::none(),
                            mode => self.editor(id, EditorMessage::Mode(mode)),
                        };
                        Task::batch([shown, read, self.focus_id(id)])
                    }
                    None => self.split_beside(
                        from,
                        PaneSpec {
                            title: None,
                            kind: PaneKind::Editor {
                                vault: None,
                                path: Some(address),
                                mode,
                            },
                        },
                        false,
                        true,
                    ),
                }
            }
        }
    }

    /// Opens a file in an editor pane that is already there. A file outside
    /// the editor's vault moves the editor to the file's own folder.
    fn show_in_editor(&mut self, id: u64, path: &std::path::Path) -> Task<Message> {
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let inside = std::fs::canonicalize(path)
            .ok()
            .and_then(|path| crate::vault::index::relative(&editor.root, &path));
        if let Some(relative) = inside {
            return self.editor(id, EditorMessage::Open(relative));
        }
        let (root, mode) = (editor.root.clone(), editor.mode);
        let saved = if editor.dirty {
            editor.save_now()
        } else {
            None
        };
        self.store_saved(&root, saved);
        if self.holds_edits(id) {
            return Task::none();
        }
        let (body, task) = self.editor_body(None, Some(path.to_string_lossy().into_owned()), mode);
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.body = body;
        }
        self.save();
        task
    }

    fn split(&mut self, kind: NewPane, down: bool) -> Task<Message> {
        let Some(beside) = self
            .focused_id()
            .or_else(|| self.tab().grid.iter().next().map(|(_, id)| *id))
        else {
            return Task::none();
        };
        let spec = self.new_pane_spec(kind);
        self.split_beside(beside, spec, down, true)
    }

    /// Opens a pane to the right of another, or below it. `take_focus`
    /// gives it the keyboard within its tab.
    fn split_beside(
        &mut self,
        beside: u64,
        spec: PaneSpec,
        down: bool,
        take_focus: bool,
    ) -> Task<Message> {
        let Some((tab, target)) = self.locate(beside) else {
            return Task::none();
        };
        let (id, task) = self.create_pane(spec);
        let split_axis = if down {
            pane_grid::Axis::Horizontal
        } else {
            pane_grid::Axis::Vertical
        };
        let grid = &mut self.tabs[tab].grid;
        if grid.maximized().is_some() {
            grid.restore();
        }
        let Some((pane, _)) = grid.split(split_axis, target, id) else {
            self.drop_pane(id);
            return task;
        };
        let focus = if take_focus {
            self.tabs[tab].focus = Some(pane);
            if tab == self.active {
                self.focus_task()
            } else {
                Task::none()
            }
        } else {
            Task::none()
        };
        self.save();
        Task::batch([task, focus])
    }

    fn close_pane(&mut self, id: u64) -> Task<Message> {
        let Some(tab_index) = self
            .tabs
            .iter()
            .position(|tab| tab.grid.iter().any(|(_, known)| *known == id))
        else {
            return Task::none();
        };
        let tab = &self.tabs[tab_index];
        let Some(pane) = tab
            .grid
            .iter()
            .find(|(_, known)| **known == id)
            .map(|(pane, _)| *pane)
        else {
            return Task::none();
        };
        if tab.grid.len() == 1 {
            return self.close_tab(tab_index);
        }
        self.keep_chat(id);
        let tab = &mut self.tabs[tab_index];
        if let Some((_, sibling)) = tab.grid.close(pane) {
            tab.focus = Some(sibling);
        }
        self.drop_pane(id);
        self.save();
        self.focus_task()
    }

    /// Ends what a pane runs: a terminal's shell, a chat's agent, a web view.
    /// A closed chat stays in the history, so closing loses nothing. The
    /// caller keeps it with `keep_chat` first, while the pane is still in
    /// its tab, because the tab says which project the chat is in.
    fn drop_pane(&mut self, id: u64) {
        self.drop_commands_of(id);
        if let Some(mut pane) = self.panes.remove(&id) {
            match &mut pane.body {
                Body::Chat(chat) => {
                    chat.stop();
                    if let Some(tool) = &self.tool {
                        tool.revoke(id);
                    }
                }
                Body::Web(_) => self.web.close(id),
                Body::Editor(editor) => self.close_editor(editor),
                Body::Terminal(_) => {
                    if let Some(tool) = &self.tool {
                        tool.revoke(id);
                    }
                }
                Body::Files(_)
                | Body::Usage(_)
                | Body::Work(_)
                | Body::Graph(_)
                | Body::Dashboard(_)
                | Body::Worklog(_) => {}
                Body::Preview(preview) => self.close_preview(id, preview),
                Body::Reviews(_) | Body::Calendar(_) | Body::Plugins(_) | Body::Worktrees(_) => {}
                Body::Compare(compare) => compare.stop(),
            }
            self.note_hubs();
        }
    }

    /// What a terminal pane's shell needs for `kd` to reach this window as
    /// that pane. Empty when the socket could not be opened.
    fn tool_env(&self, id: u64) -> Vec<(String, String)> {
        self.tool
            .as_ref()
            .map_or_else(Vec::new, |tool| tool.env(id))
    }

    /// The window's tabs and panes, as `kd panes` prints them.
    fn panes_info(&self) -> kd::Panes {
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let focus = tab.focus.and_then(|pane| tab.grid.get(pane)).copied();
                let panes = leaf_ids(&tab.grid, tab.grid.layout())
                    .into_iter()
                    .filter_map(|id| {
                        let kind = match self.panes.get(&id)?.body {
                            Body::Terminal(_) => "terminal",
                            Body::Editor(_) => "editor",
                            Body::Web(_) => "web",
                            Body::Chat(_) => "chat",
                            Body::Files(_) => "files",
                            Body::Usage(_) => "usage",
                            Body::Worklog(_) => "worklog",
                            Body::Calendar(_) => "calendar",
                            Body::Work(_) => "work",
                            Body::Dashboard(_) => "dashboard",
                            Body::Reviews(_) => "reviews",
                            Body::Preview(_) => "preview",
                            Body::Plugins(_) => "plugins",
                            Body::Compare(_) => "compare",
                            Body::Worktrees(_) => "worktrees",
                            Body::Graph(_) => "graph",
                        };
                        // A hosted agent may be the one asking.
                        let held = matches!(&self.panes.get(&id)?.body, Body::Chat(chat) if chat.local_only);
                        let title = match held {
                            true => String::from(sessions::HIDDEN_TITLE),
                            false => self.pane_title(id).unwrap_or_default(),
                        };
                        Some(kd::PaneInfo {
                            id: kd::pane_name(id),
                            title,
                            kind: String::from(kind),
                            focused: index == self.active && focus == Some(id),
                        })
                    })
                    .collect();
                // A tab with no name of its own shows its pane's title.
                let held = tab.grid.iter().any(|(_, id)| {
                    matches!(self.panes.get(id).map(|pane| &pane.body),
                        Some(Body::Chat(chat)) if chat.local_only)
                });
                kd::TabInfo {
                    title: match held {
                        true => String::from(sessions::HIDDEN_TITLE),
                        false => self.tab_name(tab),
                    },
                    active: index == self.active,
                    panes,
                }
            })
            .collect();
        kd::Panes { tabs }
    }

    /// Hands a permission request to the chat pane that asked, where the
    /// person answers it. A request from any other pane is refused. The
    /// window never says yes itself.
    fn permit(&mut self, call: ToolCall) {
        let chat = match self.panes.get_mut(&call.request.pane) {
            Some(Pane {
                body: Body::Chat(chat),
                ..
            }) => chat,
            _ => {
                call.answer(kd::Verdict::deny(crate::chat::permit::NO_TURN).response());
                return;
            }
        };
        if call.lapsed {
            chat.lapsed(&call);
        } else if let kd::Command::Permit { tool, input, id } = call.request.command.clone() {
            chat.ask(crate::chat::permit::Ask { tool, input, id }, call);
        }
        self.save();
    }

    /// Does what `kd` asked. The request has already shown its pane's
    /// secret; what it names is checked again here, because the app must
    /// not trust the tool's own checks.
    fn run_tool(&mut self, pane: u64, command: kd::Command) -> (Response, Task<Message>) {
        if self.locate(pane).is_none() {
            return (Response::err("the calling pane has closed"), Task::none());
        }
        let is_dir = |path: &str| std::path::Path::new(path).is_dir();
        let (kind, down) = match command {
            kd::Command::Title { text } => {
                if let Some(pane) = self.panes.get_mut(&pane) {
                    pane.title = text.filter(|text| !text.trim().is_empty());
                }
                self.save();
                return (Response::done(), Task::none());
            }
            kd::Command::Panes => {
                let response = serde_json::to_value(self.panes_info())
                    .map_or_else(|error| Response::err(error.to_string()), Response::data);
                return (response, Task::none());
            }
            kd::Command::Sessions => {
                let own = self
                    .tab_of(pane)
                    .and_then(|tab| self.tabs[tab].project.as_deref());
                let listed = sessions::listing(&self.sessions(), pane, own);
                let response = serde_json::to_value(listed)
                    .map_or_else(|error| Response::err(error.to_string()), Response::data);
                return (response, Task::none());
            }
            kd::Command::Note { to, text } => {
                let to = kd::parse_pane_name(&to);
                let response = match self.leave_note(Some(pane), to, &text) {
                    Ok(()) => Response::data(serde_json::json!({
                        "note": "waiting",
                        "message": "The note waits in that chat as a card. Its agent sees it only if the person sends it on.",
                    })),
                    Err(refusal) => Response::err(refusal.reason()),
                };
                return (response, Task::none());
            }
            // `Message::Tool` hands a request to its chat pane before it
            // gets here. Nothing in this function may answer one.
            kd::Command::Permit { .. } => {
                return (
                    Response::err("a permission request is answered in its chat pane"),
                    Task::none(),
                );
            }
            kd::Command::View { path, down } => {
                let kind = if is_dir(&path) {
                    PaneKind::Files {
                        directory: Some(path),
                        expanded: Vec::new(),
                        hidden: false,
                    }
                } else if std::path::Path::new(&path).is_file() {
                    // A note opens as it reads and a web page as a page.
                    match Kind::of(path.rsplit('/').next().unwrap_or(&path)) {
                        Kind::Web => PaneKind::Web { url: path },
                        kind => PaneKind::Editor {
                            vault: None,
                            path: Some(path),
                            mode: match kind {
                                Kind::Markdown => EditorMode::Preview,
                                _ => EditorMode::Edit,
                            },
                        },
                    }
                } else {
                    return (
                        Response::err(format!("{path} is not a file or a folder")),
                        Task::none(),
                    );
                };
                (kind, down)
            }
            kd::Command::Web { target, down } => {
                let reachable = target.contains("://") || std::path::Path::new(&target).is_file();
                if !reachable || crate::web::address::resolve(&target).is_none() {
                    return (
                        Response::err(format!("{target} is not a URL or a file")),
                        Task::none(),
                    );
                }
                (PaneKind::Web { url: target }, down)
            }
            // `Message::Tool` holds a command for the person before it gets
            // here. Nothing in this function may run one.
            kd::Command::Term {
                command: Some(_), ..
            } => {
                return (
                    Response::err("a command runs only when the person allows it"),
                    Task::none(),
                );
            }
            kd::Command::Term {
                directory,
                command: None,
                down,
            } => {
                if let Some(directory) = directory.as_deref().filter(|path| !is_dir(path)) {
                    return (
                        Response::err(format!("{directory} is not a directory")),
                        Task::none(),
                    );
                }
                (
                    PaneKind::Terminal {
                        directory,
                        commands: Vec::new(),
                    },
                    down,
                )
            }
            kd::Command::Chat {
                agent,
                directory,
                down,
            } => {
                if let Some(directory) = directory.as_deref().filter(|path| !is_dir(path)) {
                    return (
                        Response::err(format!("{directory} is not a directory")),
                        Task::none(),
                    );
                }
                (
                    PaneKind::Chat {
                        agent,
                        directory,
                        mode: crate::chat::Mode::ReadOnly,
                        trusted: false,
                        transcript: Default::default(),
                        model: None,
                        local_only: Some(false),
                        draft: String::new(),
                    },
                    down,
                )
            }
        };
        // The new pane does not take the keyboard: the person may be
        // typing in the terminal that asked for it.
        let task = self.split_beside(pane, PaneSpec { title: None, kind }, down, false);
        (Response::done(), task)
    }

    fn close_tab(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        let ids: Vec<u64> = self.tabs[index].grid.iter().map(|(_, id)| *id).collect();
        for id in &ids {
            self.keep_chat(*id);
        }
        let closed_shown = index == self.active;
        let place = self.tabs[index].project.clone();
        self.tabs.remove(index);
        for id in ids {
            self.drop_pane(id);
        }
        if self.tabs.is_empty() {
            let (tab, task) = {
                let spec = self.new_tab_spec(self.first_pane());
                self.build_tab(spec)
            };
            self.tabs.push(tab);
            self.active = 0;
            self.save();
            return Task::batch([task, self.show_tab()]);
        }
        // The tabs after the closed one move up, the shown one with them.
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        if closed_shown {
            // The next tab of the same place, the one before it, or Home.
            let here = |at: &usize| self.tabs[*at].project == place;
            let next = (index..self.tabs.len()).find(here);
            match next.or_else(|| (0..index.min(self.tabs.len())).rev().find(here)) {
                Some(at) => self.active = at,
                None => {
                    self.save();
                    return self.go_home();
                }
            }
        }
        self.save();
        self.show_tab()
    }

    fn save_projects(&self) {
        if !self.persist {
            return;
        }
        if let Some(dir) = &self.state_dir
            && let Err(error) = self.projects.save(dir)
        {
            eprintln!("krang-desktop: could not save the projects: {error}");
        }
    }

    /// Opens the list of projects: the known ones, then the repositories
    /// in the folders `KRANG_PROJECT_ROOTS` names.
    fn open_switcher(&mut self) -> Task<Message> {
        let listed = std::env::var(registry::ENV_ROOTS).ok();
        let roots = registry::roots(listed.as_deref(), dirs::home_dir().as_deref());
        self.palette = None;
        self.switcher = Some(Switcher::new(&self.projects, registry::discover(&roots)));
        self.sync_web();
        iced::widget::operation::focus(PROJECT_INPUT)
    }

    /// Goes to a project: its tab when it has one, or else a new tab in
    /// the project's folder. Nothing that is open is closed.
    fn open_project(&mut self, path: &str) -> Task<Message> {
        let Some(path) = projects::resolve(path) else {
            return self.say(format!("{path} is not a folder"));
        };
        self.projects.open(&path);
        self.save_projects();
        let here = |tab: &Tab| tab.project.as_deref() == Some(path.as_str());
        if self.tabs.get(self.active).is_some_and(here) {
            return self.focus_task();
        }
        if let Some(index) = self.tab_at(Some(&path)) {
            self.active = index;
            self.save();
            return self.show_tab();
        }
        let tree = self.project_tree(&path);
        let (tab, task) = self.build_tab(TabSpec {
            title: registry::name_of(&path),
            named: false,
            tree,
            focus: Some(0),
            maximized: false,
            project: Some(path),
        });
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.save();
        Task::batch([task, self.show_tab()])
    }

    /// Posts a notification for a turn that ended while the person was
    /// looking elsewhere. The note names the chat and the agent, never
    /// what was said.
    fn note_turn_end(&mut self, id: u64) {
        let looking = self.looking_at(id);
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return;
        };
        chat.unread = !looking;
        let seconds = chat
            .turn_began
            .take()
            .map_or(0.0, |began| began.elapsed().as_secs_f32());
        let failure = match chat.transcript.items.last() {
            Some(crate::chat::transcript::Item::Error { text }) => Some(text.as_str()),
            _ => None,
        };
        // A turn that ended on a question waits on the person.
        let kind = match failure {
            Some(_) => notify::Kind::Failed,
            None if state::asked(&chat.transcript) => notify::Kind::NeedsYou,
            None => notify::Kind::Done,
        };
        // The usage pane counts how often an agent's limit was reached.
        let limit = failure.map(crate::chat::failure::cause)
            == Some(Some(crate::chat::failure::Cause::Limit));
        if let (true, Some(dir)) = (limit, self.state_dir.clone()) {
            let _ =
                crate::shell::spend::history::record_hit(&dir, chat.agent, ledger::now_seconds());
        }
        let title = history::title_of(&chat.transcript, None);
        let (agent, folder, local_only) = (chat.agent, chat.directory.as_deref(), chat.local_only);
        let note = notify::chat_note(kind, agent, &title, folder, failure, local_only);
        let what = match kind {
            notify::Kind::Done => crate::shell::alerts::What::Finished,
            notify::Kind::Failed | notify::Kind::NeedsYou => crate::shell::alerts::What::NeedsYou,
        };
        self.raise(
            id,
            what,
            crate::shell::alerts::Source::Chat,
            Some(note),
            seconds,
        );
    }

    /// Whether the person is looking at a pane: the window is in front
    /// and the pane has the keyboard in the tab on show.
    fn looking_at(&self, id: u64) -> bool {
        self.window_focused && self.focused_id() == Some(id)
    }

    /// The chat the person is looking at is no longer unread.
    fn mark_seen(&mut self) {
        let Some(id) = self.focused_id().filter(|_| self.window_focused) else {
            return;
        };
        if let Some(Body::Chat(chat)) = self.panes.get_mut(&id).map(|pane| &mut pane.body) {
            chat.unread = false;
        }
    }

    /// Tells each chat whether its request is in front of the person now:
    /// in the shown tab, with no break cover over the window.
    fn mark_permits(&mut self) {
        let waiting = |pane: &Pane| matches!(&pane.body, Body::Chat(chat) if chat.needs_person());
        let asked = self.panes.iter().filter(|(_, pane)| waiting(pane));
        let ids: Vec<u64> = asked.map(|(id, _)| *id).collect();
        for id in ids {
            let visible = self.is_visible(id) && !self.breaks.blocking();
            if let Some(Body::Chat(chat)) = self.panes.get_mut(&id).map(|pane| &mut pane.body) {
                chat.permits_on_show(visible);
            }
        }
    }

    /// Which always-on tab a tab is: one that holds that pane and nothing
    /// else. It needs no mark in the saved workspace.
    fn pinned_of(&self, tab: &Tab) -> Option<Pinned> {
        let mut panes = tab.grid.iter().map(|(_, id)| *id);
        let (only, None) = (panes.next()?, panes.next()) else {
            return None;
        };
        match self.panes.get(&only).map(|pane| &pane.body) {
            Some(Body::Dashboard(_)) => Some(Pinned::Dashboard),
            Some(Body::Usage(_)) => Some(Pinned::Usage),
            Some(Body::Worklog(_)) => Some(Pinned::Worklog),
            Some(Body::Calendar(_)) => Some(Pinned::Calendar),
            Some(Body::Reviews(_)) => Some(Pinned::Reviews),
            Some(Body::Plugins(_)) => Some(Pinned::Plugins),
            Some(Body::Compare(_)) => Some(Pinned::Compare),
            Some(Body::Graph(_)) => Some(Pinned::Graph),
            _ => None,
        }
    }

    /// Goes to an always-on tab, opening it when it is not open.
    fn show_pinned(&mut self, pinned: Pinned) -> Task<Message> {
        self.follow_side(pinned);
        let open =
            (0..self.tabs.len()).find(|index| self.pinned_of(&self.tabs[*index]) == Some(pinned));
        if let Some(index) = open {
            self.active = index;
            return self.show_tab();
        }
        let (tab, task) = self.build_tab(TabSpec {
            title: String::from(pinned.label()),
            named: true,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: pinned.kind(),
            }),
            focus: Some(0),
            maximized: false,
            project: None,
        });
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.save();
        Task::batch([task, self.show_tab()])
    }

    /// Every open chat with its state, for the sessions list. A chat held
    /// to local models began on a sensitive issue: its title and what was
    /// said in it are shown only while it is the focused pane.
    fn sessions(&self) -> sessions::Board {
        let focused = self.focused_id();
        let mut rows = Vec::new();
        for tab in &self.tabs {
            for (_, id) in tab.grid.iter() {
                let Some(Body::Chat(chat)) = self.panes.get(id).map(|pane| &pane.body) else {
                    continue;
                };
                let hidden = chat.local_only && !self.prefs.show_held && focused != Some(*id);
                let title = match self.pane_title(*id).filter(|_| !hidden) {
                    Some(title) => title,
                    None => String::from(sessions::HIDDEN_TITLE),
                };
                let last_line = state::last_line(&chat.transcript, sessions::LAST_LINE_CHARS);
                rows.push(sessions::Session {
                    pane: *id,
                    state: chat.state(),
                    title,
                    agent: chat.agent,
                    project: tab.project.clone(),
                    timing: chat.timing(),
                    last_line: last_line.filter(|_| !hidden),
                    local_only: chat.local_only,
                    refuses_notes: chat.refuses_notes,
                });
            }
        }
        let mut board = sessions::Board::new(rows);
        board.draft.clone_from(&self.note_draft);
        board.calls = self.terminal_calls();
        board
    }

    /// Leaves a note in the chat in pane `to`, where it waits as a card
    /// for the person. `from` is the pane whose agent or shell wrote it,
    /// or None when the person did. Nothing is started and no agent is
    /// told. `chat::note::check` has the rules.
    fn leave_note(
        &mut self,
        from: Option<u64>,
        to: Option<u64>,
        text: &str,
    ) -> Result<(), note::Refusal> {
        let here = crate::chat::harness::runs_on_this_machine;
        let title = |id: u64| self.pane_title(id).unwrap_or_default();
        let sender = from.map(|id| match self.panes.get(&id).map(|pane| &pane.body) {
            Some(Body::Chat(chat)) => {
                let (title, agent) = (title(id), chat.agent);
                (chat.party(here), note::Sender::Chat { title, agent })
            }
            // A terminal may run any program, so it counts as hosted.
            _ => {
                let party = note::Party {
                    local_only: false,
                    hosted: true,
                };
                (party, note::Sender::Terminal { title: title(id) })
            }
        });
        if from.is_some() && from == to {
            return Err(note::Refusal::Itself);
        }
        let looking = to.is_some_and(|id| self.looking_at(id));
        let chat = to.and_then(
            |id| match self.panes.get_mut(&id).map(|pane| &mut pane.body) {
                Some(Body::Chat(chat)) => Some(chat),
                _ => None,
            },
        );
        let receiver = chat.as_ref().map(|chat| chat.receiver(here));
        let party = sender.as_ref().map(|(party, _)| *party);
        let text = note::check(text, party, receiver)?;
        let Some(chat) = chat else {
            return Err(note::Refusal::NoSuchChat);
        };
        chat.hold_note(
            sender.map_or(note::Sender::Person, |(_, from)| from),
            party,
            text,
        );
        chat.unread |= !looking;
        Ok(())
    }

    /// Brings a pane's tab to the front and gives the pane the keyboard.
    /// A pane hidden behind a magnified one is shown again.
    fn jump_to(&mut self, id: u64) -> Task<Message> {
        let Some((index, pane)) = self.locate(id) else {
            return Task::none();
        };
        self.active = index;
        let tab = &mut self.tabs[index];
        if tab.grid.maximized().is_some_and(|shown| shown != pane) {
            tab.grid.restore();
        }
        tab.focus = Some(pane);
        self.save();
        self.show_tab()
    }

    fn sessions_message(&mut self, message: sessions::SessionsMessage) -> Task<Message> {
        match message {
            sessions::SessionsMessage::Jump(id) => self.jump_to(id),
            sessions::SessionsMessage::Urgent => {
                match self.sessions().most_urgent(self.focused_id()) {
                    Some(id) => self.jump_to(id),
                    None => self.say(String::from("No other chat needs you")),
                }
            }
            // `update` reads the rows again after every message.
            sessions::SessionsMessage::Tick => Task::none(),
            sessions::SessionsMessage::Compose(id) => {
                let open = self.note_draft.as_ref().is_some_and(|(to, _)| *to == id);
                self.note_draft = (!open).then(|| (id, String::new()));
                iced::widget::operation::focus(sessions::NOTE_INPUT)
            }
            sessions::SessionsMessage::Draft(text) => {
                if let Some((_, draft)) = self.note_draft.as_mut() {
                    *draft = text;
                }
                Task::none()
            }
            sessions::SessionsMessage::Leave => {
                let Some((to, text)) = self.note_draft.clone() else {
                    return Task::none();
                };
                match self.leave_note(None, Some(to), &text) {
                    Ok(()) => {
                        self.note_draft = None;
                        self.say(String::from("The note waits in that chat as a card"))
                    }
                    Err(refusal) => self.say(refusal.reason()),
                }
            }
            sessions::SessionsMessage::Refuse(id, refuses) => {
                if let Some(Body::Chat(chat)) = self.panes.get_mut(&id).map(|pane| &mut pane.body) {
                    chat.refuses_notes = refuses;
                }
                Task::none()
            }
        }
    }

    /// The tab a pane is in.
    fn tab_of(&self, id: u64) -> Option<usize> {
        let holds = |tab: &Tab| tab.grid.iter().any(|(_, known)| *known == id);
        self.tabs.iter().position(holds)
    }

    /// Writes a chat to the history and reads the list again. A chat with
    /// nothing said and nothing typed is not kept.
    fn keep_chat(&mut self, id: u64) {
        let Some(dir) = self.state_dir.clone() else {
            return;
        };
        let project = self
            .tab_of(id)
            .and_then(|tab| self.tabs[tab].project.clone());
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return;
        };
        if chat.transcript.items.is_empty() && chat.typed().is_empty() {
            // It was kept for a draft that has since been cleared.
            if let Some(name) = &chat.transcript.chat {
                let _ = history::delete(&dir, name);
                self.recent = history::list(&dir);
            }
            return;
        }
        let name = chat
            .transcript
            .chat
            .get_or_insert_with(history::new_id)
            .clone();
        let local_only = chat.local_only;
        let saved = self.pane_spec(id).and_then(|spec| {
            history::Saved::of(
                &name,
                &spec,
                project.as_deref(),
                local_only,
                ledger::now_seconds(),
            )
        });
        if let Some(saved) = saved {
            if let Err(error) = history::save(&dir, &saved) {
                eprintln!("krang-desktop: the chat was not kept in the history: {error}");
            }
            self.recent = history::list(&dir);
        }
    }

    /// The open pane that holds a conversation from the history.
    fn pane_holding(&self, chat: &str) -> Option<u64> {
        self.panes.iter().find_map(|(id, pane)| match &pane.body {
            Body::Chat(held) if held.transcript.chat.as_deref() == Some(chat) => Some(*id),
            _ => None,
        })
    }

    /// Shows a conversation from the history: the pane that holds it if it
    /// is open, or else a new tab. Its next message resumes the agent's own
    /// session.
    fn reopen(&mut self, chat: &str) -> Task<Message> {
        if let Some((id, index)) = self
            .pane_holding(chat)
            .and_then(|id| Some((id, self.tab_of(id)?)))
        {
            self.active = index;
            let tab = &mut self.tabs[index];
            tab.focus = tab
                .grid
                .iter()
                .find(|(_, known)| **known == id)
                .map(|(pane, _)| *pane);
            self.save();
            return self.show_tab();
        }
        let saved = self
            .state_dir
            .as_deref()
            .and_then(|dir| history::load(dir, chat));
        let Some(saved) = saved else {
            return self.say(String::from("That chat is no longer in the history"));
        };
        let mut spec = saved.pane();
        if let PaneKind::Chat { transcript, .. } = &mut spec.kind {
            transcript.chat = Some(saved.id.clone());
        }
        // The tab goes under the project whose folder the chat ran in, or
        // for a chat in a worktree of its own, the project it was kept with.
        let folder = saved.directory.as_deref();
        let known = || self.projects.list.iter().map(|known| known.path.as_str());
        let project = known().find(|path| Some(*path) == folder).or_else(|| {
            let linked = worktree::checkout(&layout::expand_home(folder?))?.linked;
            let named = |path: &&str| saved.project.as_deref() == Some(&registry::name_of(path));
            known().find(named).filter(|_| linked)
        });
        let (tab, task) = self.build_tab(TabSpec {
            title: saved.title.clone(),
            named: false,
            tree: Tree::Pane(spec),
            focus: Some(0),
            maximized: false,
            project: project.map(str::to_string),
        });
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.save();
        Task::batch([task, self.show_tab()])
    }

    /// The newest conversations that are not open, for the rail: the shown
    /// tab's project first when it has one.
    fn recent_chats(&self) -> Vec<&history::Entry> {
        let project = self.tab().project.as_deref().map(registry::name_of);
        let closed = |entry: &&history::Entry| self.pane_holding(&entry.id).is_none();
        // At Home, the chats that had no project. A project has its own.
        let here = |entry: &&history::Entry| entry.project == project;
        // At Home, the side of the switch. A project's are all listed.
        let side = |entry: &&history::Entry| {
            project.is_some() || self.on_side(Some(self.entry_side(entry)))
        };
        self.recent
            .iter()
            .filter(closed)
            .filter(here)
            .filter(side)
            .take(RECENT_CHATS)
            .collect()
    }

    fn project(&mut self, message: ProjectMessage) -> Task<Message> {
        match message {
            ProjectMessage::Open(path) => return self.open_project(&path),
            ProjectMessage::Favourite(path) => {
                self.projects.toggle_favourite(&path);
                self.save_projects();
            }
            ProjectMessage::Query(query) => {
                if let Some(switcher) = self.switcher.as_mut() {
                    switcher.query = query;
                    switcher.filter();
                }
            }
            ProjectMessage::Pick(path) => {
                let chosen = self.switcher.take().and_then(|switcher| switcher.chosen());
                self.sync_web();
                return match path.or(chosen) {
                    Some(path) => self.open_project(&path),
                    None => self.focus_task(),
                };
            }
        }
        Task::none()
    }

    fn new_tab(&mut self, kind: NewPane) -> Task<Message> {
        self.open_tab(self.new_tab_spec(kind))
    }

    /// Adds a tab at the end and shows it.
    fn open_tab(&mut self, spec: TabSpec) -> Task<Message> {
        let (tab, task) = self.build_tab(spec);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.save();
        Task::batch([task, self.show_tab()])
    }

    /// Starts typing a tab's name in place, with the name it shows now.
    fn start_rename(&mut self, index: usize) -> Task<Message> {
        let Some(tab) = self.tabs.get(index) else {
            return Task::none();
        };
        self.tab_drag = None;
        self.renaming = Some((index, self.tab_name(tab)));
        Task::batch([
            iced::widget::operation::focus(RENAME_INPUT),
            iced::widget::operation::select_all(RENAME_INPUT),
        ])
    }

    /// Takes the typed name. An empty name gives the tab back to its panes:
    /// it shows the focused pane's title again.
    fn finish_rename(&mut self) {
        let Some((index, name)) = self.renaming.take() else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let name = name.trim();
        tab.named = !name.is_empty();
        if tab.named {
            tab.title = name.to_string();
        }
        self.save();
    }

    fn move_tab(&mut self, by: i32) -> Task<Message> {
        if let Some(target) = tabs::neighbour(self.tabs.len(), self.active, by) {
            self.active = tabs::reorder(&mut self.tabs, self.active, self.active, target);
            self.save();
        }
        self.focus_task()
    }

    /// Writes the shown tab to the layouts folder, where `--layout <name>`
    /// finds it.
    fn save_layout(&mut self) -> Task<Message> {
        let saved = self
            .workspace()
            .tabs
            .into_iter()
            .nth(self.active)
            .ok_or_else(|| String::from("the tab has no panes"))
            .and_then(|mut tab| {
                tab.title = self.tab_name(self.tab());
                let text = layout::write_layout(&tab)?;
                let dir = self
                    .state_dir
                    .as_deref()
                    .ok_or_else(|| String::from("there is no folder to save in"))?;
                store::save_layout(dir, &tab.title, &text).map_err(|error| error.to_string())
            });
        let said = match saved {
            Ok(file) => format!("Saved the layout to {}", style::tilde(&file)),
            Err(error) => format!("Could not save the layout: {error}"),
        };
        Task::batch([self.say(said), self.focus_task()])
    }

    /// Shows a line about what just happened, for a few seconds.
    /// The folder of edits kept when their pane closed unsaved.
    fn open_rescued(&mut self) -> Task<Message> {
        let Some((folder, _)) = self.state_dir.as_deref().and_then(store::rescued) else {
            return self.say(String::from("There are no rescued edits."));
        };
        let kind = PaneKind::Files {
            directory: Some(folder.to_string_lossy().into_owned()),
            expanded: Vec::new(),
            hidden: false,
        };
        self.open_tab(TabSpec {
            title: String::from("Rescued edits"),
            named: true,
            tree: Tree::Pane(PaneSpec { title: None, kind }),
            focus: Some(0),
            maximized: false,
            project: None,
        })
    }

    fn say(&mut self, notice: String) -> Task<Message> {
        self.notices += 1;
        let number = self.notices;
        self.notice = Some((number, notice));
        Task::perform(tokio::time::sleep(NOTICE_FOR), move |()| {
            Message::NoticeExpired(number)
        })
    }

    fn cycle_pane(&mut self, by: i32) -> Task<Message> {
        let tab = self.tab();
        let order = leaf_panes(tab.grid.layout());
        if order.is_empty() {
            return Task::none();
        }
        let current = tab
            .focus
            .and_then(|focus| order.iter().position(|pane| *pane == focus))
            .unwrap_or(0);
        let next = order[(current as i32 + by).rem_euclid(order.len() as i32) as usize];
        if self.tab().grid.maximized().is_some() {
            self.tab_mut().grid.maximize(next);
        }
        self.focus(next)
    }

    fn store_saved(&mut self, root: &PathBuf, saved: Option<(String, String)>) {
        // The editor also opens files that are not notes, as plain text.
        // Only a note belongs in the vault's index.
        if let (Some((path, text)), Some(Some(index))) = (saved, self.vaults.get_mut(root))
            && path.ends_with(".md")
        {
            index.update(&path, text);
        }
    }

    fn with_editor(
        &mut self,
        f: impl FnOnce(&mut EditorPane, u64, Option<&Index>) -> Task<Message>,
    ) -> Task<Message> {
        let Some(id) = self.focused_id() else {
            return Task::none();
        };
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let index = self.vaults.get(&editor.root).and_then(Option::as_ref);
        f(editor, id, index)
    }

    fn shortcut(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Escape => {
                if self.renaming.take().is_some() {
                    return self.focus_task();
                }
                if self.palette.take().is_some()
                    || self.switcher.take().is_some()
                    || self.search.take().is_some()
                {
                    self.sync_web();
                    return self.focus_task();
                }
                if let Some(id) = self.finding_chat() {
                    return self.chat(id, ChatMessage::Find(chat::FindMessage::Close));
                }
                return self.with_editor(|editor, _, _| {
                    editor.escape();
                    Task::none()
                });
            }
            Action::Palette => {
                if self.palette.take().is_some() {
                    self.sync_web();
                    return self.focus_task();
                }
                self.palette = Some(Palette::new(&self.available));
                self.sync_web();
                return iced::widget::operation::focus(PALETTE_INPUT);
            }
            Action::Projects => return self.open_switcher(),
            Action::SearchChats => return self.open_search(),
            Action::SwitchSide => return self.toggle_side(),
            Action::Sessions => return self.show_pinned(Pinned::Dashboard),
            Action::UrgentChat => {
                return self.sessions_message(sessions::SessionsMessage::Urgent);
            }
            Action::NewTab => return self.new_tab(NewPane::Terminal),
            Action::NewChat => return self.new_chat(),
            Action::Settings => {
                return self.bar_update(topbar::BarMessage::Toggle(topbar::Drawer::Settings));
            }
            Action::SplitRight => return self.split(NewPane::Terminal, false),
            Action::SplitDown => return self.split(NewPane::Terminal, true),
            Action::Magnify => {
                let tab = self.tab_mut();
                if tab.grid.maximized().is_some() {
                    tab.grid.restore();
                } else if let Some(focus) = tab.focus {
                    tab.grid.maximize(focus);
                }
                self.save();
                return self.show_tab();
            }
            Action::NextPane => return self.cycle_pane(1),
            Action::PreviousPane => return self.cycle_pane(-1),
            Action::NextTab | Action::PreviousTab => {
                // Within the place that is open: the tabs the rail lists.
                let here: Vec<usize> = (0..self.tabs.len())
                    .filter(|index| {
                        let tab = &self.tabs[*index];
                        *index == self.active
                            || tab.project == self.tab().project && self.on_side(self.tab_side(tab))
                    })
                    .collect();
                let by = if action == Action::NextTab { 1 } else { -1 };
                let at = here.iter().position(|index| *index == self.active);
                let next = (at.unwrap_or(0) as i32 + by).rem_euclid(here.len() as i32);
                self.active = here[next as usize];
                return self.show_tab();
            }
            Action::GoToTab(index) => {
                return self.go_to_place(index);
            }
            Action::ClosePane => {
                if let Some(id) = self.focused_id() {
                    return self.close_pane(id);
                }
            }
            Action::CloseTab => return self.close_tab(self.active),
            Action::FocusAddress => {
                if let Some(id) = self.focused_id().filter(|id| {
                    matches!(
                        self.panes.get(id).map(|pane| &pane.body),
                        Some(Body::Web(_))
                    )
                }) {
                    self.web.blur(id);
                    return iced::widget::operation::focus(WebPane::address_id(id));
                }
            }
            Action::Reload => {
                self.catch_up();
                if let Some(id) = self.focused_id() {
                    self.web.reload(id);
                }
                return Task::batch([self.refresh_files(), self.refresh_documents()]);
            }
            Action::ToggleHidden => {
                if let Some(id) = self.focused_id() {
                    return self.files(id, FilesMessage::ToggleHidden);
                }
            }
            Action::Undo | Action::Redo => {
                return self.with_editor(|editor, id, _| editor.undo(id, action == Action::Redo));
            }
            Action::Find => {
                if let Some(id) = self.focused_chat() {
                    return self.chat(id, ChatMessage::Find(chat::FindMessage::Open));
                }
                return self.with_editor(|editor, id, _| editor.open_find(id));
            }
            Action::QuickSwitcher => {
                let editing = self
                    .focused_id()
                    .and_then(|id| self.panes.get(&id))
                    .is_some_and(|pane| matches!(pane.body, Body::Editor(_)));
                if !editing && self.tab().project.is_some() {
                    return self.open_documents(true);
                }
                return self.with_editor(|editor, id, index| editor.open_switcher(id, index));
            }
            Action::VaultSearch => return self.with_editor(|editor, id, _| editor.open_search(id)),
            Action::TogglePreview => {
                return self.with_editor(|editor, _, _| {
                    editor.toggle_preview();
                    Task::none()
                });
            }
            Action::Save => {
                let Some(id) = self.focused_id() else {
                    return Task::none();
                };
                if let Some(Pane {
                    body: Body::Editor(editor),
                    ..
                }) = self.panes.get_mut(&id)
                {
                    let root = editor.root.clone();
                    let saved = editor.save_now();
                    self.store_saved(&root, saved);
                }
            }
            Action::FollowLink => {
                let Some(id) = self.focused_id() else {
                    return Task::none();
                };
                if let Some(Pane {
                    body: Body::Editor(editor),
                    ..
                }) = self.panes.get(&id)
                    && let Some(target) = editor.link_at_cursor()
                {
                    return self.follow(id, &target);
                }
            }
        }
        Task::none()
    }

    /// Opens the note a wikilink names, creating it when it does not exist.
    fn follow(&mut self, id: u64, target: &str) -> Task<Message> {
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let root = editor.root.clone();
        let Some(Some(index)) = self.vaults.get_mut(&root) else {
            return Task::none();
        };
        let path = match index.resolve(target) {
            Some(note) => note.path.clone(),
            None if index.shelf.is_some() => {
                return self.say(format!("No document named {target}"));
            }
            None => {
                let name = target
                    .trim()
                    .trim_end_matches(".md")
                    .replace(['\\', ':'], "-");
                if name.is_empty() || name.split('/').any(|part| part == ".." || part.is_empty()) {
                    return Task::none();
                }
                let path = format!("{name}.md");
                let file = root.join(&path);
                if let Some(parent) = file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let text = format!("# {}\n", name.rsplit('/').next().unwrap_or(&name));
                if std::fs::write(&file, &text).is_err() {
                    return Task::none();
                }
                index.update(&path, text);
                path
            }
        };
        let index = self.vaults.get(&root).and_then(Option::as_ref);
        let (task, saved) = editor.update(id, EditorMessage::Open(path), index);
        self.store_saved(&root, saved);
        self.refresh_trees(&root);
        Task::batch([
            task,
            iced::widget::operation::focus(EditorPane::editor_id(id)),
        ])
    }

    fn refresh_trees(&mut self, root: &PathBuf) {
        let Some(Some(index)) = self.vaults.get(root) else {
            return;
        };
        for pane in self.panes.values_mut() {
            if let Body::Editor(editor) = &mut pane.body
                && &editor.root == root
            {
                editor.sync_tree(index);
            }
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.breaks.holds(&message) {
            return Task::none();
        }
        let task = self.handle(message);
        self.hold_chats();
        self.sync_web();
        self.mark_seen();
        self.mark_permits();
        self.mark_commands();
        self.note_native();
        if let Some(tool) = &self.tool {
            tool.cover(self.breaks.blocking());
        }
        self.note_running();
        self.live = self.sessions();
        self.show_in_menu_bar();
        self.watch_alerts();
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowReady(id, parent) => {
                self.window = Some(id);
                if let Some(parent) = parent {
                    self.web.set_parent(parent);
                    for id in self.panes.keys().copied().collect::<Vec<_>>() {
                        self.place_web(id);
                    }
                }
            }
            Message::CloseRequested(id) => {
                self.shut();
                return window::close(id);
            }
            Message::Quit => self.shut(),
            Message::Shortcut(action) => return self.shortcut(action),
            Message::Term(TermEvent { id, event, call }) => {
                if let TermSignal::Bell = event {
                    return self.terminal_called(id, call);
                }
                let visible = self.is_visible(id);
                let Some(Pane {
                    body: Body::Terminal(terminal),
                    ..
                }) = self.panes.get_mut(&id)
                else {
                    return Task::none();
                };
                match event {
                    TermSignal::Wakeup => {
                        if let Some(session) = terminal.session.as_mut() {
                            session.wakeup(visible);
                        }
                        if let Some(selftest) = self.selftest.as_mut() {
                            return selftest.terminal_output(id, terminal);
                        }
                    }
                    TermSignal::Title(title) => terminal.title = Some(title),
                    TermSignal::ResetTitle => terminal.title = None,
                    TermSignal::PtyWrite(text) => {
                        if let Some(session) = &terminal.session {
                            session.write(text.into_bytes());
                        }
                    }
                    TermSignal::ClipboardStore(_, text) => return iced::clipboard::write(text),
                    TermSignal::Exit | TermSignal::ChildExit(_) => {
                        terminal.session = None;
                        return self.close_pane(id);
                    }
                    _ => {}
                }
            }
            Message::Terminal(id, input) => return self.terminal_input(id, input),
            Message::RestartTerminal(id) => {
                let size = default_size();
                let env = self.tool_env(id);
                if let Some(Pane {
                    body: Body::Terminal(terminal),
                    ..
                }) = self.panes.get_mut(&id)
                {
                    *terminal = TerminalPane::start(
                        id,
                        terminal.start_directory.clone(),
                        size,
                        &self.term_sender,
                        &[],
                        self.mode,
                        env,
                    );
                }
            }
            Message::Run(event) => {
                let pane = event.pane;
                if let Some(Body::Compare(compare)) =
                    self.panes.get_mut(&pane).map(|pane| &mut pane.body)
                {
                    let task = compare.receive(pane, event, &self.run_sender);
                    self.note_running();
                    return task;
                }
                if let Some(Pane {
                    body: Body::Chat(chat),
                    ..
                }) = self.panes.get_mut(&pane)
                {
                    // The transcript is anchored to its newest line, so it
                    // follows a reply as it streams unless the reader has
                    // scrolled back.
                    if chat.receive(event) {
                        self.note_turn_end(pane);
                        self.keep_chat(pane);
                        self.catch_up();
                        self.save();
                        for pane in self.panes.values_mut() {
                            if let Body::Usage(usage) = &mut pane.body {
                                usage.refresh();
                            }
                        }
                        // A finished turn may have claimed or submitted an issue.
                        let ids: Vec<u64> = self.panes.keys().copied().collect();
                        let again: Vec<Task<Message>> = ids
                            .into_iter()
                            .map(|id| match self.panes.get(&id).map(|pane| &pane.body) {
                                Some(Body::Dashboard(_)) => {
                                    self.dashboard(id, DashboardMessage::TurnEnded)
                                }
                                // It may have proposed a node too.
                                Some(Body::Graph(_)) => {
                                    self.graph(id, graph::GraphMessage::Refresh)
                                }
                                _ => self.work(id, WorkMessage::Refresh),
                            })
                            .collect();
                        return Task::batch(again);
                    }
                }
            }
            Message::Chat(id, message) => return self.chat(id, message),
            Message::WebEvent(event) => return self.web_event(event),
            Message::Web(id, message) => return self.web_message(id, message),
            Message::WebPump => host::pump(),
            Message::Editor(id, message) => return self.editor(id, message),
            Message::Files(id, message) => return self.files(id, message),
            Message::Work(id, message) => return self.work(id, message),
            Message::Graph(id, message) => return self.graph(id, message),
            Message::Reviews(id, message) => return self.reviews(id, message),
            Message::Preview(id, message) => return self.preview(id, message),
            Message::Reopen(chat) => return self.reopen(&chat),
            Message::Search(message) => return self.search_update(message),
            Message::Pinned(pinned) => return self.show_pinned(pinned),
            Message::Side(side) => return self.switch_side(side),
            Message::WindowFocus(focused) => {
                self.window_focused = focused;
                if focused {
                    self.catch_up();
                }
            }
            Message::Tool(call) if matches!(call.request.command, kd::Command::Permit { .. }) => {
                self.permit(call);
            }
            Message::Tool(call) if call.request.command.waits_for_person() => {
                self.hold_command(call);
            }
            Message::ShowPreview => return self.show_preview(),
            Message::PreviewBoth => return self.preview_both(),
            Message::PreviewBothFound(tools) => return self.preview_both_found(&tools),
            Message::RunAnswer(answer) => return self.answer_command(answer),
            Message::Compare(id, message) => {
                if let Some(Body::Compare(compare)) =
                    self.panes.get_mut(&id).map(|pane| &mut pane.body)
                {
                    let task = compare.update(id, message, &self.run_sender);
                    self.note_running();
                    return task;
                }
            }
            Message::Worktrees(id, message) => return self.worktrees(id, message),
            Message::ShowWorktrees(from) => return self.show_worktrees(from),
            Message::Plugins(id, message) => {
                if let Some(Body::Plugins(plugins)) =
                    self.panes.get_mut(&id).map(|pane| &mut pane.body)
                {
                    return plugins.update(id, message);
                }
            }
            Message::Usage(id, message) => {
                if let Some(Body::Usage(usage)) = self.panes.get_mut(&id).map(|pane| &mut pane.body)
                {
                    return usage.update(id, message);
                }
            }
            Message::Worklog(id, message) => {
                if let Some(Body::Worklog(worklog)) =
                    self.panes.get_mut(&id).map(|pane| &mut pane.body)
                {
                    let task = worklog.update(id, message);
                    // The pane may have started or stopped the timer.
                    self.breaks.reload();
                    return task;
                }
            }
            Message::Calendar(id, message) => {
                if let Some(Body::Calendar(calendar)) =
                    self.panes.get_mut(&id).map(|pane| &mut pane.body)
                {
                    return calendar.update(id, message);
                }
            }
            Message::Break(message) => return self.rest(message),
            Message::WorklogTick => {
                let mut tasks = Vec::new();
                for (id, pane) in &mut self.panes {
                    if let Body::Worklog(worklog) = &mut pane.body {
                        tasks.push(worklog.update(*id, worklog::WorklogMessage::Tick));
                    } else if let Body::Calendar(calendar) = &mut pane.body {
                        tasks.push(calendar.update(*id, calendar::CalendarMessage::Tick));
                    }
                }
                return Task::batch(tasks);
            }
            Message::Dashboard(id, message) => return self.dashboard(id, message),
            Message::Sessions(message) => return self.sessions_message(message),
            Message::Tool(call) => {
                let (response, task) =
                    self.run_tool(call.request.pane, call.request.command.clone());
                call.answer(response);
                return task;
            }
            Message::Nav(nav) => {
                if self.palette.is_none()
                    && self.switcher.is_none()
                    && self.renaming.is_none()
                    && let Some(id) = self.focused_id()
                {
                    return self.files_nav(id, nav);
                }
            }
            Message::VaultOpened(root, slot) => {
                let index = slot.lock().ok().and_then(|mut slot| slot.take());
                if let Some(index) = index {
                    self.vaults.insert(root.clone(), Some(index));
                    self.refresh_trees(&root);
                    if let Some(selftest) = self.selftest.as_mut() {
                        return selftest.vault_opened();
                    }
                }
            }
            Message::PaneAction(id, action) => {
                let pane = self
                    .tab()
                    .grid
                    .iter()
                    .find(|(_, known)| **known == id)
                    .map(|(pane, _)| *pane);
                if let Some(pane) = pane {
                    self.tab_mut().focus = Some(pane);
                    return self.shortcut(action);
                }
            }
            Message::SystemTheme(system) => self.set_mode(Mode::choose(self.theme_setting, system)),
            Message::Resized(size) => self.width = size.width,
            Message::PaneClicked(pane) => {
                self.finish_rename();
                if self.tab().focus != Some(pane) {
                    return self.focus(pane);
                }
            }
            Message::PaneResized(pane_grid::ResizeEvent { split, ratio }) => {
                self.tab_mut().grid.resize(split, ratio);
                self.save();
            }
            Message::PaneDragged(pane_grid::DragEvent::Dropped { pane, target }) => {
                self.tab_mut().grid.drop(pane, target);
                self.save();
            }
            Message::PaneDragged(_) => {}
            Message::ClosePane(id) => return self.close_pane(id),
            Message::SelectTab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    return self.show_tab();
                }
            }
            Message::CloseTab(index) => {
                self.renaming = None;
                return self.close_tab(index);
            }
            Message::TabPressed(index) => {
                if self.renaming.as_ref().is_some_and(|(tab, _)| *tab == index) {
                    return Task::none();
                }
                self.finish_rename();
                if index < self.tabs.len() {
                    self.tab_drag = Some(index);
                    self.active = index;
                    return self.show_tab();
                }
            }
            Message::TabEntered(index) => {
                self.tab_hover = Some(index);
                if let Some(held) = self.tab_drag
                    && held != index
                    && index < self.tabs.len()
                {
                    self.active = tabs::reorder(&mut self.tabs, self.active, held, index);
                    self.tab_drag = Some(index);
                }
            }
            Message::TabExited(index) => {
                if self.tab_hover == Some(index) {
                    self.tab_hover = None;
                }
            }
            Message::TabReleased => {
                if self.tab_drag.take().is_some() {
                    self.save();
                }
            }
            Message::RenameTab(index) => return self.start_rename(index),
            Message::RenameDraft(draft) => {
                if let Some((_, name)) = self.renaming.as_mut() {
                    *name = draft;
                }
            }
            Message::RenameDone => {
                self.finish_rename();
                return self.focus_task();
            }
            Message::NoticeExpired(number) => {
                if self
                    .notice
                    .as_ref()
                    .is_some_and(|(known, _)| *known == number)
                {
                    self.notice = None;
                }
            }
            Message::PaletteQuery(query) => {
                if let Some(palette) = self.palette.as_mut() {
                    palette.query = query;
                    palette.filter();
                }
            }
            Message::PaletteRun(command) => {
                let command = command.or_else(|| self.palette.as_ref().and_then(Palette::chosen));
                self.palette = None;
                self.sync_web();
                return match command {
                    Some(Command::Add(kind, down)) => self.split(kind, down),
                    Some(Command::NewTab(kind)) => self.new_tab(kind),
                    Some(Command::ClosePane) => self.shortcut(Action::ClosePane),
                    Some(Command::CloseTab) => self.shortcut(Action::CloseTab),
                    Some(Command::Magnify) => self.shortcut(Action::Magnify),
                    Some(Command::RefreshFiles) => self.refresh_files(),
                    Some(Command::ToggleHidden) => self.shortcut(Action::ToggleHidden),
                    Some(Command::RenameTab) => self.start_rename(self.active),
                    Some(Command::MoveTabLeft) => self.move_tab(-1),
                    Some(Command::MoveTabRight) => self.move_tab(1),
                    Some(Command::SaveLayout) => self.save_layout(),
                    Some(Command::OpenProject) => self.open_switcher(),
                    Some(Command::NewChat) => self.shortcut(Action::NewChat),
                    Some(Command::SearchChats) => self.open_search(),
                    Some(Command::Settings) => self.shortcut(Action::Settings),
                    Some(Command::Show(pinned)) => self.update(Message::Pinned(pinned)),
                    Some(Command::OpenDocument) => self.open_documents(true),
                    Some(Command::RescuedEdits) => self.open_rescued(),
                    Some(Command::PreviewBoth) => self.preview_both(),
                    Some(Command::Side(side)) => self.switch_side(side),
                    Some(Command::Worktrees) => self.show_worktrees(None),
                    None => self.focus_task(),
                };
            }
            Message::Step(by) => {
                if let Some(search) = self.search.as_mut() {
                    return search.step(by);
                }
                if let Some(id) = self.finding_chat() {
                    return self.find_step(id, by);
                }
                if let Some(palette) = self.palette.as_mut() {
                    palette.step(by);
                } else if let Some(switcher) = self.switcher.as_mut() {
                    switcher.step(by);
                } else if let Some(id) = self.focused_id()
                    && matches!(
                        self.panes.get(&id).map(|pane| &pane.body),
                        Some(Body::Editor(_))
                    )
                {
                    return self.editor(id, EditorMessage::SwitcherMove(by));
                } else if self.renaming.is_none()
                    && let Some(id) = self.focused_id()
                {
                    return self.files_nav(id, if by < 0 { Nav::Up } else { Nav::Down });
                }
            }
            Message::Project(message) => return self.project(message),
            Message::Rail(message) => return self.rail_update(message),
            Message::Group(message) => return self.group_update(message),
            Message::Bar(message) => return self.bar_update(message),
            Message::Settings(message) => return self.settings(message),
            Message::Imported(said) => {
                self.importing = false;
                self.import_said = Some(match said {
                    Ok(said) | Err(said) => said,
                });
                if let Some(dir) = &self.state_dir {
                    self.recent = history::list(dir);
                }
            }
            Message::Billing(message) => return self.billing_update(message),
            Message::Documents => return self.open_documents(false),
            Message::Frame(at) => {
                if let Some(selftest) = self.selftest.as_mut() {
                    return selftest.frame(at);
                }
            }
            Message::SelfTest(step) => return selftest::step(self, step),
        }
        Task::none()
    }

    fn terminal_input(&mut self, id: u64, input: Input) -> Task<Message> {
        self.terminal_answered(id, &input);
        if let Input::Focus = input {
            let pane = self
                .tab()
                .grid
                .iter()
                .find(|(_, known)| **known == id)
                .map(|(pane, _)| *pane);
            return pane.map_or_else(Task::none, |pane| self.focus(pane));
        }
        let Some(Pane {
            body:
                Body::Terminal(TerminalPane {
                    session: Some(session),
                    ..
                }),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        match input {
            Input::Bytes(bytes) => session.type_bytes(bytes),
            Input::Resize(size) => session.resize(size),
            Input::Scroll(lines) => session.scroll(lines),
            Input::Select {
                kind,
                line,
                column,
                right_half,
            } => session.select(kind, line, column, right_half),
            Input::ExtendSelection {
                line,
                column,
                right_half,
            } => session.extend_selection(line, column, right_half),
            Input::ClearSelection => session.clear_selection(),
            Input::Copy => {
                if let Some(text) = session.selection_text() {
                    return iced::clipboard::write(text);
                }
            }
            Input::Paste(text) => {
                let bytes = crate::term::input::encode_paste(&text, session.mode());
                session.type_bytes(bytes);
            }
            Input::OpenLink(url) => return self.open_address(id, &url),
            Input::OpenPath(found) => return self.open_found(id, &found),
            Input::Focus => {}
        }
        Task::none()
    }

    /// Opens a new chat on another agent beside this one, with a brief of
    /// this chat typed in and not sent: the person reads what will leave
    /// for the other provider, then presses Send. The old chat stays.
    fn hand_off(&mut self, id: u64, to: crate::chat::Agent) -> Task<Message> {
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get(&id)
        else {
            return Task::none();
        };
        let (from, local_only) = (chat.agent, chat.local_only);
        let here = crate::chat::harness::runs_on_this_machine;
        if chat.is_running() || !handoff::allowed(from, to, &self.available, local_only, here) {
            return self.say(format!("This chat cannot go to {}", to.label()));
        }
        let directory = chat.directory.clone();
        let Some(brief) = handoff::compose(
            &chat.transcript,
            from,
            to,
            directory.as_deref(),
            handoff::DEFAULT_LIMIT,
        ) else {
            return Task::none();
        };
        let old_title = self.pane_title(id);
        let opened = self.next_id;
        let spec = PaneSpec {
            title: Some(handoff::title(from, to, old_title.as_deref())),
            kind: PaneKind::Chat {
                agent: to,
                directory,
                mode: crate::chat::Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(false),
                draft: String::new(),
            },
        };
        let task = self.split_beside(id, spec, false, true);
        if let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&opened)
        {
            if local_only {
                chat.keep_local();
            }
            chat.draft = iced::widget::text_editor::Content::with_text(&brief.text);
        }
        if let Some(dir) = self.state_dir.clone() {
            let record = handoff::Record::of(from, to, ledger::now_seconds(), &brief);
            let _ = handoff::append(&dir, &record);
        }
        let told = self.say(format!(
            "A new {} chat starts from a brief of this one. Read it, then send.",
            to.label()
        ));
        Task::batch([task, told])
    }

    /// Starts a new chat beside an imported one, with a short summary of
    /// it in the message box. Nothing is sent until the person sends it.
    /// A chat held to this Mac carries on held, on an agent that runs here.
    fn continue_imported(&mut self, id: u64) -> Task<Message> {
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get(&id)
        else {
            return Task::none();
        };
        let Some(origin) = chat.transcript.origin.as_deref().cloned() else {
            return Task::none();
        };
        let local_only = chat.local_only;
        let kept = chat
            .transcript
            .chat
            .clone()
            .zip(self.state_dir.clone())
            .and_then(|(chat, dir)| history::load(&dir, &chat));
        let Some(kept) = kept else {
            return self.say(String::from("That chat is no longer in the history"));
        };
        let draft = import::carry::summary(
            &kept.title,
            &kept.id,
            &origin,
            kept.created,
            kept.updated,
            &chat.transcript,
        );
        // The folder only when it is there: a personal domain's folder may
        // not exist yet, and the chat then gets a folder of its own.
        let directory = kept
            .directory
            .clone()
            .filter(|folder| std::path::Path::new(folder).is_dir())
            .or_else(|| self.chat_folder(None));
        let here = crate::chat::harness::runs_on_this_machine;
        let agent = match local_only {
            true => self
                .available
                .iter()
                .copied()
                .find(|agent| agent.has_tools() && here(*agent))
                .unwrap_or(crate::chat::Agent::Local),
            false => crate::chat::harness::preferred(&self.available),
        };
        let opened = self.next_id;
        let spec = PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent,
                directory,
                mode: crate::chat::Mode::ReadOnly,
                trusted: false,
                transcript: Default::default(),
                model: None,
                local_only: Some(local_only),
                draft: draft.clone(),
            },
        };
        let task = self.split_beside(id, spec, false, true);
        if let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&opened)
        {
            if local_only {
                chat.stay_local();
            }
            chat.draft = iced::widget::text_editor::Content::with_text(&draft);
        }
        let told = self.say(String::from(
            "A new chat starts from a short summary of this one. Read it, then send.",
        ));
        Task::batch([task, told])
    }

    fn chat(&mut self, id: u64, message: ChatMessage) -> Task<Message> {
        if let ChatMessage::OwnCopy(message) = message {
            return self.chat_copy(id, message);
        }
        let run = self.next_id;
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        match message {
            // What waits for its worktree is sent as it was written.
            ChatMessage::Draft(action) if chat.is_making_copy() && action.is_edit() => {}
            ChatMessage::Draft(action) => chat.draft.perform(action),
            // Handled above.
            ChatMessage::OwnCopy(_) => {}
            ChatMessage::HandOff(to) => return self.hand_off(id, to),
            ChatMessage::Continue => return self.continue_imported(id),
            ChatMessage::Pick(to) if !chat.can_switch_agent() => {
                chat.pick(to);
                return self.hand_off(id, to);
            }
            ChatMessage::Pick(to) => chat.pick(to),
            ChatMessage::Agents => {
                if chat.toggle_choosing() {
                    chat.read_standing(self.state_dir.as_deref(), usage::now());
                    return ask_allowance(id, self.available.clone());
                }
            }
            ChatMessage::Allowance => {
                chat.read_standing(self.state_dir.as_deref(), usage::now());
            }
            ChatMessage::NoteDismiss(number) => chat.dismiss_note(number),
            ChatMessage::Find(find) => return chat.find(id, find),
            ChatMessage::Send | ChatMessage::Retry | ChatMessage::NoteSend(_) => {
                if let Some(making) = chat.hold_for_copy(id, &message) {
                    return making;
                }
                self.next_id += 1;
                chat.private = self.listed.private(self.state_dir.as_deref());
                let link = self
                    .tool
                    .as_ref()
                    .filter(|_| chat.agent.takes_kd())
                    .and_then(|tool| tool.agent_link(id, chat.mode == crate::chat::Mode::ReadOnly));
                match message {
                    ChatMessage::NoteSend(number) => {
                        chat.send_note(number, id, run, link, &self.run_sender);
                    }
                    ChatMessage::Retry => chat.retry(id, run, link, &self.run_sender),
                    _ => chat.send(id, run, link, &self.run_sender),
                }
                self.save();
                return iced::advanced::widget::operate(scroll::to_newest(
                    ChatPane::transcript_id(id),
                ));
            }
            ChatMessage::Stop => {
                chat.stop();
                self.save();
            }
            ChatMessage::Permit { number, allow } => {
                chat.answer(number, allow);
                self.save();
            }
            ChatMessage::ToggleMode => {
                chat.mode = match chat.mode {
                    crate::chat::Mode::ReadOnly => crate::chat::Mode::Edit,
                    crate::chat::Mode::Edit => crate::chat::Mode::ReadOnly,
                };
                self.save();
            }
            ChatMessage::Trust => {
                chat.trusted = true;
                self.save();
            }
            ChatMessage::NextAgent => {
                chat.next_agent();
                self.save();
            }
            ChatMessage::NextModel => {
                chat.next_model();
                self.save();
            }
            ChatMessage::RefreshModels => {
                if chat.begin_refresh() {
                    return Task::perform(
                        async {
                            tokio::task::spawn_blocking(crate::chat::local::installed_models)
                                .await
                                .unwrap_or_else(|error| {
                                    Err(format!("The model check stopped: {error}"))
                                })
                        },
                        move |found| Message::Chat(id, ChatMessage::ModelsFound(found)),
                    );
                }
            }
            ChatMessage::ModelsFound(found) => chat.models_found(found),
            ChatMessage::Link(url) if url.starts_with(import::carry::LINK_SCHEME) => {
                return self.reopen(&url[import::carry::LINK_SCHEME.len()..]);
            }
            ChatMessage::Link(url) => match file_link(&url) {
                Some(found) => return self.open_found(id, &found),
                None => return self.open_address(id, &url),
            },
            ChatMessage::Copy(copied) => {
                return Task::batch([
                    iced::clipboard::write(copied),
                    self.say(String::from("Copied")),
                ]);
            }
        }
        Task::none()
    }

    fn web_event(&mut self, event: WebEvent) -> Task<Message> {
        let pane = match &event {
            WebEvent::Loading { pane, .. }
            | WebEvent::Loaded { pane, .. }
            | WebEvent::Title { pane, .. }
            | WebEvent::Shortcut { pane, .. } => *pane,
            WebEvent::Focused(pane) => *pane,
        };
        let history = self.web.history(pane);
        if let Some(selftest) = self.selftest.as_mut() {
            selftest.web_event(&event);
        }
        let Some(Pane {
            body: Body::Web(web),
            ..
        }) = self.panes.get_mut(&pane)
        else {
            return Task::none();
        };
        match event {
            WebEvent::Loading { url, .. } => {
                web.loading = true;
                web.url = url;
                web.address = crate::web::address::display(&web.url);
            }
            WebEvent::Loaded { url, .. } => {
                web.loading = false;
                web.url = url;
                web.address = crate::web::address::display(&web.url);
                (web.can_back, web.can_forward) = history;
                self.save();
            }
            WebEvent::Title { title, .. } => web.title = Some(title),
            WebEvent::Focused(_) => {
                let target = self
                    .tab()
                    .grid
                    .iter()
                    .find(|(_, id)| **id == pane)
                    .map(|(pane, _)| *pane);
                if let Some(target) = target {
                    self.tab_mut().focus = Some(target);
                    return iced::widget::operation::focus(NOWHERE);
                }
            }
            WebEvent::Shortcut { key, shift, .. } => {
                if let Some(action) = shortcuts::web_action(&key, shift) {
                    return self.shortcut(action);
                }
            }
        }
        Task::none()
    }

    fn web_message(&mut self, id: u64, message: WebMessage) -> Task<Message> {
        let Some(Pane {
            body: Body::Web(web),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        match message {
            WebMessage::Address(address) => web.address = address,
            WebMessage::Go => match crate::web::address::resolve(&web.address) {
                Some(url) => {
                    web.url = url.clone();
                    web.error = None;
                    self.web.load(id, &url);
                    self.web.focus(id);
                }
                None => web.error = Some(format!("{} is not an address or a file", web.address)),
            },
            WebMessage::Back => self.web.back(id),
            WebMessage::Forward => self.web.forward(id),
            WebMessage::Reload => self.web.reload(id),
            WebMessage::Bounds(bounds) => {
                web.bounds = Some(bounds);
                self.place_web(id);
            }
        }
        Task::none()
    }

    /// Builds a pane's web view once the window and the pane's bounds are
    /// both known, then moves it there. The two arrive in either order.
    fn place_web(&mut self, id: u64) {
        let Some(Pane {
            body: Body::Web(web),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return;
        };
        let Some(bounds) = web.bounds else {
            return;
        };
        if !self.web.is_ready() {
            return;
        }
        if !self.web.has(id)
            && let Err(error) = self.web.create(id, &web.url)
        {
            web.error = Some(format!("The web view could not start: {error}"));
        }
        self.web.set_bounds(id, bounds);
    }

    fn editor(&mut self, id: u64, message: EditorMessage) -> Task<Message> {
        if let EditorMessage::Follow(target) = &message {
            let target = target.clone();
            return self.follow(id, &target);
        }
        if let EditorMessage::PreviewLink(url) = &message {
            let url = url.clone();
            return self.document_link(id, &url);
        }
        let page = match self.panes.get(&id).map(|pane| &pane.body) {
            Some(Body::Editor(editor)) => editor.chosen(&message),
            _ => None,
        };
        if let Some(page) = page.filter(|page| Kind::of(page).opens() == Opens::Web) {
            return self.document_chosen(id, &page);
        }
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        let root = editor.root.clone();
        let index = self.vaults.get(&root).and_then(Option::as_ref);
        let started = Instant::now();
        let is_action = matches!(message, EditorMessage::Action(_));
        let (task, saved) = editor.update(id, message, index);
        if is_action && let Some(selftest) = self.selftest.as_mut() {
            selftest.edited(started);
        }
        if saved.is_some() {
            self.store_saved(&root, saved);
            self.save();
        }
        task
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            self.previews(),
            Subscription::run_with(self.term_feed.clone(), feed::stream).map(Message::Term),
            Subscription::run_with(self.run_feed.clone(), feed::stream).map(Message::Run),
            Subscription::run_with(self.web_feed.clone(), feed::stream).map(Message::WebEvent),
            Subscription::run_with(self.tool_feed.clone(), feed::stream).map(Message::Tool),
            iced::event::listen_with(|event, status, _window| match event {
                iced::Event::Window(iced::window::Event::Focused) => {
                    Some(Message::WindowFocus(true))
                }
                iced::Event::Window(iced::window::Event::Unfocused) => {
                    Some(Message::WindowFocus(false))
                }
                event => key_message(&event, status),
            }),
            window::close_requests().map(Message::CloseRequested),
            window::resize_events().map(|(_, size)| Message::Resized(size)),
        ];
        if self.theme_setting.is_none() {
            subscriptions.push(iced::system::theme_changes().map(Message::SystemTheme));
        }
        let a_minute = std::time::Duration::from_secs(60);
        subscriptions
            .push(iced::time::every(a_minute).map(|_| Message::Bar(topbar::BarMessage::Look)));
        subscriptions.extend(self.review_keys());
        if self.rail_state.held {
            subscriptions.push(iced::event::listen_with(|event, _status, _window| {
                rail::held_message(&event)
            }));
        }
        if self.tab_drag.is_some() {
            // The pointer may come up anywhere, so the window listens for
            // it, and only while a tab is held.
            subscriptions.push(iced::event::listen_with(|event, _status, _window| {
                is_release(&event).then_some(Message::TabReleased)
            }));
        }
        if cfg!(target_os = "linux") && !self.web.is_empty() {
            // WebKitGTK only: see `host::pump`. macOS needs no timer.
            subscriptions.push(
                iced::time::every(std::time::Duration::from_millis(16)).map(|_| Message::WebPump),
            );
        }
        let dashboard = |pane: &Pane| matches!(pane.body, Body::Dashboard(_));
        if self.panes.values().any(dashboard) && !self.live.rows.is_empty() {
            // The sessions list writes each chat's time to the minute.
            let half_a_minute = std::time::Duration::from_secs(30);
            subscriptions.push(
                iced::time::every(half_a_minute)
                    .map(|_| Message::Sessions(sessions::SessionsMessage::Tick)),
            );
        }
        let worklog = |pane: &Pane| matches!(pane.body, Body::Worklog(_) | Body::Calendar(_));
        if self.panes.values().any(worklog) {
            // A running timer's length is drawn in minutes.
            let half_a_minute = std::time::Duration::from_secs(30);
            subscriptions.push(iced::time::every(half_a_minute).map(|_| Message::WorklogTick));
        }
        if let Some(every) = self.breaks.every() {
            let tick = |_| Message::Break(breaks::BreakMessage::Tick);
            subscriptions.push(iced::time::every(every).map(tick));
        }
        if self
            .selftest
            .as_ref()
            .is_some_and(selftest::SelfTest::wants_frames)
        {
            subscriptions.push(iced::event::listen_raw(
                |event, _status, _window| match event {
                    iced::Event::Window(window::Event::RedrawRequested(at)) => {
                        Some(Message::Frame(at))
                    }
                    _ => None,
                },
            ));
        }
        Subscription::batch(subscriptions)
    }

    /// What a pane's status line says: its kind, what it is working on, and
    /// a short note at the right.
    fn pane_status(&self, id: u64) -> (&'static str, String, String) {
        let Some(pane) = self.panes.get(&id) else {
            return ("", String::new(), String::new());
        };
        let (kind, context, note) = match &pane.body {
            Body::Terminal(terminal) => (
                "Terminal",
                {
                    let place = terminal
                        .working_directory()
                        .map(|directory| style::tilde(&directory))
                        .or_else(|| terminal.title.clone())
                        .unwrap_or_default();
                    match &terminal.called {
                        Some(called) => alerts::context_words(called, &place),
                        None => place,
                    }
                },
                TerminalPane::shell_name(),
            ),
            Body::Editor(editor) => (
                "Editor",
                match &editor.path {
                    Some(path) => format!("{path}{}", if editor.dirty { " •" } else { "" }),
                    None => String::from("No note open"),
                },
                editor.title_of_vault(),
            ),
            Body::Web(web) => (
                "Web",
                web.title
                    .clone()
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| web.address.clone()),
                String::from(if web.loading { "Loading" } else { "" }),
            ),
            Body::Files(files) => (
                "Files",
                style::tilde(files.tree.root()),
                files.status_note(),
            ),
            Body::Chat(chat) => (
                "Chat",
                match &pane.title {
                    // A name of its own leaves room for the folder's only.
                    Some(title) => format!("{title}, {}", chat.workplace(true)),
                    None => {
                        let agent = chat.agent.label();
                        let whole = format!("{agent}, {}", chat.workplace(false));
                        match whole.chars().count() > measure::CONTEXT_CHARS {
                            true => format!("{agent}, {}", chat.workplace(true)),
                            false => whole,
                        }
                    }
                },
                chat.status_note(),
            ),
            Body::Work(work) => ("Work", work.context(), work.status_note()),
            Body::Graph(graph) => ("Graph", graph.context(), graph.status_note()),
            Body::Reviews(reviews) => (
                "Reviews",
                String::from("local branches and pull requests"),
                reviews.status_note(),
            ),
            Body::Dashboard(dashboard) => {
                ("Dashboard", dashboard.context(), dashboard.status_note())
            }
            Body::Calendar(calendar) => (
                "Calendar",
                String::from("your calendars, hours and plan"),
                calendar.status_note(),
            ),
            Body::Worklog(worklog) => ("Worklog", worklog.context(), worklog.status_note()),
            Body::Preview(preview) => ("Preview", preview.context(), preview.status_note()),
            Body::Plugins(plugins) => (
                "Plugins",
                String::from("installed in each agent"),
                plugins.status_note(),
            ),
            Body::Compare(compare) => (
                "Compare",
                String::from("one prompt to several agents"),
                compare.status_note(),
            ),
            Body::Worktrees(pane) => ("Worktrees", pane.context(), pane.status_note()),
            Body::Usage(usage) => (
                "Usage",
                String::from("tokens, plans and allowance"),
                usage.status_note(),
            ),
        };
        let context = match (&pane.title, &pane.body) {
            (Some(title), body) if !matches!(body, Body::Chat(_)) => title.clone(),
            _ => context,
        };
        (
            kind,
            style::clip_start(&context, measure::CONTEXT_CHARS),
            note,
        )
    }

    /// A tab's name: the one the person gave it, or else the title of the
    /// pane that has the keyboard.
    fn tab_name(&self, tab: &Tab) -> String {
        if tab.named {
            return tab.title.clone();
        }
        tab.focus
            .and_then(|pane| tab.grid.get(pane))
            .and_then(|id| self.pane_title(*id))
            .unwrap_or_else(|| tab.title.clone())
    }

    /// The most urgent state among the chats in a tab, as its marker.
    fn tab_activity(&self, tab: &Tab) -> Option<style::Step> {
        let states = tab.grid.iter().filter_map(|(_, id)| self.pane_state(*id));
        chat::marker(state::most_urgent(states))
    }

    fn tab_label(&self, tab: &Tab) -> String {
        style::clip_end(&self.tab_name(tab), measure::TAB_TITLE_CHARS)
    }

    /// The panes of the shown tab, listed under it in the rail.
    fn outline(&self) -> Element<'_, Message> {
        let tab = self.tab();
        let mut items = column![].spacing(space::XXS);
        for pane in leaf_panes(tab.grid.layout()) {
            let Some(id) = tab.grid.get(pane) else {
                continue;
            };
            let current = tab.focus == Some(pane);
            let (kind, _, _) = self.pane_status(*id);
            // A chat is named by its issue or its agent, so the rail says
            // who is working on what.
            let chat = match self.panes.get(id) {
                Some(Pane {
                    title,
                    body: Body::Chat(chat),
                }) => Some((
                    title
                        .clone()
                        .unwrap_or_else(|| chat.agent.label().to_string()),
                    chat.activity(),
                )),
                _ => None,
            };
            let (name, activity) = match chat {
                Some((name, activity)) => {
                    (style::clip_end(&name, measure::TAB_TITLE_CHARS), activity)
                }
                None => (
                    kind.to_string(),
                    self.pane_state(*id).and_then(chat::marker),
                ),
            };
            let mut label = row![].spacing(space::M).align_y(iced::Alignment::Center);
            if current {
                label = label.push(
                    container(style::mark())
                        .height(size::LABEL)
                        .width(measure::MARK),
                );
            }
            label = label.push(
                text(name)
                    .size(size::LABEL)
                    .font(if current {
                        style::ui_strong()
                    } else {
                        style::ui()
                    })
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            );
            if let Some(activity) = activity {
                label = label
                    .push(Space::new().width(Length::Fill))
                    .push(style::dot(activity));
            }
            items = items.push(
                button(label)
                    .width(Length::Fill)
                    .padding(Padding::from([space::XS, space::M]))
                    .style(style::outline_item(current))
                    .on_press(Message::PaneClicked(pane)),
            );
        }
        container(row![style::guide(), items].spacing(space::M))
            .padding(Padding::default().left(space::XL).bottom(space::M))
            .into()
    }

    fn tab_button(&self, index: usize, tab: &Tab, fill: bool) -> Element<'_, Message> {
        let selected = index == self.active;
        // In the rail the row's width cuts a long name, not a count of letters.
        let name = match fill {
            true => self.tab_name(tab),
            false => self.tab_label(tab),
        };
        let label = text(name)
            .size(size::BODY)
            .font(style::ui_medium())
            .style(style::inherit)
            .wrapping(text::Wrapping::None);
        let renaming = self
            .renaming
            .as_ref()
            .filter(|(tab, _)| *tab == index)
            .map(|(_, draft)| draft);
        let select: Element<'_, Message> = match renaming {
            Some(draft) => text_input("Tab name", draft)
                .id(RENAME_INPUT)
                .size(size::BODY)
                .padding(Padding::from([space::S, space::L]))
                .style(style::input)
                .on_input(Message::RenameDraft)
                .on_submit(Message::RenameDone)
                .width(if fill {
                    Length::Fill
                } else {
                    Length::Fixed(measure::TAB_NAME)
                })
                .into(),
            None => {
                let state = if self.tab_drag == Some(index) {
                    style::Held::Dragged
                } else if self.tab_hover == Some(index) {
                    style::Held::Hovered
                } else {
                    style::Held::Idle
                };
                mouse_area(
                    container(label)
                        .padding(Padding::from([space::S, space::L]))
                        .width(if fill { Length::Fill } else { Length::Shrink })
                        .clip(fill)
                        .style(style::tab_surface(selected, state)),
                )
                .on_press(Message::TabPressed(index))
                .on_double_click(Message::RenameTab(index))
                .into()
            }
        };
        let close = button(
            container(style::close_mark())
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(measure::CONTROL)
        .height(measure::CONTROL)
        .padding(space::NONE)
        .style(style::quiet)
        .on_press(Message::CloseTab(index));
        // A tab that is not shown still says its agent is working.
        let busy = self.tab_activity(tab).filter(|_| !selected).map(|state| {
            container(style::dot(state))
                .padding(Padding::from([space::NONE, space::S]))
                .into()
        });
        // The close mark shows on the row the pointer is on and the one that
        // is open. Its place is kept, so nothing moves under the pointer.
        let close: Element<'_, Message> = match !fill || selected || self.tab_hover == Some(index) {
            true => close.into(),
            false => Space::new().width(measure::CONTROL).into(),
        };
        mouse_area(
            row![select]
                .extend(busy)
                .push(close)
                .spacing(space::XXS)
                .align_y(iced::Alignment::Center),
        )
        .on_enter(Message::TabEntered(index))
        .on_exit(Message::TabExited(index))
        .into()
    }

    fn add_pane_button(&self, with_keys: bool) -> Element<'_, Message> {
        let mut label = row![
            text("Add pane")
                .size(size::BODY)
                .font(style::ui_strong())
                .style(style::inherit)
        ]
        .align_y(iced::Alignment::Center);
        if with_keys {
            label = label
                .push(Space::new().width(Length::Fill))
                .push(style::keys("Cmd+K"));
        }
        button(label)
            .padding(Padding::from([space::M, space::L]))
            .style(style::secondary)
            .on_press(Message::Shortcut(Action::Palette))
            .into()
    }

    fn switcher_view<'a>(&'a self, switcher: &'a Switcher) -> Element<'a, Message> {
        let query = text_input(
            "Open a project: type its name, or a folder",
            &switcher.query,
        )
        .id(PROJECT_INPUT)
        .size(size::QUERY)
        .padding(space::NONE)
        .style(style::bare_input)
        .on_input(|query| Message::Project(ProjectMessage::Query(query)))
        .on_submit(Message::Project(ProjectMessage::Pick(None)));
        let choices = switcher
            .matches
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let selected = index == switcher.selected;
                let folder = style::tilde(std::path::Path::new(path));
                style::choice_row(
                    registry::name_of(path),
                    Some(style::choice_note(
                        style::clip_start(&folder, measure::PROJECT_PATH_CHARS),
                        selected,
                    )),
                    selected,
                    Message::Project(ProjectMessage::Pick(Some(path.clone()))),
                )
            })
            .collect();
        mouse_area(style::overlay(
            style::panel(
                query,
                choices,
                &[("Enter", "open"), ("Up, Down", "choose"), ("Esc", "close")],
                measure::PALETTE,
            ),
            measure::OVERLAY_TOP,
        ))
        .on_press(Message::Shortcut(Action::Escape))
        .into()
    }

    /// What a command just did, or nothing.
    fn notice_line(&self) -> Element<'_, Message> {
        match &self.notice {
            Some((_, notice)) => text(notice.clone())
                .size(size::META)
                .style(style::muted)
                .into(),
            None => Space::new().into(),
        }
    }

    /// The tabs across the top of a narrow window.
    fn tab_bar(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(space::XS).align_y(iced::Alignment::Center);
        for (index, tab) in self.tabs.iter().enumerate() {
            if tab.project != self.tab().project {
                continue;
            }
            tabs = tabs.push(self.tab_button(index, tab, false));
        }
        row![
            scrollable(tabs)
                .direction(style::scroll_direction_across())
                .style(style::scrollbar)
                .width(Length::Fill),
            self.add_pane_button(false),
        ]
        .spacing(space::L)
        .padding(Padding::from([space::NONE, space::L]).bottom(space::M))
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn panes_view(&self) -> PaneGrid<'_, Message> {
        let tab = self.tab();
        let focus = tab.focus;
        let magnified = tab.grid.maximized().is_some();
        let alone = magnified || tab.grid.len() == 1;
        // While a tab's name is typed no pane has the keyboard, so the
        // letters do not also reach a terminal.
        let typing_elsewhere = self.renaming.is_some();
        PaneGrid::new(&tab.grid, move |pane, id, _maximized| {
            let focused = focus == Some(pane) && !typing_elsewhere;
            let id = *id;
            let body: Element<'_, Message> = match self.panes.get(&id).map(|pane| &pane.body) {
                Some(Body::Terminal(terminal)) => terminal.view(id, focused, self.mode),
                Some(Body::Editor(editor)) => editor.view(
                    id,
                    self.vaults.get(&editor.root).and_then(Option::as_ref),
                    self.mode,
                    focused,
                ),
                Some(Body::Web(web)) => web.view(id),
                Some(Body::Chat(chat)) => chat.view(id, self.mode, focused),
                Some(Body::Files(files)) => files.view(id),
                Some(Body::Usage(usage)) => usage.view(id),
                Some(Body::Plugins(plugins)) => plugins.view(id),
                Some(Body::Compare(compare)) => compare.view(id),
                Some(Body::Worktrees(pane)) => pane.view(id, &self.in_use()),
                Some(Body::Graph(graph)) => graph.view(id),
                Some(Body::Worklog(worklog)) => worklog.view(id),
                Some(Body::Calendar(calendar)) => calendar.view(id),
                Some(Body::Work(work)) => work.view(id, &self.available, &self.started_chats()),
                Some(Body::Preview(preview)) => preview.view(id, &self.available),
                Some(Body::Reviews(reviews)) => reviews.view(id, &self.available, self.mode),
                Some(Body::Dashboard(dashboard)) => {
                    dashboard.view(id, self.mode, focused, &self.projects, &self.live)
                }
                None => Space::new().into(),
            };
            let (kind, context, note) = self.pane_status(id);
            let line = style::Line::of(focused, alone);
            let act = |icon: Icon, action: Action| {
                style::control(style::icon(icon), focused, Message::PaneAction(id, action))
            };
            let close = || style::control(style::close_mark(), focused, Message::ClosePane(id));
            let magnify = || {
                act(
                    if magnified {
                        Icon::Restore
                    } else {
                        Icon::Magnify
                    },
                    Action::Magnify,
                )
            };
            let full = container(
                row![
                    text(note)
                        .size(size::META)
                        .style(style::inherit)
                        .wrapping(text::Wrapping::None),
                    Space::new().width(space::XS),
                    act(Icon::SplitRight, Action::SplitRight),
                    act(Icon::SplitDown, Action::SplitDown),
                    magnify(),
                    close(),
                ]
                .spacing(space::XXS)
                .align_y(iced::Alignment::Center),
            )
            .padding(Padding::default().left(space::L))
            .style(style::status_end(line));
            let compact = container(
                row![magnify(), close()]
                    .spacing(space::XXS)
                    .align_y(iced::Alignment::Center),
            )
            .padding(Padding::default().left(space::L))
            .style(style::status_end(line));
            let title_bar = pane_grid::TitleBar::new(
                // Clipped, so a long folder stops at the pane's edge. In a
                // narrow pane the two controls that stay are drawn over
                // the title, so the title leaves them room.
                container(
                    container(style::named(kind, context))
                        .height(measure::CONTROL)
                        .align_y(iced::Alignment::Center)
                        .clip(true),
                )
                .padding(Padding::default().right(measure::CONTROL * 2.0 + space::XL)),
            )
            .controls(pane_grid::Controls::dynamic(full, compact))
            .always_show_controls()
            .padding(Padding::from([space::XS, space::M]).left(space::XL))
            .style(style::status_line(line));
            pane_grid::Content::new(body)
                .title_bar(title_bar)
                .style(alerts::pane_style(focused, self.terminal_waits(id)))
        })
        .spacing(space::L)
        .style(style::splits)
        .on_click(Message::PaneClicked)
        .on_drag(Message::PaneDragged)
        .on_resize(measure::SPLIT_LEEWAY, Message::PaneResized)
    }

    fn palette_view<'a>(&'a self, palette: &'a Palette) -> Element<'a, Message> {
        let query = text_input("Type a command", &palette.query)
            .id(PALETTE_INPUT)
            .size(size::QUERY)
            .padding(space::NONE)
            .style(style::bare_input)
            .on_input(Message::PaletteQuery)
            .on_submit(Message::PaletteRun(None));
        let choices = palette
            .matches
            .iter()
            .enumerate()
            .map(|(index, command)| {
                let selected = index == palette.selected;
                style::choice_row(
                    palette::label(*command),
                    palette::keys(*command)
                        .map(|keys| style::choice_note(keys.to_string(), selected)),
                    selected,
                    Message::PaletteRun(Some(*command)),
                )
            })
            .collect();
        mouse_area(style::overlay(
            style::panel(
                query,
                choices,
                &[("Enter", "run"), ("Up, Down", "choose"), ("Esc", "close")],
                measure::PALETTE,
            ),
            measure::OVERLAY_TOP,
        ))
        .on_press(Message::Shortcut(Action::Escape))
        .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let narrow = self.width < measure::NARROW;
        let panes = column![self.command_card(), self.panes_view()];
        let grid = container(panes).height(Length::Fill).padding(if narrow {
            Padding::from([space::NONE, space::L]).bottom(space::L)
        } else {
            Padding::from([space::NONE, space::L])
                .left(space::NONE)
                .bottom(space::L)
        });
        let body: Element<'_, Message> = if narrow {
            column![
                self.top_bar(),
                self.tab_bar(),
                container(self.notice_line()).padding(Padding::from([space::NONE, space::L])),
                grid
            ]
            .into()
        } else {
            let body = row![self.rail(), self.rail_grip(), grid].extend(self.drawer());
            column![self.top_bar(), body].into()
        };
        let mut layers = stack![
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(style::window)
        ];
        if let Some(drawer) = self.drawer().filter(|_| narrow) {
            let drawer = container(drawer)
                .align_right(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::default().top(measure::BAR));
            layers = layers.push(drawer);
        }
        if let Some(palette) = &self.palette {
            layers = layers.push(self.palette_view(palette));
        }
        if let Some(switcher) = &self.switcher {
            layers = layers.push(self.switcher_view(switcher));
        }
        if let Some(search) = &self.search {
            layers = layers.push(self.search_view(search));
        }
        let states: Vec<crate::chat::state::State> =
            self.live.rows.iter().map(|row| row.state).collect();
        if let Some(cover) = self.breaks.overlay(&states) {
            layers = layers.push(cover);
        }
        match self.selftest.as_ref().and_then(selftest::SelfTest::tour) {
            Some(director) => tour::around(layers.into(), director),
            None => layers.into(),
        }
    }
}

/// What a key means to the window, whichever pane has the keyboard.
fn key_message(event: &iced::Event, status: iced::event::Status) -> Option<Message> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
        return None;
    };
    match key {
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Some(Message::Step(-1)),
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => Some(Message::Step(1)),
        // The keys that move through a list, when no field took
        // them and no modifier makes them a shortcut.
        keyboard::Key::Named(named)
            if status == iced::event::Status::Ignored
                && modifiers.is_empty()
                && shortcuts::nav(*named).is_some() =>
        {
            shortcuts::nav(*named).map(Message::Nav)
        }
        key => shortcuts::action(key, *modifiers).map(Message::Shortcut),
    }
}

fn is_release(event: &iced::Event) -> bool {
    use iced::mouse::{Button, Event};
    matches!(
        event,
        iced::Event::Mouse(Event::ButtonReleased(Button::Left))
    )
}

fn leaf_panes(node: &pane_grid::Node) -> Vec<pane_grid::Pane> {
    match node {
        pane_grid::Node::Pane(pane) => vec![*pane],
        pane_grid::Node::Split { a, b, .. } => {
            let mut panes = leaf_panes(a);
            panes.extend(leaf_panes(b));
            panes
        }
    }
}

fn leaf_ids(grid: &pane_grid::State<u64>, node: &pane_grid::Node) -> Vec<u64> {
    leaf_panes(node)
        .into_iter()
        .filter_map(|pane| grid.get(pane).copied())
        .collect()
}

/// A tab that is always on offer at the top of the rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinned {
    Dashboard,
    Usage,
    Calendar,
    Worklog,
    Reviews,
    /// Reached from a quiet row of its own, not from [`Pinned::ALL`].
    Plugins,
    /// One prompt to several agents, side by side.
    Compare,
    /// Questions, claims, evidence and decisions, across projects.
    Graph,
}

impl Pinned {
    const ALL: [Pinned; 7] = [
        Pinned::Dashboard,
        Pinned::Usage,
        Pinned::Graph,
        Pinned::Calendar,
        Pinned::Worklog,
        Pinned::Reviews,
        Pinned::Compare,
    ];

    fn label(self) -> &'static str {
        match self {
            Pinned::Dashboard => "Dashboard",
            Pinned::Usage => "Usage",
            Pinned::Calendar => "Calendar",
            Pinned::Worklog => "Worklog",
            Pinned::Reviews => "Reviews",
            Pinned::Plugins => "Plugins",
            Pinned::Compare => "Compare",
            Pinned::Graph => "Graph",
        }
    }

    fn kind(self) -> PaneKind {
        match self {
            Pinned::Dashboard => PaneKind::Dashboard,
            Pinned::Usage => PaneKind::Usage,
            Pinned::Calendar => PaneKind::Calendar,
            Pinned::Worklog => PaneKind::Worklog,
            Pinned::Reviews => PaneKind::Reviews,
            Pinned::Plugins => PaneKind::Plugins,
            Pinned::Compare => PaneKind::Compare,
            Pinned::Graph => PaneKind::Graph { view: None },
        }
    }

    fn icon(self) -> Icon {
        match self {
            Pinned::Dashboard => Icon::Dashboard,
            Pinned::Usage => Icon::Chart,
            Pinned::Calendar => Icon::Calendar,
            Pinned::Worklog => Icon::Clock,
            Pinned::Reviews => Icon::Review,
            Pinned::Plugins => Icon::Tasks,
            Pinned::Compare => Icon::SplitRight,
            Pinned::Graph => Icon::Branch,
        }
    }
}

/// The file a chat link names, when it names one and not a web address.
fn file_link(url: &str) -> Option<paths::Found> {
    (!url.contains("://") || url.starts_with("file://"))
        .then(|| paths::find(url).into_iter().next())
        .flatten()
}

/// Shows a file in the Finder. A file a program named is not opened with
/// whatever the system would run it with.
fn reveal(path: &std::path::Path) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    } else if let Some(parent) = path.parent() {
        let _ = open::that_detached(parent);
    }
}

/// How old a kept reading may be before the CLI is asked again.
const ALLOWANCE_FRESH: u64 = 5 * 60;

/// Asks the CLIs that have a command for it what allowance is left, off
/// the window's thread, then has the chat read what is kept. Asking
/// spends no turn. A reading under five minutes old is not asked for again.
fn ask_allowance(id: u64, available: Vec<crate::chat::Agent>) -> Task<Message> {
    use crate::shell::spend::history;
    let now = usage::now();
    let asked = move || {
        let Some(dir) = store::state_dir() else {
            return;
        };
        let kept = history::read(&dir);
        for agent in available {
            let fresh = history::latest(&kept, agent)
                .is_some_and(|reading| now.saturating_sub(reading.at) < ALLOWANCE_FRESH);
            if fresh {
                continue;
            }
            if let Ok(Some(quota)) = crate::chat::quota::ask(agent, usage::ASK_TIMEOUT) {
                let _ = history::record(&dir, agent, &quota, now);
            }
        }
    };
    Task::perform(
        async move {
            let _ = tokio::task::spawn_blocking(asked).await;
        },
        move |()| Message::Chat(id, ChatMessage::Allowance),
    )
}

#[cfg(test)]
mod tests {
    use super::file_link;

    #[test]
    fn a_chat_link_to_a_file_opens_in_the_app_and_a_web_address_does_not() {
        let named = |url: &str| file_link(url).map(|found| (found.text, found.line_no));
        assert_eq!(
            named("docs/plan.md"),
            Some((String::from("docs/plan.md"), None))
        );
        assert_eq!(
            named("src/main.rs:12"),
            Some((String::from("src/main.rs"), Some(12)))
        );
        assert_eq!(
            named("file:///Users/demo/notes/a.md"),
            Some((String::from("/Users/demo/notes/a.md"), None))
        );
        assert_eq!(named("https://example.com/docs/plan.md"), None);
        assert_eq!(named("mailto:demo@example.com"), None);
    }
}
