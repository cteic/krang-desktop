//! Search chats: a panel over the window that finds old conversations by
//! what was said in them, and opens one at the message that matched.
//!
//! The search runs on threads of its own, see
//! `crate::shell::chat_search::scan`, so typing never waits for it. Each
//! search has a number. A newer one makes the older stop, and an answer
//! that comes late for an older one is dropped.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::Task;

use crate::chat::Agent;
use crate::shell::chat_search::scan::{self, Found, Hit, Request, SourceFilter, Speaker};
use crate::shell::chat_search::{Query, Unread, index};
use crate::shell::import::Source;
use crate::shell::projects::name_of;

use super::{App, Body, Message, Pane};

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;

pub const SEARCH_INPUT: &str = "search-input";
pub(super) const SEARCH_LIST: &str = "search-list";
/// The most results drawn. The count says when there are more.
pub const SHOWN: usize = 50;

#[derive(Debug, Clone)]
pub enum SearchMessage {
    Typed(String),
    /// Only the project on show, or every project.
    OnlyHere(bool),
    Agent(Option<Agent>),
    Speaker(Speaker),
    /// Show the chats held to this Mac, or hide them again.
    Reveal(bool),
    /// Only chats had in this app, or imported from one other app.
    From(SourceFilter),
    /// Find imported chats the archive marked as noise, or stop.
    Noise(bool),
    /// What search number so-and-so has found so far.
    Found(u64, Found),
    /// Open the result at this place in the list. None is the selected one.
    Open(Option<usize>),
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    /// Nothing typed.
    Waiting,
    Unread(Unread),
    Searching(Found),
    Done(Found),
}

/// The panel while it is open.
pub struct Search {
    pub typed: String,
    /// The name of the project on show when the panel opened. None at Home.
    pub(super) here: Option<String>,
    pub only_here: bool,
    pub agent: Option<Agent>,
    pub speaker: Speaker,
    pub reveal_held: bool,
    pub from: SourceFilter,
    pub show_noise: bool,
    state: State,
    pub selected: usize,
    /// The number of the newest search, which the threads read.
    latest: Arc<AtomicU64>,
    /// The agents the history has chats with, for the agent filter.
    pub(super) agents: Vec<Agent>,
    /// The apps the history has imported chats from, for the source
    /// filter. Empty: the filter is not shown.
    pub(super) sources: Vec<Source>,
    /// The history has imported chats marked as noise.
    pub(super) has_noise: bool,
}

impl Search {
    pub fn new(here: Option<&str>, agents: Vec<Agent>) -> Self {
        Self {
            typed: String::new(),
            here: here.map(name_of),
            only_here: here.is_some(),
            agent: None,
            speaker: Speaker::Anyone,
            reveal_held: false,
            from: SourceFilter::Anywhere,
            show_noise: false,
            state: State::Waiting,
            selected: 0,
            latest: Arc::new(AtomicU64::new(0)),
            agents,
            sources: Vec::new(),
            has_noise: false,
        }
    }

    /// The search to run for what is chosen, or why there is none.
    fn request(&self) -> Result<Request, Option<Unread>> {
        let query = match Query::parse(&self.typed) {
            Ok(query) => query,
            Err(Unread::Empty) => return Err(None),
            Err(unread) => return Err(Some(unread)),
        };
        Ok(Request {
            query,
            project: self.here.clone().filter(|_| self.only_here),
            agent: self.agent,
            speaker: self.speaker,
            reveal_held: self.reveal_held,
            from: self.from,
            show_noise: self.show_noise,
        })
    }

    /// The search the panel is waiting on, and its number.
    pub fn pending(&self) -> Option<(Request, u64)> {
        Some((self.request().ok()?, self.latest.load(Ordering::Relaxed)))
    }

    pub fn found(&self) -> Option<&Found> {
        match &self.state {
            State::Searching(found) | State::Done(found) => Some(found),
            _ => None,
        }
    }

    pub fn hits(&self) -> &[Hit] {
        self.found().map_or(&[], |found| &found.hits)
    }

    pub fn step(&mut self, by: i32) -> Task<Message> {
        let count = self.hits().len().min(SHOWN);
        if count == 0 {
            return Task::none();
        }
        self.selected = (self.selected as i32 + by).rem_euclid(count as i32) as usize;
        let at = self.selected as f32 / (count.max(2) - 1) as f32;
        iced::widget::operation::snap_to(
            SEARCH_LIST,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y: at },
        )
    }

    /// Takes in what search `asked` found. False when it was not the newest.
    pub fn take(&mut self, asked: u64, found: Found) -> bool {
        if asked != self.latest.load(Ordering::Relaxed) {
            return false;
        }
        self.state = match found.done {
            true => State::Done(found),
            false => State::Searching(found),
        };
        self.selected = self.selected.min(self.hits().len().saturating_sub(1));
        true
    }

    /// What the line under the filters says.
    pub fn status(&self) -> String {
        let damaged = |found: &Found| match found.damaged {
            0 => String::new(),
            1 => String::from(" 1 chat file could not be read, so it was not searched."),
            count => format!(" {count} chat files could not be read, so they were not searched."),
        };
        match &self.state {
            State::Waiting => String::from("Type words said in a chat. Quotes find a phrase."),
            State::Unread(_) => String::from("Type 2 letters or more."),
            State::Searching(found) if found.total == 0 => String::from("Searching."),
            State::Searching(found) => {
                format!("Searching, {} of {} chats read.", found.read, found.total)
            }
            State::Done(found) if found.hits.is_empty() => {
                let mut wider = Vec::new();
                if self.only_here && self.here.is_some() {
                    wider.push("Every project");
                }
                if self.agent.is_some() {
                    wider.push("Any agent");
                }
                if self.speaker != Speaker::Anyone {
                    wider.push("Anyone");
                }
                let try_also = match wider.is_empty() {
                    true => String::from("Try fewer words."),
                    false => format!("Try fewer words, or {}.", wider.join(", ")),
                };
                format!(
                    "No chat has all of these words. {try_also}{}",
                    damaged(found)
                )
            }
            State::Done(found) => {
                let count = found.hits.len();
                let mut line = match count {
                    1 => String::from("1 chat."),
                    _ => format!("{count} chats."),
                };
                if count > SHOWN {
                    line.push_str(&format!(" The first {SHOWN} are shown."));
                }
                line + &damaged(found)
            }
        }
    }
}

