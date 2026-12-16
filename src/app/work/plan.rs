//! The plan the work pane holds: the queue, and everything a plan is made
//! from, read off the window's thread. It starts no agent and writes only
//! the queue's own file.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;

use crate::chat::Agent;
use crate::chat::harness;
use crate::shell::ledger::{self, Entry};
use crate::shell::spend::{history, standing};
use crate::shell::store;
use crate::shell::worklog::zone::Zone;
use crate::shell::worktree::Place;
use crate::work::checkin::{self, Chat, Commits, Session};
use crate::work::fit::{Allowance, Window};
use crate::work::queue::{self, Queue, Started};
use crate::work::window::{self, Settings};
use crate::work::{self, Issue};

use super::super::{Body, Message};
use super::WorkMessage;

#[derive(Debug, Clone)]
pub enum PlanMessage {
    /// Show the plan, or go back to the issues.
    Show(bool),
    Loaded(Arc<Loaded>),
    /// Put an issue at the end of the queue for this agent.
    Add(String, Agent),
    Up(String),
    Down(String),
    Remove(String),
    /// Show the agents a queued issue may go to, or put them away.
    Choose(String),
    /// Give a queued issue to another agent.
    Give(String, Agent),
}

/// What a plan is made from, as read at `now`.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// Finished issues, for the history of estimates against runs.
    pub finished: Vec<Issue>,
    /// The saved queue. None when its file could not be read.
    pub queue: Option<Queue>,
    /// What could not be read, in words for the person.
    pub problems: Vec<String>,
    pub settings: Settings,
    /// The agents whose model runs on this Mac.
    pub local: Vec<Agent>,
    pub allowances: Vec<(Agent, Allowance)>,
    /// Each agent's standing in the usage pane's own words.
    pub standings: Vec<(Agent, String)>,
    pub entries: Vec<Entry>,
    /// The commits each started item's folder has gained, by issue id.
    pub commits: Vec<(String, Result<Commits, String>)>,
    pub now: u64,
    pub window: Window,
    pub zone: Zone,
}

impl Loaded {
    /// Nothing read yet: no history, no readings, the default window.
    pub fn empty(now: u64, zone: Zone) -> Self {
        let settings = Settings::default();
        Self {
            finished: Vec::new(),
            queue: None,
            problems: Vec::new(),
            local: Vec::new(),
            allowances: Vec::new(),
            standings: Vec::new(),
            entries: Vec::new(),
            commits: Vec::new(),
            now,
            window: window_of(&settings, now, &zone),
            settings,
            zone,
        }
    }
}

/// The window a plan made at `now` is for, as moments.
fn window_of(settings: &Settings, now: u64, zone: &Zone) -> Window {
    let wall = zone.wall(i64::try_from(now).unwrap_or_default());
    let (start, end) = window::window_at(wall, settings.from, settings.to);
    let moment = |wall| u64::try_from(zone.moment(wall)).unwrap_or_default();
    Window {
        start: moment(start),
        end: moment(end),
    }
}

/// The time a plan is made at. `KRANG_NOW` fixes it for a picture.
fn now() -> u64 {
    let set = std::env::var(super::super::dashboard::ENV_NOW).ok();
    set.and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(ledger::now_seconds)
}

/// 13:00 UTC on Sunday 1 March 2026.
#[cfg(test)]
pub const TEST_NOW: u64 = 1_772_370_000;

pub struct Plan {
    pub showing: bool,
    pub queue: Queue,
    pub loaded: Loaded,
    /// Why the last change was refused, or why the queue was not saved.
    pub refused: Option<String>,
    /// The item whose other agents are shown, by issue id.
    pub choosing: Option<String>,
    /// Where the queue is saved. None in a test, which saves nothing.
    pub dir: Option<PathBuf>,
}

impl Plan {
    pub fn new() -> Self {
        Self {
            showing: false,
            queue: Queue::default(),
            loaded: Loaded::empty(now(), Zone::system()),
            refused: None,
            choosing: None,
            dir: store::state_dir(),
        }
    }

    /// A plan that reads no clock and no file: one o'clock UTC on a
    /// fixed day, so tonight's window is 23:00 to 07:00 UTC.
    #[cfg(test)]
    pub fn for_test() -> Self {
        Self {
            showing: false,
            queue: Queue::default(),
            loaded: Loaded::empty(TEST_NOW, Zone::fixed("UTC", 0)),
            refused: None,
            choosing: None,
            dir: None,
        }
    }

    /// Reads the queue as the file has it now, so one change never undoes
    /// another pane's. A file that cannot be read leaves the queue as this
    /// pane holds it, and `queue::save` keeps that file.
    fn reload(&mut self) {
        if let Some(Ok(queue)) = self.dir.as_deref().map(queue::load) {
            self.queue = queue;
        }
    }

    fn save(&mut self) {
        let Some(dir) = &self.dir else {
            return;
        };
        if let Err(error) = queue::save(dir, &self.queue) {
            self.refused = Some(format!("The queue was not saved: {error}"));
        }
    }

