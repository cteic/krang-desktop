//! The command palette: every window action, and a pane of each kind.

use super::Pinned;
use crate::chat::Agent;
use crate::vault::fuzzy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewPane {
    Terminal,
    Editor,
    Web,
    Chat(Agent),
    Files,
    Usage,
    Work,
    Dashboard,
    Reviews,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Add(NewPane, bool),
    Settings,
    NewTab(NewPane),
    ClosePane,
    CloseTab,
    Magnify,
    RefreshFiles,
    ToggleHidden,
    RenameTab,
    MoveTabLeft,
    MoveTabRight,
    SaveLayout,
    OpenProject,
    /// Choose one of the documents of the project on show.
    OpenDocument,
    /// The edits kept when a pane closed before they were saved.
    RescuedEdits,
    NewChat,
    /// Find old chats by what was said in them.
    SearchChats,
    /// Go to one of the tabs that are always in the rail.
    Show(Pinned),
    /// An iOS and an Android preview side by side.
    PreviewBoth,
    /// Set the rail's switch.
    Side(super::side::Side),
    /// The worktrees of the project on show.
    Worktrees,
}

pub const COMMANDS: [(Command, &str); 59] = [
    (Command::NewChat, "New chat"),
    (Command::SearchChats, "Search chats"),
    (Command::OpenProject, "Open a project"),
    (Command::OpenDocument, "Open a document of the project"),
    (Command::Show(Pinned::Dashboard), "Go to the dashboard"),
    (Command::Show(Pinned::Usage), "Go to usage"),
    (
        Command::Show(Pinned::Graph),
        "Go to the graph: questions, claims and evidence",
    ),
    (Command::Show(Pinned::Calendar), "Go to the calendar"),
    (Command::Show(Pinned::Worklog), "Go to the worklog"),
    (Command::Show(Pinned::Reviews), "Go to reviews"),
    (
        Command::Show(Pinned::Plugins),
        "Go to plugins: what each agent has installed",
    ),
    (
        Command::Show(Pinned::Compare),
        "Compare agents: one prompt, answers side by side",
    ),
    (
        Command::Side(super::side::Side::Chat),
        "Switch to Chat: chats with no folder",
    ),
    (
        Command::Side(super::side::Side::Code),
        "Switch to Code: chats and terminals in a folder",
    ),
    (
        Command::Worktrees,
        "Show the project's worktrees: size, unsaved work, remove",
    ),
    (Command::Settings, "Open the settings"),
    (
        Command::NewTab(NewPane::Terminal),
        "New tab with a terminal",
    ),
    (
        Command::NewTab(NewPane::Editor),
        "New tab with a Markdown editor",
    ),
    (Command::NewTab(NewPane::Files), "New tab with files"),
    (
        Command::Add(NewPane::Work, false),
        "Add a work pane on the right: Krang Work issues",
    ),
    (
        Command::Add(NewPane::Terminal, false),
        "Add a terminal pane on the right",
    ),
    (
        Command::Add(NewPane::Editor, false),
        "Add a Markdown editor pane on the right",
    ),
    (
        Command::Add(NewPane::Web, false),
        "Add a web pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Claude), false),
        "Add a Claude Code chat pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Codex), false),
        "Add a Codex chat pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Gemini), false),
        "Add a Gemini chat pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Antigravity), false),
        "Add an Antigravity chat pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Qwen), false),
        "Add a Qwen Code chat pane on the right (local model)",
    ),
    (
        Command::Add(NewPane::Chat(Agent::OpenCode), false),
        "Add an OpenCode chat pane on the right",
    ),
    (
        Command::Add(NewPane::Chat(Agent::DeepSeek), false),
        "Add an OpenCode on DeepSeek chat pane on the right (hosted in China)",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Local), false),
        "Add a Local model chat pane on the right (text only)",
    ),
    (
        Command::Add(NewPane::Files, false),
        "Add a files pane on the right",
    ),
    (
        Command::Add(NewPane::Terminal, true),
        "Add a terminal pane below",
    ),
    (
        Command::Add(NewPane::Editor, true),
        "Add a Markdown editor pane below",
    ),
    (Command::Add(NewPane::Web, true), "Add a web pane below"),
    (
        Command::Add(NewPane::Chat(Agent::Claude), true),
        "Add a Claude Code chat pane below",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Codex), true),
        "Add a Codex chat pane below",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Gemini), true),
        "Add a Gemini chat pane below",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Antigravity), true),
        "Add an Antigravity chat pane below",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Qwen), true),
        "Add a Qwen Code chat pane below (local model)",
    ),
    (
        Command::Add(NewPane::Chat(Agent::OpenCode), true),
        "Add an OpenCode chat pane below",
    ),
    (
        Command::Add(NewPane::Chat(Agent::DeepSeek), true),
        "Add an OpenCode on DeepSeek chat pane below (hosted in China)",
    ),
    (
        Command::Add(NewPane::Chat(Agent::Local), true),
        "Add a Local model chat pane below (text only)",
    ),
    (Command::Add(NewPane::Files, true), "Add a files pane below"),
    (
        Command::Add(NewPane::Usage, false),
        "Add a usage pane on the right: tokens and cost by agent",
    ),
    (
        Command::Add(NewPane::Dashboard, false),
        "Add a dashboard pane on the right: the daily briefing",
    ),
    (
        Command::Add(NewPane::Reviews, false),
        "Add a reviews pane on the right: local branches and pull requests",
    ),
    (
        Command::Add(NewPane::Preview, false),
        "Add a preview pane on the right: a simulator or emulator",
    ),
    (
        Command::PreviewBoth,
        "Preview on both: an iOS simulator and an Android emulator side by side",
    ),
    (Command::ClosePane, "Close the pane"),
    (Command::CloseTab, "Close the tab"),
    (Command::Magnify, "Magnify the pane, or restore it"),
    (Command::RefreshFiles, "Files: read the folder again"),
    (Command::ToggleHidden, "Files: show or hide hidden files"),
    (Command::RenameTab, "Rename the tab"),
    (Command::MoveTabLeft, "Move the tab left"),
    (Command::MoveTabRight, "Move the tab right"),
    (Command::SaveLayout, "Save the tab as a layout"),
    (Command::RescuedEdits, "Open the rescued edits"),
];

