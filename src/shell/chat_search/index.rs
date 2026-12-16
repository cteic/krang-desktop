//! A small index of the words in each kept chat, so a search reads only
//! the chats that may hold every word and not all of them.
//!
//! It is `chats/search.idx`, plain text: a line for each chat with its id,
//! size and time written, then a line for each word with the numbers of
//! the chats that have it. A chat whose file has changed since is read
//! again before a search, and a chat whose file is gone is dropped, so an
//! index that is out of date or damaged is put right, never trusted. It
//! has the same file permissions as the chats. Deleting a chat takes it out
//! at once, see [`forget`].

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::scan::Light;
use super::{Folded, Query};
use crate::shell::history;

const HEADER: &str = "krang-chat-words 1";

/// One chat as the index knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chat {
    id: String,
    size: u64,
    modified: u64,
}

#[derive(Debug, Default)]
pub(super) struct Index {
    dir: PathBuf,
    /// None where a chat was dropped since the index was last written.
    chats: Vec<Option<Chat>>,
    words: HashMap<String, Vec<u32>>,
    /// The file's size and time as this index read or wrote it. A file
    /// that differs was changed elsewhere, or damaged, and is read again.
    seen: Option<(u64, std::time::SystemTime)>,
}

fn stamp(dir: &Path) -> Option<(u64, std::time::SystemTime)> {
    let about = std::fs::metadata(file(dir)).ok()?;
    Some((about.len(), about.modified().ok()?))
}

fn file(dir: &Path) -> PathBuf {
    history::chats_dir(dir).join("search.idx")
}

/// The words of a piece of text, folded: runs of letters and digits.
fn words(text: &str, folded: &mut Folded, into: &mut HashSet<String>) {
    folded.fill_plain(text);
    for word in folded.text.split(|c: char| !c.is_alphanumeric()) {
        if word.len() >= 2 && !into.contains(word) {
            into.insert(String::from(word));
        }
    }
}

/// The words of one chat's file: its title and every message.
fn read_words(path: &Path) -> Option<HashSet<String>> {
    let bytes = std::fs::read(path).ok()?;
    let light: Light<'_> = serde_json::from_slice(&bytes).ok()?;
    let mut found = HashSet::new();
    let mut folded = Folded::default();
    words(
        light.title.as_deref().unwrap_or_default(),
        &mut folded,
        &mut found,
    );
    for item in &light.transcript.items {
        if let Some(text) = item.text.as_deref() {
            words(text, &mut folded, &mut found);
        }
    }
    Some(found)
}

