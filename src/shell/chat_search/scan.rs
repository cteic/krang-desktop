//! The search itself: every saved conversation read on a few threads, the
//! newest first, with what is found handed on as it comes.
//!
//! Only the files in the history's own folder are read. The trash is a
//! folder of its own and is not. Nothing leaves the machine.

use std::borrow::Cow;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::{Folded, Marked, Query, snippet, word_start};
use crate::chat::Agent;
use crate::shell::history::{self, Entry};
use crate::shell::import::Source;

/// Whose messages count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speaker {
    #[default]
    Anyone,
    /// What the person said.
    Me,
    /// What the agent replied.
    Agent,
}

/// Which app a chat was had in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceFilter {
    #[default]
    Anywhere,
    /// Had in this app, not imported.
    Here,
    Imported(Source),
}

impl SourceFilter {
    pub fn fits(self, entry: &Entry) -> bool {
        let source = entry.origin.as_ref().map(|origin| origin.source);
        match self {
            SourceFilter::Anywhere => true,
            SourceFilter::Here => source.is_none(),
            SourceFilter::Imported(wanted) => source == Some(wanted),
        }
    }
}

/// What a search looks for, and where.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Request {
    pub query: Query,
    /// A project's name. None is every project, and chats with none.
    pub project: Option<String>,
    pub agent: Option<Agent>,
    pub speaker: Speaker,
    /// Give the text of chats held to models on this Mac. Off, such a
    /// chat is found but neither its title nor its text is given.
    pub reveal_held: bool,
    /// The app the chat was had in.
    pub from: SourceFilter,
    /// Find imported chats the archive marked as noise.
    pub show_noise: bool,
}

/// One conversation that has every word of the query.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub entry: Entry,
    /// The message that matches best, by its place in the transcript.
    /// None when only the title matches.
    pub item: Option<usize>,
    /// That message's line, marked. None for a held chat not revealed.
    pub line: Option<Marked>,
    /// Higher is better.
    pub score: u32,
}

impl Hit {
    /// The chat is held to this Mac and its text is not given.
    pub fn hidden(&self) -> bool {
        self.line.is_none()
    }
}

/// What a search has found so far.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    /// Best first, then newest.
    pub hits: Vec<Hit>,
    /// Files that could not be read, so were not searched.
    pub damaged: usize,
    /// Conversations read so far, and how many there are to read.
    pub read: usize,
    pub total: usize,
    pub done: bool,
}

/// What a file is read as for a search: the messages and nothing else.
#[derive(Deserialize, Default)]
pub(super) struct Light<'a> {
    #[serde(borrow, default)]
    pub title: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    pub transcript: LightTranscript<'a>,
}

#[derive(Deserialize, Default)]
pub(super) struct LightTranscript<'a> {
    #[serde(borrow, default)]
    pub items: Vec<LightItem<'a>>,
}

#[derive(Deserialize)]
pub(super) struct LightItem<'a> {
    #[serde(borrow, default)]
    kind: Cow<'a, str>,
    #[serde(borrow, default)]
    pub text: Option<Cow<'a, str>>,
}

/// How well one message, or the title, holds the query.
#[derive(Default, Clone, Copy)]
struct Fit {
    terms: usize,
    starts: usize,
}

fn fit(folded: &Folded, query: &Query, seen: &mut [bool]) -> Fit {
    let mut fit = Fit::default();
    for (index, term) in query.terms.iter().enumerate() {
        if let Some(at) = folded.text.find(&term.text) {
            fit.terms += 1;
            seen[index] = true;
            if word_start(&folded.text, at) {
                fit.starts += 1;
            }
        }
    }
    fit
}