/// The commands to offer when only `available` agents are installed. A
/// chat pane command for an agent with no program is left out.
pub fn offered(available: &[Agent]) -> Vec<Command> {
    COMMANDS
        .iter()
        .map(|(command, _)| *command)
        .filter(|command| match command {
            Command::Add(NewPane::Chat(agent), _) | Command::NewTab(NewPane::Chat(agent)) => {
                available.contains(agent)
            }
            _ => true,
        })
        .collect()
}

pub struct Palette {
    pub query: String,
    pub matches: Vec<Command>,
    pub selected: usize,
    /// What this palette may list, see [`offered`].
    offered: Vec<Command>,
}

impl Palette {
    /// A palette for a machine with these agents installed.
    pub fn new(available: &[Agent]) -> Self {
        let mut palette = Self {
            query: String::new(),
            matches: Vec::new(),
            selected: 0,
            offered: offered(available),
        };
        palette.filter();
        palette
    }

    /// With nothing typed the commands keep the order they are declared in,
    /// the everyday ones first. A typed query ranks them by how well they fit.
    pub fn filter(&mut self) {
        self.selected = 0;
        if self.query.trim().is_empty() {
            self.matches.clone_from(&self.offered);
            return;
        }
        let ranked = fuzzy::rank(
            &self.query,
            self.offered.iter().map(|command| label(*command)),
            self.offered.len(),
        );
        self.matches = ranked
            .into_iter()
            .filter_map(|label| {
                COMMANDS
                    .iter()
                    .find(|(_, known)| *known == label)
                    .map(|(command, _)| *command)
            })
            .collect();
    }

    pub fn step(&mut self, by: i32) {
        if !self.matches.is_empty() {
            let count = self.matches.len() as i32;
            self.selected = (self.selected as i32 + by).rem_euclid(count) as usize;
        }
    }

    pub fn chosen(&self) -> Option<Command> {
        self.matches.get(self.selected).copied()
    }
}

pub fn label(command: Command) -> &'static str {
    COMMANDS
        .iter()
        .find(|(known, _)| *known == command)
        .map_or("", |(_, label)| label)
}