impl Index {
    fn read(dir: &Path) -> Self {
        let mut index = Self {
            dir: dir.to_path_buf(),
            seen: stamp(dir),
            ..Self::default()
        };
        let Ok(text) = std::fs::read_to_string(file(dir)) else {
            return index;
        };
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return index;
        }
        for line in lines.by_ref() {
            if line.is_empty() {
                break;
            }
            let mut parts = line.split('\t');
            let chat = (|| {
                Some(Chat {
                    id: String::from(parts.next()?),
                    size: parts.next()?.parse().ok()?,
                    modified: parts.next()?.parse().ok()?,
                })
            })();
            let Some(chat) = chat else {
                return Self {
                    dir: dir.to_path_buf(),
                    seen: stamp(dir),
                    ..Self::default()
                };
            };
            index.chats.push(Some(chat));
        }
        let count = index.chats.len() as u32;
        for line in lines {
            let Some((word, numbers)) = line.split_once('\t') else {
                continue;
            };
            let numbers: Vec<u32> = numbers
                .split(',')
                .filter_map(|number| number.parse().ok())
                .filter(|number| *number < count)
                .collect();
            index.words.insert(String::from(word), numbers);
        }
        index
    }

    /// Writes the index, with the dropped chats left out, then gives it
    /// the permissions of a chat file.
    fn write(&mut self) {
        let mut renumber = vec![u32::MAX; self.chats.len()];
        let mut text = format!("{HEADER}\n");
        let mut kept = 0;
        for (old, chat) in self.chats.iter().enumerate() {
            if let Some(chat) = chat {
                let _ = writeln!(text, "{}\t{}\t{}", chat.id, chat.size, chat.modified);
                renumber[old] = kept;
                kept += 1;
            }
        }
        text.push('\n');
        let mut words: Vec<(&String, &Vec<u32>)> = self.words.iter().collect();
        words.sort();
        for (word, numbers) in words {
            let numbers: Vec<String> = numbers
                .iter()
                .map(|number| renumber[*number as usize])
                .filter(|number| *number != u32::MAX)
                .map(|number| number.to_string())
                .collect();
            if !numbers.is_empty() {
                let _ = writeln!(text, "{word}\t{}", numbers.join(","));
            }
        }
        let target = file(&self.dir);
        let temporary = target.with_extension("idx.tmp");
        if std::fs::write(&temporary, text).is_err() {
            return;
        }
        if let Some(chat) = self.chats.iter().flatten().next() {
            let kept = history::chats_dir(&self.dir).join(format!("{}.json", chat.id));
            if let Ok(about) = std::fs::metadata(kept) {
                let _ = std::fs::set_permissions(&temporary, about.permissions());
            }
        }
        let _ = std::fs::rename(temporary, target);
        *self = Self::read(&self.dir.clone());
    }

    fn drop_chat(&mut self, id: &str) -> bool {
        let mut dropped = false;
        for slot in &mut self.chats {
            if slot.as_ref().is_some_and(|chat| chat.id == id) {
                *slot = None;
                dropped = true;
            }
        }
        dropped
    }

    fn add(&mut self, chat: Chat, found: HashSet<String>) {
        let number = self.chats.len() as u32;
        self.chats.push(Some(chat));
        for word in found {
            self.words.entry(word).or_default().push(number);
        }
    }

    /// Brings the index into line with the files. Only new and changed
    /// files are read, on a few threads. True when anything changed.
    fn refresh(&mut self) -> bool {
        let files = history::files(&self.dir);
        let mut changed = false;
        let known: HashMap<String, Chat> = self
            .chats
            .iter()
            .flatten()
            .map(|chat| (chat.id.clone(), chat.clone()))
            .collect();
        let present: HashSet<&str> = files.iter().map(|(id, _, _)| id.as_str()).collect();
        for id in known.keys().filter(|id| !present.contains(id.as_str())) {
            changed |= self.drop_chat(id);
        }
        let fresh: Vec<Chat> = files
            .into_iter()
            .map(|(id, size, modified)| Chat { id, size, modified })
            .filter(|chat| known.get(&chat.id) != Some(chat))
            .collect();
        let chats = history::chats_dir(&self.dir);
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(2, |count| count.get());
        let (sender, receiver) = std::sync::mpsc::sync_channel(threads * 2);
        std::thread::scope(|scope| {
            for _ in 0..threads.clamp(1, 6) {
                let sender = sender.clone();
                let (next, fresh, chats) = (&next, &fresh, &chats);
                scope.spawn(move || {
                    while let Some(chat) = fresh.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let path = chats.join(format!("{}.json", chat.id));
                        if sender.send((chat.clone(), read_words(&path))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(sender);
            // Each chat's words go in as they come, so only a few chats'
            // words are held at once.
            for (chat, found) in receiver {
                self.drop_chat(&chat.id);
                // A file that cannot be read stays out: the search counts it.
                if let Some(found) = found {
                    self.add(chat, found);
                }
                changed = true;
            }
        });
        changed
    }

    /// The chats that may hold every word of the query. A query word must
    /// be part of a word the chat has.
    fn may_hold(&self, query: &Query) -> HashSet<String> {
        let mut folded = Folded::default();
        let mut wanted = HashSet::new();
        for term in &query.terms {
            words(&term.text, &mut folded, &mut wanted);
        }
        let mut may: Option<HashSet<u32>> = None;
        for part in &wanted {
            let mut holding = HashSet::new();
            for (word, numbers) in &self.words {
                if word.contains(part.as_str()) {
                    holding.extend(numbers.iter().copied());
                }
            }
            may = Some(match may {
                Some(may) => may.intersection(&holding).copied().collect(),
                None => holding,
            });
        }
        let may = may.unwrap_or_else(|| (0..self.chats.len() as u32).collect());
        may.into_iter()
            .filter_map(|number| self.chats.get(number as usize)?.as_ref())
            .map(|chat| chat.id.clone())
            .collect()
    }
}

/// The index of the folder last searched, kept between searches.
fn held() -> MutexGuard<'static, Option<Index>> {
    static HELD: Mutex<Option<Index>> = Mutex::new(None);
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn index_for<'a>(held: &'a mut Option<Index>, dir: &Path) -> &'a mut Index {
    let current = |index: &Index| index.dir == dir && index.seen == stamp(dir);
    if held.as_ref().is_none_or(|index| !current(index)) {
        *held = Some(Index::read(dir));
    }
    held.get_or_insert_with(Index::default)
}

/// The ids of the chats in `dir` that may hold the query, with the index
/// brought up to date first.
pub fn may_hold(dir: &Path, query: &Query) -> HashSet<String> {
    let mut held = held();
    let index = index_for(&mut held, dir);
    if index.refresh() || index.seen.is_none() {
        index.write();
    }
    index.may_hold(query)
}

/// Takes a chat out of the index at once, as when it is deleted.
pub fn forget(dir: &Path, id: &str) {
    let mut held = held();
    let index = index_for(&mut held, dir);
    if index.drop_chat(id) {
        index.write();
    }
}