    /// `issues` is the tracker's open list as the pane holds it.
    pub fn update(&mut self, message: PlanMessage, issues: &[Issue]) {
        let local = self.loaded.local.clone();
        let runs_here = |agent| local.contains(&agent);
        let find = |id: &str| issues.iter().find(|issue| issue.id == id);
        // The buttons offer only installed agents. The rule for a
        // sensitive issue is checked again here, on the list as it is.
        if !matches!(
            message,
            PlanMessage::Show(_) | PlanMessage::Choose(_) | PlanMessage::Loaded(_)
        ) {
            self.reload();
        }
        let changed = match message {
            PlanMessage::Show(showing) => {
                self.showing = showing;
                return;
            }
            PlanMessage::Choose(id) => {
                let shown = self.choosing.as_deref() == Some(id.as_str());
                self.choosing = (!shown).then_some(id);
                return;
            }
            PlanMessage::Loaded(loaded) => {
                if let Some(queue) = &loaded.queue {
                    self.queue = queue.clone();
                    // The file may have changed since it was read for this.
                    self.reload();
                }
                self.loaded = (*loaded).clone();
                return;
            }
            PlanMessage::Add(id, agent) => match find(&id) {
                Some(issue) => self.queue.add(issue, agent, issues, &[agent], runs_here),
                None => Err(queue::Why::Closed),
            }
            .map_err(|why| format!("{id} was not queued: {}.", why.words())),
            PlanMessage::Give(id, agent) => match find(&id) {
                Some(issue) => self.queue.set_agent(issue, agent, &[agent], runs_here),
                None => Err(queue::Why::Closed),
            }
            .map_err(|why| format!("{id} stays with its agent: {}.", why.words())),
            PlanMessage::Up(id) => {
                self.queue.shift(&id, true);
                Ok(())
            }
            PlanMessage::Down(id) => {
                self.queue.shift(&id, false);
                Ok(())
            }
            PlanMessage::Remove(id) => {
                self.queue.remove(&id);
                Ok(())
            }
        };
        // A refusal stays on show until the next change to the queue.
        self.refused = None;
        self.choosing = None;
        match changed {
            Ok(()) => self.save(),
            Err(why) => self.refused = Some(why),
        }
    }

    /// The person pressed Start on an issue and its worktree was made. A
    /// queued issue remembers where, for the check-in.
    pub fn started(&mut self, issue: &str, agent: Agent, place: &Place) {
        self.reload();
        let Some(at) = self.queue.position(issue) else {
            return;
        };
        self.queue.items[at].agent = agent;
        let branch = match place {
            Place::Worktree(plan) => Some(plan.branch.clone()),
            Place::Folder(_) => None,
        };
        let started = Started {
            at: now(),
            path: place.path().to_string_lossy().into_owned(),
            branch,
        };
        self.queue.mark_started(issue, started);
        self.save();
    }
}

/// Reads everything a plan is made from. It runs `krang` and `git`, so it
/// blocks.
fn read() -> Loaded {
    let mut loaded = Loaded::empty(now(), Zone::system());
    match super::krang().and_then(|program| work::fetch_finished(&program)) {
        Ok(finished) => loaded.finished = finished,
        Err(error) => loaded.problems.push(format!(
            "Finished issues were not read, so there is no history to size with: {error}"
        )),
    }
    match window::load() {
        Ok(settings) => loaded.settings = settings,
        Err(error) => loaded.problems.push(format!(
            "settings.toml was not used, so the window is the default: {error}"
        )),
    }
    loaded.window = window_of(&loaded.settings, loaded.now, &loaded.zone);
    let endpoints = harness::Endpoints::read();
    let here = |agent: &Agent| harness::runs_here(*agent, &endpoints);
    loaded.local = Agent::ALL.into_iter().filter(here).collect();
    let Some(dir) = store::state_dir() else {
        return loaded;
    };
    match queue::load(&dir) {
        Ok(queue) => loaded.queue = Some(queue),
        Err(error) => loaded.problems.push(error),
    }
    let (readings, hits) = (history::read(&dir), history::read_hits(&dir));
    for agent in Agent::ALL {
        let local = loaded.local.contains(&agent);
        let allowance = work::plan::allowance(agent, &readings, &hits, loaded.now, local);
        loaded.allowances.push((agent, allowance));
        let standing = standing::of(agent, &readings, &hits, loaded.now, local);
        loaded.standings.push((agent, standing.text));
    }
    loaded.entries = ledger::read(&dir);
    for item in loaded.queue.iter().flat_map(|queue| &queue.items) {
        if let Some(started) = item.started.as_ref().filter(|at| at.branch.is_some()) {
            let commits = checkin::commits_since(started.path.as_ref(), started.at);
            loaded.commits.push((item.issue.clone(), commits));
        }
    }
    loaded
}

/// Reads the plan's facts off the window's thread.
pub fn load(id: u64) -> Task<Message> {
    Task::perform(
        async {
            let read = tokio::task::spawn_blocking(read);
            read.await
                .unwrap_or_else(|_| Loaded::empty(now(), Zone::system()))
        },
        move |loaded| {
            let loaded = PlanMessage::Loaded(Arc::new(loaded));
            Message::Work(id, WorkMessage::Plan(loaded))
        },
    )
}

impl super::super::App {
    /// The chats in the window and what each is doing, for the plan's
    /// check-in on the items the person started.
    pub(in crate::app) fn started_chats(&self) -> Vec<Session> {
        use crate::style::Step;
        let session = |pane: &super::super::Pane| {
            let Body::Chat(chat) = &pane.body else {
                return None;
            };
            let state = match chat.activity() {
                Some(Step::Running) => Chat::Running,
                Some(Step::Failed) => Chat::Failed,
                Some(Step::Waiting) => Chat::Waiting,
                _ if chat.transcript.items.is_empty() => Chat::NotSent,
                _ => Chat::Finished,
            };
            Some(Session {
                directory: chat.directory.clone()?,
                chat: state,
            })
        };
        self.panes.values().filter_map(session).collect()
    }
}