/// The shortcut that runs a command without the palette, where it has one.
pub fn keys(command: Command) -> Option<&'static str> {
    match command {
        Command::Add(NewPane::Terminal, false) => Some("Cmd+D"),
        Command::Add(NewPane::Terminal, true) => Some("Cmd+Shift+D"),
        Command::NewTab(NewPane::Terminal) => Some("Cmd+T"),
        Command::ClosePane => Some("Cmd+W"),
        Command::CloseTab => Some("Cmd+Shift+W"),
        Command::Magnify => Some("Cmd+Shift+Enter"),
        Command::RefreshFiles => Some("Cmd+R"),
        Command::Settings => Some("Cmd+,"),
        Command::ToggleHidden => Some("Cmd+Shift+."),
        Command::OpenProject => Some("Cmd+Shift+O"),
        Command::NewChat => Some("Cmd+N"),
        Command::SearchChats => Some("Cmd+Y"),
        Command::OpenDocument => Some("Cmd+O"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_fuzzy_name() {
        let mut palette = Palette::new(&Agent::ALL);
        assert_eq!(palette.matches.len(), COMMANDS.len());
        palette.query = "web below".into();
        palette.filter();
        assert_eq!(palette.chosen(), Some(Command::Add(NewPane::Web, true)));
        palette.step(-1);
        assert!(palette.chosen().is_some());
    }

    #[test]
    fn nothing_typed_lists_the_everyday_commands_first() {
        let mut palette = Palette::new(&Agent::ALL);
        assert_eq!(palette.chosen(), Some(Command::NewChat));
        assert_eq!(palette.matches[1], Command::SearchChats);
        assert_eq!(palette.matches[2], Command::OpenProject);
        let close = palette
            .matches
            .iter()
            .position(|command| *command == Command::CloseTab);
        assert!(
            close > Some(20),
            "closing a tab is not an everyday first row"
        );
        // Clearing a query brings the same order back.
        palette.query = "worklog".into();
        palette.filter();
        assert_eq!(palette.chosen(), Some(Command::Show(Pinned::Worklog)));
        palette.query.clear();
        palette.filter();
        assert_eq!(palette.chosen(), Some(Command::NewChat));
    }

    #[test]
    fn every_agent_has_a_chat_pane_command() {
        for agent in Agent::ALL {
            for down in [false, true] {
                assert!(!label(Command::Add(NewPane::Chat(agent), down)).is_empty());
            }
        }
        let mut palette = Palette::new(&Agent::ALL);
        palette.query = "gemini chat right".into();
        palette.filter();
        assert_eq!(
            palette.chosen(),
            Some(Command::Add(NewPane::Chat(Agent::Gemini), false))
        );
        palette.query = "local chat below".into();
        palette.filter();
        assert_eq!(
            palette.chosen(),
            Some(Command::Add(NewPane::Chat(Agent::Local), true))
        );
    }

    #[test]
    fn an_agent_that_is_not_installed_has_no_chat_pane_command() {
        let installed = [Agent::Claude, Agent::Local];
        let mut palette = Palette::new(&installed);
        // Two commands, right and below, for each agent left out.
        let hidden = (Agent::ALL.len() - installed.len()) * 2;
        assert_eq!(palette.matches.len(), COMMANDS.len() - hidden);
        palette.query = "gemini chat".into();
        palette.filter();
        assert!(
            !palette
                .matches
                .iter()
                .any(|command| matches!(command, Command::Add(NewPane::Chat(Agent::Gemini), _)))
        );
        palette.query = "claude chat below".into();
        palette.filter();
        assert_eq!(
            palette.chosen(),
            Some(Command::Add(NewPane::Chat(Agent::Claude), true))
        );
        // Panes that need no agent stay, even with none installed.
        let bare = offered(&[]);
        assert!(bare.contains(&Command::Add(NewPane::Terminal, false)));
        assert!(bare.contains(&Command::Add(NewPane::Work, false)));
    }

    #[test]
    fn the_keys_shown_are_the_ones_the_window_listens_for() {
        use crate::app::shortcuts::{self, Action};
        use iced::keyboard::{Key, Modifiers};

        let pressed = |key: &str, shift: bool| {
            let modifiers = if shift {
                Modifiers::LOGO | Modifiers::SHIFT
            } else {
                Modifiers::LOGO
            };
            shortcuts::action(&Key::Character(key.into()), modifiers)
        };
        assert_eq!(keys(Command::Add(NewPane::Terminal, false)), Some("Cmd+D"));
        assert_eq!(pressed("d", false), Some(Action::SplitRight));
        assert_eq!(pressed("d", true), Some(Action::SplitDown));
        assert_eq!(pressed("t", false), Some(Action::NewTab));
        assert_eq!(pressed("n", false), Some(Action::NewChat));
        assert_eq!(pressed("w", false), Some(Action::ClosePane));
        assert_eq!(pressed("w", true), Some(Action::CloseTab));
        assert_eq!(pressed("o", true), Some(Action::Projects));
        assert_eq!(keys(Command::OpenProject), Some("Cmd+Shift+O"));
        assert_eq!(keys(Command::NewChat), Some("Cmd+N"));
        assert_eq!(pressed("o", false), Some(Action::QuickSwitcher));
        assert_eq!(keys(Command::OpenDocument), Some("Cmd+O"));
        assert_eq!(pressed("y", false), Some(Action::SearchChats));
        assert_eq!(keys(Command::SearchChats), Some("Cmd+Y"));
        assert_eq!(keys(Command::Add(NewPane::Web, false)), None);
    }
}