/// The query against one conversation's title and messages.
fn judge(entry: &Entry, items: &[LightItem<'_>], request: &Request) -> Option<Hit> {
    let query = &request.query;
    let mut seen = vec![false; query.terms.len()];
    let mut folded = Folded::default();
    let mut best: Option<(usize, Fit)> = None;
    for (index, item) in items.iter().enumerate() {
        let counts = match item.kind.as_ref() {
            "user" => request.speaker != Speaker::Agent,
            "assistant" => request.speaker != Speaker::Me,
            _ => false,
        };
        let Some(text) = item.text.as_deref().filter(|_| counts) else {
            continue;
        };
        folded.fill_plain(text);
        let fit = fit(&folded, query, &mut seen);
        if fit.terms > best.as_ref().map_or(0, |(_, best)| best.terms) {
            best = Some((index, fit));
        }
    }
    // The title is made from what the person said, so it counts only
    // when their messages do.
    let mut title = Fit::default();
    if request.speaker != Speaker::Agent {
        folded.fill_plain(&entry.title);
        title = fit(&folded, query, &mut seen);
    }
    if !seen.iter().all(|seen| *seen) {
        return None;
    }
    let all = query.terms.len();
    let in_message = best.as_ref().map_or(0, |(_, fit)| fit.terms);
    let (item, fit) = match best {
        Some((index, fit)) if fit.terms >= title.terms => (Some(index), fit),
        _ => (None, title),
    };
    let mut score = 10 * fit.terms as u32 + 3 * fit.starts as u32;
    if fit.terms == all {
        score += 100;
    }
    if title.terms == all && in_message < all {
        score += 20;
    }
    let shown = !entry.local_only || request.reveal_held;
    let line = shown.then(
        || match item.and_then(|index| items[index].text.as_deref()) {
            Some(text) => snippet(text, query),
            None => snippet(&entry.title, query),
        },
    );
    Some(Hit {
        entry: entry.clone(),
        item,
        line,
        score,
    })
}

/// Reads one conversation's file and judges it. None for a file that is
/// not a conversation.
fn search_one(dir: &Path, entry: &Entry, request: &Request) -> Result<Option<Hit>, ()> {
    let bytes = std::fs::read(history::chats_dir(dir).join(format!("{}.json", entry.id)))
        .map_err(|_| ())?;
    let light: Light<'_> = serde_json::from_slice(&bytes).map_err(|_| ())?;
    Ok(judge(entry, &light.transcript.items, request))
}

/// Best first, then the newest.
fn rank(hits: &mut [Hit]) {
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(b.entry.updated.cmp(&a.entry.updated))
            .then(a.entry.id.cmp(&b.entry.id))
    });
}

/// How often a search in progress hands on what it has.
const EVERY: Duration = Duration::from_millis(80);

/// Searches the history in `dir`. `part` is handed what is found so far:
/// as soon as the first conversation is found, then now and then, and
/// once more at the end. `stale` is asked between files, and a search
/// that has become stale stops and gives what it has, not done.
pub fn search(
    dir: &Path,
    request: &Request,
    stale: &(dyn Fn() -> bool + Sync),
    part: &mut dyn FnMut(&Found),
) -> Found {
    let (entries, damaged) = history::list_checked(dir);
    let entries: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| request.project.is_none() || entry.project == request.project)
        // An imported chat was had in another app, so no agent of this one
        // said it.
        .filter(|entry| {
            request
                .agent
                .is_none_or(|agent| entry.origin.is_none() && entry.agent == agent)
        })
        .filter(|entry| request.from.fits(entry))
        .filter(|entry| request.show_noise || !entry.noise())
        .collect();
    // The index leaves out the chats that lack a word, unread.
    let may = super::index::may_hold(dir, &request.query);
    let entries: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| may.contains(&entry.id))
        .collect();
    let mut found = Found {
        damaged,
        total: entries.len(),
        ..Found::default()
    };
    let threads = std::thread::available_parallelism()
        .map_or(2, |count| count.get())
        .clamp(1, 6);
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel::<Result<Option<Hit>, ()>>();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let sender = sender.clone();
            let (next, entries) = (&next, &entries);
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = entries.get(index).filter(|_| !stale()) else {
                        break;
                    };
                    if sender.send(search_one(dir, entry, request)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut told = Instant::now();
        let mut fresh = false;
        for result in receiver {
            found.read += 1;
            match result {
                Ok(Some(hit)) => {
                    let first = found.hits.is_empty();
                    found.hits.push(hit);
                    fresh = true;
                    if first {
                        rank(&mut found.hits);
                        part(&found);
                        told = Instant::now();
                        fresh = false;
                    }
                }
                Ok(None) => {}
                Err(()) => found.damaged += 1,
            }
            if fresh && told.elapsed() >= EVERY {
                rank(&mut found.hits);
                part(&found);
                told = Instant::now();
                fresh = false;
            }
        }
    });
    rank(&mut found.hits);
    found.done = !stale();
    part(&found);
    found
}