/// Starts search number `asked` on a thread of its own. What it finds
/// comes back as [`SearchMessage::Found`], first as soon as one chat is
/// found and last when it ends.
fn start(dir: PathBuf, request: Request, asked: u64, latest: Arc<AtomicU64>) -> Task<Message> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let stale = || latest.load(Ordering::Relaxed) != asked;
        scan::search(&dir, &request, &stale, &mut |found| {
            let _ = sender.send(found.clone());
        });
    });
    let answers = iced::futures::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|found| (found, receiver))
    });
    Task::run(answers, move |found| {
        Message::Search(SearchMessage::Found(asked, found))
    })
}

impl App {
    /// Opens the panel, with the palette and the project list shut.
    pub(super) fn open_search(&mut self) -> Task<Message> {
        let place = self.place().map(String::from);
        self.open_search_in(place.as_deref())
    }

    /// Opens the panel on one project, or the Archive, or on everything.
    pub(super) fn open_search_in(&mut self, place: Option<&str>) -> Task<Message> {
        self.palette = None;
        self.switcher = None;
        let mut agents: Vec<Agent> = Vec::new();
        let mut sources: Vec<Source> = Vec::new();
        for entry in &self.recent {
            match &entry.origin {
                Some(origin) if !sources.contains(&origin.source) => sources.push(origin.source),
                Some(_) => {}
                None if !agents.contains(&entry.agent) => agents.push(entry.agent),
                None => {}
            }
        }
        agents.sort_by_key(|agent| Agent::ALL.iter().position(|known| known == agent));
        sources.sort_by_key(|source| Source::ALL.iter().position(|known| known == source));
        let mut search = Search::new(place, agents);
        search.sources = sources;
        search.reveal_held = self.prefs.show_held;
        search.has_noise = self.recent.iter().any(crate::shell::history::Entry::noise);
        self.search = Some(search);
        // The word index is brought up to date while the first words are
        // typed, so the first search does not wait for it.
        if let Some(dir) = self.state_dir.clone() {
            std::thread::spawn(move || index::may_hold(&dir, &Query::default()));
        }
        self.sync_web();
        iced::widget::operation::focus(SEARCH_INPUT)
    }

    /// Runs the search for what the panel holds now.
    fn search_again(&mut self) -> Task<Message> {
        let Some(search) = self.search.as_mut() else {
            return Task::none();
        };
        let asked = search.latest.fetch_add(1, Ordering::Relaxed) + 1;
        search.selected = 0;
        let request = match search.request() {
            Ok(request) => request,
            Err(unread) => {
                search.state = unread.map_or(State::Waiting, State::Unread);
                return Task::none();
            }
        };
        let Some(dir) = self.state_dir.clone() else {
            search.state = State::Done(Found {
                done: true,
                ..Found::default()
            });
            return Task::none();
        };
        let kept = search.found().cloned().unwrap_or_default();
        search.state = State::Searching(Found {
            done: false,
            read: 0,
            ..kept
        });
        start(dir, request, asked, search.latest.clone())
    }

    pub(super) fn search_update(&mut self, message: SearchMessage) -> Task<Message> {
        let Some(search) = self.search.as_mut() else {
            return Task::none();
        };
        match message {
            SearchMessage::Typed(typed) => search.typed = typed,
            SearchMessage::OnlyHere(only) => search.only_here = only,
            SearchMessage::Agent(agent) => search.agent = agent,
            SearchMessage::Speaker(speaker) => search.speaker = speaker,
            SearchMessage::Reveal(reveal) => search.reveal_held = reveal,
            SearchMessage::From(from) => search.from = from,
            SearchMessage::Noise(show) => search.show_noise = show,
            SearchMessage::Found(asked, found) => {
                search.take(asked, found);
                return Task::none();
            }
            SearchMessage::Open(at) => {
                let at = at.unwrap_or(search.selected);
                return self.open_hit(at);
            }
        }
        self.search_again()
    }

    /// Shuts the panel and shows the chat of result `at`, open at the
    /// message that matched with the words marked. A chat that is open
    /// already is shown, not opened twice.
    fn open_hit(&mut self, at: usize) -> Task<Message> {
        let Some(search) = self.search.take() else {
            return Task::none();
        };
        self.sync_web();
        let Some(hit) = search.hits().get(at).cloned() else {
            return self.focus_task();
        };
        let shown = self.reopen(&hit.entry.id);
        let Some(id) = self.pane_holding(&hit.entry.id) else {
            return shown;
        };
        let Some(Pane {
            body: Body::Chat(chat),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return shown;
        };
        shown.chain(chat.open_find(id, Some(&search.typed), hit.item))
    }
}
