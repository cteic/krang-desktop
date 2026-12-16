//! The plugins page: what each agent CLI has installed, what it adds, what
//! it costs in tokens each turn by the CLI's own figure, and buttons that
//! switch one off or on, update or remove it. Each button asks first and
//! shows the exact command. Nothing changes without a yes.

mod actions;
mod open;
pub(super) mod scene;
mod view;

use std::sync::Arc;

use iced::Task;

use crate::chat::Agent;
use crate::plugins::act::{Gate, Planned, Verb, plan};
use crate::plugins::read::{self, AgentRead};
use crate::plugins::{self as model, AGENTS, Row, Sum};

use super::Message;

#[derive(Debug, Clone)]
pub enum PluginsMessage {
    /// Ask every CLI again.
    Refresh,
    Read(Arc<AgentRead>),
    /// Open a row by its key, or close it when it is open.
    Open(String),
    /// Ask before a verb on one agent's copy of a plugin, by its id.
    Ask(Agent, Verb, String),
    /// Yes to the question with this number.
    Confirm(u64),
    Cancel,
    Done(Arc<(Planned, Result<String, String>)>),
}

#[derive(Default)]
pub struct PluginsPane {
    /// The last read of each agent, in the order of [`AGENTS`].
    reads: Vec<AgentRead>,
    /// The agents being read now.
    reading: Vec<Agent>,
    own: Vec<String>,
    /// Why `[plugins]` in `settings.toml` was not used, when it was not.
    refused: Option<String>,
    rows: Vec<Row>,
    sums: Vec<Sum>,
    open: Option<String>,
    gate: Gate,
    running: Option<Planned>,
    /// The last command that ran, and what its CLI said.
    outcome: Option<(Planned, Result<String, String>)>,
    /// A command that could not be planned, and why.
    refusal: Option<String>,
    read_at: Option<String>,
}

/// The time of day now, as `09:00`, by the clock the usage page uses.
fn time_of_day() -> String {
    let clock = super::usage::clock();
    let local = clock.now.saturating_add_signed(clock.offset) % 86_400;
    format!("{:02}:{:02}", local / 3600, local % 3600 / 60)
}

/// Reads one agent away from the window's thread.
fn read_one(id: u64, agent: Agent) -> Task<Message> {
    Task::perform(
        async move {
            let read = tokio::task::spawn_blocking(move || read::read_agent(agent)).await;
            Arc::new(read.unwrap_or_else(|_| AgentRead {
                agent,
                status: read::Status::Failed(String::from("The read stopped.")),
                plugins: Vec::new(),
                notes: Vec::new(),
            }))
        },
        move |read| Message::Plugins(id, PluginsMessage::Read(read)),
    )
}

impl PluginsPane {
    /// The pane, and the tasks that ask each CLI once. What they say is
    /// kept until Refresh.
    pub fn new(id: u64) -> (Self, Task<Message>) {
        let mut pane = Self::default();
        let task = pane.refresh(id);
        (pane, task)
    }

    fn refresh(&mut self, id: u64) -> Task<Message> {
        (self.own, self.refused) = model::own();
        self.reading = AGENTS.to_vec();
        Task::batch(AGENTS.map(|agent| read_one(id, agent)))
    }

    fn regroup(&mut self) {
        let plugins: Vec<model::Plugin> = self
            .reads
            .iter()
            .flat_map(|read| read.plugins.iter().cloned())
            .collect();
        self.sums = model::sums(&plugins);
        self.rows = model::rows(plugins, &self.own);
    }

    pub fn update(&mut self, id: u64, message: PluginsMessage) -> Task<Message> {
        match message {
            PluginsMessage::Refresh if self.reading.is_empty() => return self.refresh(id),
            PluginsMessage::Refresh => {}
            PluginsMessage::Read(read) => {
                self.reading.retain(|agent| *agent != read.agent);
                self.reads.retain(|known| known.agent != read.agent);
                self.reads.push(AgentRead::clone(&read));
                let place = |read: &AgentRead| AGENTS.iter().position(|a| *a == read.agent);
                self.reads.sort_by_key(place);
                self.read_at = Some(time_of_day());
                self.regroup();
            }
            PluginsMessage::Open(key) => {
                self.open = (self.open.as_ref() != Some(&key)).then_some(key);
                self.gate.cancel();
                self.refusal = None;
            }
            PluginsMessage::Ask(agent, verb, plugin) if self.running.is_none() => {
                self.outcome = None;
                match plan(agent, verb, &plugin) {
                    Ok(planned) => {
                        self.refusal = None;
                        self.gate.ask(planned);
                    }
                    Err(refused) => {
                        self.gate.cancel();
                        self.refusal = Some(refused);
                    }
                }
            }
            PluginsMessage::Ask(..) => {}
            PluginsMessage::Confirm(number) => {
                let Some(planned) = self.gate.confirm(number) else {
                    return Task::none();
                };
                self.running = Some(planned.clone());
                return Task::perform(
                    async move {
                        let ran = planned.clone();
                        let said = tokio::task::spawn_blocking(move || read::act(&ran)).await;
                        let said =
                            said.unwrap_or_else(|_| Err(String::from("The command stopped.")));
                        Arc::new((planned, said))
                    },
                    move |done| Message::Plugins(id, PluginsMessage::Done(done)),
                );
            }
            PluginsMessage::Cancel => {
                self.gate.cancel();
                self.refusal = None;
            }
            PluginsMessage::Done(done) => {
                let (planned, said) = done.as_ref().clone();
                let agent = planned.agent;
                self.running = None;
                self.outcome = Some((planned, said));
                // Read that agent again, so the page shows what is true now.
                if !self.reading.contains(&agent) {
                    self.reading.push(agent);
                    return read_one(id, agent);
                }
            }
        }
        Task::none()
    }

    pub fn status_note(&self) -> String {
        if !self.reading.is_empty() {
            return String::from("Reading");
        }
        let count: usize = self.sums.iter().map(|sum| sum.plugins).sum();
        match count {
            1 => String::from("1 plugin"),
            count => format!("{count} plugins"),
        }
    }

    pub fn loaded(&self) -> bool {
        self.reading.is_empty() && !self.reads.is_empty()
    }

    pub fn asking(&self) -> Option<u64> {
        self.gate.asking().map(|(number, _)| number)
    }
}

impl super::App {
    /// The quiet row under Home's tabs in the rail that opens this page.
    pub(super) fn plugins_row(&self) -> iced::Element<'_, Message> {
        use crate::style::{self, Icon, size, space};
        use iced::widget::{button, row, text};
        let shown = self.pinned_of(self.tab()) == Some(super::Pinned::Plugins);
        let words = text("Plugins").size(size::META).style(style::muted);
        let icon = style::icon(Icon::Tasks).style(style::muted);
        button(
            row![icon, words]
                .spacing(space::L)
                .align_y(iced::Alignment::Center),
        )
        .width(iced::Length::Fill)
        .padding(iced::Padding::from([space::XS, space::L]))
        .style(style::outline_item(shown))
        .on_press(Message::Pinned(super::Pinned::Plugins))
        .into()
    }
}
