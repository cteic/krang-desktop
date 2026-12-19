//! Chat history: every conversation kept as a file of its own, so closing
//! a chat pane does not throw the conversation away.
//!
//! The files are in `chats` beside the saved workspace, one
//! `<id>.json` per conversation. An id is given once and kept for the
//! life of the conversation, so saving again writes the same file.
//!
//! A chat closed in the middle of a turn: the part of the reply that had
//! arrived is kept and marked stopped, as [`Transcript::restored`] does for
//! a workspace saved mid-run. The file never says a run is going, because
//! no run outlives its pane. A later save at the end of the turn writes
//! the whole reply over it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::import::Origin;
use super::layout::{PaneKind, PaneSpec};
use super::ledger::now_seconds;
use super::projects::name_of;
use crate::chat::transcript::{Item, Transcript};
use crate::chat::{Agent, Mode};
use crate::vault::fuzzy;

/// About how long a title made from a message may be, in characters.
pub const TITLE_LIMIT: usize = 60;
/// The title of a conversation in which nothing was said.
pub const UNTITLED: &str = "New chat";

/// One conversation as its file holds it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Saved {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// The person chose the title, so a later save does not replace it
    /// with one made from the first message.
    #[serde(default)]
    pub named: bool,
    #[serde(default)]
    pub agent: Agent,
    /// The model the chat asks for. None is the agent's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// The name of the project's folder, which the sidebar lists it under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default)]
    pub mode: Mode,
    /// Whether the person trusted the directory, as the workspace keeps it.
    #[serde(default)]
    pub trusted: bool,
    /// The chat was opened on a sensitive issue. Reopened, it must stay on
    /// an agent whose model runs on this machine.
    #[serde(default)]
    pub local_only: bool,
    /// When it was first saved, in seconds since 1970.
    #[serde(default)]
    pub created: u64,
    /// When what was said last changed.
    #[serde(default)]
    pub updated: u64,
    /// How many messages the person sent.
    #[serde(default)]
    pub turns: usize,
    #[serde(default)]
    pub transcript: Transcript,
    /// What was typed and not sent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub draft: String,
}

impl Saved {
    /// A chat pane as a conversation to save. `name` is the pane's own
    /// title when the person gave it one. `project` is the tab's project,
    /// as a folder or just its name. Not a chat pane: none.
    pub fn of(
        id: &str,
        pane: &PaneSpec,
        project: Option<&str>,
        local_only: bool,
        now: u64,
    ) -> Option<Self> {
        let PaneKind::Chat {
            agent,
            directory,
            mode,
            trusted,
            transcript,
            model,
            draft,
            ..
        } = &pane.kind
        else {
            return None;
        };
        let name = pane.title.as_deref().map(str::trim).unwrap_or_default();
        Some(Self {
            id: id.to_string(),
            title: match turns(transcript) {
                0 if name.is_empty() => draft_title(draft),
                _ => title_of(transcript, Some(name)),
            },
            named: !name.is_empty(),
            agent: *agent,
            model: model.clone(),
            directory: directory.clone(),
            project: project.map(name_of),
            mode: *mode,
            trusted: *trusted,
            local_only,
            created: now,
            updated: now,
            turns: turns(transcript),
            transcript: transcript.clone(),
            draft: draft.clone(),
        })
    }

    /// The pane that carries the conversation on. The transcript keeps the
    /// provider's session id, so the next message resumes that session.
    pub fn pane(&self) -> PaneSpec {
        PaneSpec {
            title: self.named.then(|| self.title.clone()),
            kind: PaneKind::Chat {
                agent: self.agent,
                directory: self.directory.clone(),
                mode: self.mode,
                trusted: self.trusted,
                transcript: self.transcript.clone().restored(),
                model: self.model.clone(),
                local_only: Some(self.local_only),
                draft: self.draft.clone(),
            },
        }
    }
}

/// Whether a chat from a saved workspace stays on models on this Mac.
/// `mark` is what the workspace says. An older build wrote none, so then
/// the history answers. That build also lost the mark at a restart and
/// wrote a "no" in the history at the next turn. So a "no" counts only for
/// a chat on a hosted agent, which a chat held to this Mac never was.
/// A chat that looks to have come from an issue, with nothing that
/// settles it, is held.
pub fn held_to_local(
    dir: Option<&Path>,
    mark: Option<bool>,
    agent: Agent,
    title: Option<&str>,
    directory: Option<&str>,
    chat: Option<&str>,
) -> bool {
    if let Some(mark) = mark {
        return mark;
    }
    let kept = dir.zip(chat).and_then(|(dir, chat)| load(dir, chat));
    match kept {
        Some(kept) if kept.local_only => true,
        Some(_) if !agent.runs_locally() => false,
        _ => from_issue(title, directory),
    }
}

/// Whether a chat looks to have been opened on an issue: its title has an
/// issue's id in it, or its folder is named after one, as a session
/// worktree is.
fn from_issue(title: Option<&str>, directory: Option<&str>) -> bool {
    let id = |word: &str| {
        word.split_once('-').is_some_and(|(team, rest)| {
            let number = rest.split('-').next().unwrap_or_default();
            team.starts_with(|c: char| c.is_ascii_alphabetic())
                && team.chars().all(|c| c.is_ascii_alphanumeric())
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit())
        })
    };
    let folder = directory.and_then(|path| path.trim_end_matches('/').rsplit('/').next());
    title.is_some_and(|title| title.split_whitespace().any(id)) || folder.is_some_and(id)
}

/// How many messages the person sent.
fn turns(transcript: &Transcript) -> usize {
    let said = |item: &&Item| matches!(item, Item::User { .. });
    transcript.items.iter().filter(said).count()
}

/// What to call a conversation that is only a draft so far: what the first
/// message would be.
fn draft_title(draft: &str) -> String {
    let mut unsent = Transcript::default();
    unsent.items.push(Item::User {
        text: String::from(draft),
    });
    title_of(&unsent, None)
}

/// What to call a conversation. A name the person gave wins. Otherwise it
/// is the first line of the first thing they said, cut at a word to about
/// [`TITLE_LIMIT`] characters.
pub fn title_of(transcript: &Transcript, name: Option<&str>) -> String {
    let name = name.map(str::trim).unwrap_or_default();
    if !name.is_empty() {
        return name.to_string();
    }
    let said = transcript.items.iter().find_map(|item| match item {
        Item::User { text } => Some(text.as_str()),
        _ => None,
    });
    let line = said
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or_default();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return String::from(UNTITLED);
    }
    if line.chars().count() <= TITLE_LIMIT {
        return line;
    }
    let head: String = line.chars().take(TITLE_LIMIT).collect();
    // A cut inside a word steps back to the space before it, unless that
    // would leave less than half the line.
    let whole_word = line.chars().nth(TITLE_LIMIT) == Some(' ');
    let cut = match head.rfind(' ') {
        Some(space) if !whole_word && space >= head.len() / 2 => &head[..space],
        _ => head.as_str(),
    };
    let cut = cut.trim_end_matches(|c: char| !c.is_alphanumeric());
    format!("{cut}…")
}

/// The folder of conversations, beside the saved workspace.
pub fn chats_dir(dir: &Path) -> PathBuf {
    dir.join("chats")
}

fn chat_file(dir: &Path, id: &str) -> PathBuf {
    chats_dir(dir).join(format!("{id}.json"))
}

/// An id is a file name, so it may hold only these characters. `index` is
/// the name of the list's own file.
pub fn valid_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.len() <= 80 && id != "index" && id.chars().all(plain)
}

/// A new conversation's id: the time, this process and a count, so two
/// chats opened in the same instant still differ.
pub fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("chat-{millis:x}-{:x}-{count:x}", std::process::id())
}

/// One change to the folder at a time within this process.
fn lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn refused(id: &str) -> std::io::Error {
    let message = format!("not a conversation id: {id:?}");
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message)
}

/// Writes to a temporary file and renames it over the old one, so a crash
/// mid-write leaves the last good file in place.
fn write(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = file.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, file)
}

fn read(file: &Path) -> Option<Saved> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut saved: Saved = serde_json::from_str(&text).ok()?;
    if saved.title.trim().is_empty() {
        saved.title = title_of(&saved.transcript, None);
    }
    Some(saved)
}

/// The conversation with this id. A missing or unreadable file is none.
pub fn load(dir: &Path, id: &str) -> Option<Saved> {
    if !valid_id(id) {
        return None;
    }
    let mut saved = read(&chat_file(dir, id))?;
    // The file's name is the id the list knows it by.
    saved.id = id.to_string();
    saved.transcript = saved.transcript.restored();
    Some(saved)
}

/// What [`save`] writes for a conversation, given the file it replaces.
fn record(saved: &Saved, before: Option<&Saved>) -> Saved {
    let mut record = saved.clone();
    record.transcript = record.transcript.restored();
    record.turns = turns(&record.transcript);
    if record.updated == 0 {
        record.updated = now_seconds();
    }
    if record.created == 0 {
        record.created = record.updated;
    }
    if let Some(before) = before {
        if before.created != 0 {
            record.created = before.created;
        }
        if before.named && !record.named {
            record.title = before.title.clone();
            record.named = true;
        }
        // Closing a chat saves it again. With nothing new said it keeps
        // its place in the list.
        if before.transcript == record.transcript && before.draft == record.draft {
            record.updated = before.updated;
        }
    }
    if record.title.trim().is_empty() {
        record.title = title_of(&record.transcript, None);
    }
    record
}

/// Writes a conversation to its file and gives back what was written. A
/// conversation in which the person said nothing and typed nothing is not
/// saved: `Ok(None)`.
///
/// Saving the same id again replaces the file. The first save's `created`
/// is kept, and so is a title the person gave with [`rename`]. A turn that
/// is still running is saved as stopped, see the top of this file.
pub fn save(dir: &Path, saved: &Saved) -> std::io::Result<Option<Saved>> {
    if !valid_id(&saved.id) {
        return Err(refused(&saved.id));
    }
    if turns(&saved.transcript) == 0 && saved.draft.trim().is_empty() {
        return Ok(None);
    }
    let _guard = lock();
    let file = chat_file(dir, &saved.id);
    let before = read(&file);
    // An imported chat is read-only. Its pane saves it on close, and the
    // file stays as the import wrote it.
    if let Some(before) = before
        .as_ref()
        .filter(|before| before.transcript.origin.is_some())
    {
        return Ok(Some(before.clone()));
    }
    let record = record(saved, before.as_ref());
    std::fs::create_dir_all(chats_dir(dir))?;
    let json = serde_json::to_vec(&record).map_err(std::io::Error::other)?;
    write(&file, &json)?;
    refresh(dir);
    Ok(Some(record))
}

/// What [`put_imported`] did with a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    Added,
    Updated,
    /// The file already held the same chat, so it was not written.
    Same,
}

/// Keeps an imported chat as it is given, whatever it holds. A file that
/// already has the same chat is left alone, so a second import changes
/// nothing on disk.
pub fn put_imported(dir: &Path, saved: &Saved) -> std::io::Result<Put> {
    if !valid_id(&saved.id) {
        return Err(refused(&saved.id));
    }
    let _guard = lock();
    let file = chat_file(dir, &saved.id);
    let mut record = saved.clone();
    record.turns = turns(&record.transcript);
    let put = match read(&file) {
        Some(before) if before == record => return Ok(Put::Same),
        Some(_) => Put::Updated,
        None => Put::Added,
    };
    std::fs::create_dir_all(chats_dir(dir))?;
    let json = serde_json::to_vec(&record).map_err(std::io::Error::other)?;
    write(&file, &json)?;
    Ok(put)
}

/// Brings the list's own file up to date, after an import wrote many
/// chats without it.
pub fn reindex(dir: &Path) {
    let _guard = lock();
    refresh(dir);
}

/// A conversation as the list shows it: everything but what was said.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub named: bool,
    #[serde(default)]
    pub agent: Agent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub trusted: bool,
    #[serde(default)]
    pub local_only: bool,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub turns: usize,
    /// Where an imported chat came from. None for a chat had here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

impl Entry {
    /// The archive marked it as noise, so it is hidden until asked for.
    pub fn noise(&self) -> bool {
        self.origin.as_ref().is_some_and(|origin| origin.noise)
    }
}

impl Saved {
    pub fn entry(&self) -> Entry {
        Entry {
            id: self.id.clone(),
            title: self.title.clone(),
            named: self.named,
            agent: self.agent,
            model: self.model.clone(),
            directory: self.directory.clone(),
            project: self.project.clone(),
            mode: self.mode,
            trusted: self.trusted,
            local_only: self.local_only,
            created: self.created,
            updated: self.updated,
            turns: self.turns,
            origin: self.transcript.origin.as_deref().cloned(),
        }
    }
}

/// 2 added the origin of imported chats.
const INDEX_VERSION: u32 = 2;

/// The list's own file, `index.json`: one row per conversation file, so
/// listing a thousand conversations reads one file and not a thousand.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    rows: Vec<Row>,
}

/// What the index knows of one file. The size and time say whether the
/// file has changed since the row was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    id: String,
    size: u64,
    /// When the file was last written, in nanoseconds since 1970.
    modified: u64,
    /// None for a file that could not be read. The row stays, so the file
    /// is not read again on every listing.
    #[serde(default)]
    entry: Option<Entry>,
}

fn index_file(dir: &Path) -> PathBuf {
    chats_dir(dir).join("index.json")
}

/// Every conversation file in the folder: its id, size and time written.
fn scan(dir: &Path) -> Vec<(String, u64, u64)> {
    let Ok(folder) = std::fs::read_dir(chats_dir(dir)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for file in folder.flatten() {
        let path = file.path();
        let id = path.file_stem().and_then(|stem| stem.to_str());
        let Some(id) = id.filter(|id| valid_id(id)) else {
            continue;
        };
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let Some(about) = file.metadata().ok().filter(|about| about.is_file()) else {
            continue;
        };
        let modified = about
            .modified()
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_nanos());
        let modified = u64::try_from(modified).unwrap_or(u64::MAX);
        found.push((id.to_string(), about.len(), modified));
    }
    found.sort();
    found
}

/// Every conversation file in the folder: its id, size and the time it
/// was written, in nanoseconds.
pub fn files(dir: &Path) -> Vec<(String, u64, u64)> {
    scan(dir)
}

/// The index brought into line with the files, and written back when it
/// was missing, unreadable or out of date. Only files that are new or
/// changed are read. The caller holds the lock.
fn refresh(dir: &Path) -> Vec<Row> {
    let known: Vec<Row> = std::fs::read_to_string(index_file(dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Index>(&text).ok())
        .filter(|index| index.version == INDEX_VERSION)
        .map(|index| index.rows)
        .unwrap_or_default();
    let mut rows = Vec::new();
    for (id, size, modified) in scan(dir) {
        let same = |row: &&Row| row.id == id && row.size == size && row.modified == modified;
        let row = known.iter().find(same).cloned().unwrap_or_else(|| Row {
            entry: read(&chat_file(dir, &id)).map(|mut saved| {
                saved.id.clone_from(&id);
                saved.entry()
            }),
            id,
            size,
            modified,
        });
        rows.push(row);
    }
    if rows != known && chats_dir(dir).is_dir() {
        let index = Index {
            version: INDEX_VERSION,
            rows: rows.clone(),
        };
        // A list that could not be written is built again next time.
        if let Ok(json) = serde_json::to_vec(&index) {
            let _ = write(&index_file(dir), &json);
        }
    }
    rows
}

/// Every saved conversation, the most recently changed first. A file that
/// cannot be read is left out and the rest are still listed.
pub fn list(dir: &Path) -> Vec<Entry> {
    list_checked(dir).0
}

/// [`list`], and how many files in the folder could not be read.
pub fn list_checked(dir: &Path) -> (Vec<Entry>, usize) {
    let _guard = lock();
    let rows = refresh(dir);
    let damaged = rows.iter().filter(|row| row.entry.is_none()).count();
    let mut entries: Vec<Entry> = rows.into_iter().filter_map(|row| row.entry).collect();
    entries.sort_by(|a, b| {
        b.updated
            .cmp(&a.updated)
            .then(b.created.cmp(&a.created))
            .then(a.id.cmp(&b.id))
    });
    (entries, damaged)
}

/// The conversations of one project, given as its folder or its name.
pub fn list_for(dir: &Path, project: &str) -> Vec<Entry> {
    let name = name_of(project);
    let mut entries = list(dir);
    entries.retain(|entry| entry.project.as_deref() == Some(name.as_str()));
    entries
}

/// The headings [`grouped`] sorts conversations under, in order.
pub const GROUPS: [&str; 5] = ["Today", "Yesterday", "This week", "This month", "Older"];

const DAY: i64 = 24 * 60 * 60;

/// How far this machine's clock is from UTC at a moment, in seconds.
fn local_offset(at: u64) -> i64 {
    let Ok(at) = libc::time_t::try_from(at) else {
        return 0;
    };
    // SAFETY: both pointers are to values that live through the call, and
    // `localtime_r` writes only to the second.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    let filled = !unsafe { libc::localtime_r(&at, &mut parts) }.is_null();
    #[allow(clippy::useless_conversion)]
    let offset = i64::from(parts.tm_gmtoff);
    if filled { offset } else { 0 }
}

/// The sidebar's headings over a list, by when each conversation last
/// changed on this machine's clock. A heading with nothing under it is
/// left out, and the order within a heading is the list's own.
pub fn grouped(entries: &[Entry], now: u64) -> Vec<(&'static str, Vec<Entry>)> {
    grouped_at(entries, now, local_offset(now))
}

/// [`grouped`] for a clock `offset` seconds ahead of UTC. Today and
/// Yesterday are calendar days. This week is the five days before those
/// and This month the rest of the last thirty, so neither empties when a
/// calendar week or month turns over.
pub fn grouped_at(entries: &[Entry], now: u64, offset: i64) -> Vec<(&'static str, Vec<Entry>)> {
    let day =
        |at: u64| (i64::try_from(at).unwrap_or(i64::MAX).saturating_add(offset)).div_euclid(DAY);
    let today = day(now);
    let mut groups: Vec<(&'static str, Vec<Entry>)> =
        GROUPS.iter().map(|label| (*label, Vec::new())).collect();
    for entry in entries {
        let place = match today - day(entry.updated) {
            ..=0 => 0,
            1 => 1,
            2..=6 => 2,
            7..=29 => 3,
            _ => 4,
        };
        groups[place].1.push(entry.clone());
    }
    groups.retain(|(_, entries)| !entries.is_empty());
    groups
}

/// Where deleted conversations wait until the trash is emptied.
pub fn trash_dir(dir: &Path) -> PathBuf {
    chats_dir(dir).join("trash")
}

fn trash_file(dir: &Path, id: &str) -> PathBuf {
    trash_dir(dir).join(format!("{id}.json"))
}

/// Gives a conversation a title the person chose, which later saves keep.
/// An empty title goes back to one made from the first message. The
/// conversation keeps its place in the list. No such conversation: false.
pub fn rename(dir: &Path, id: &str, title: &str) -> std::io::Result<bool> {
    if !valid_id(id) {
        return Err(refused(id));
    }
    let _guard = lock();
    let file = chat_file(dir, id);
    let Some(mut saved) = read(&file) else {
        return Ok(false);
    };
    saved.id = id.to_string();
    saved.named = !title.trim().is_empty();
    saved.title = title_of(&saved.transcript, Some(title));
    let json = serde_json::to_vec(&saved).map_err(std::io::Error::other)?;
    write(&file, &json)?;
    refresh(dir);
    Ok(true)
}

/// Takes a conversation off the list by moving its file to the trash
/// folder. Nothing is removed from the disk until [`empty_trash`], and
/// [`restore`] brings it back. No such conversation: false.
pub fn delete(dir: &Path, id: &str) -> std::io::Result<bool> {
    if !valid_id(id) {
        return Err(refused(id));
    }
    let _guard = lock();
    let file = chat_file(dir, id);
    if !file.is_file() {
        return Ok(false);
    }
    std::fs::create_dir_all(trash_dir(dir))?;
    std::fs::rename(file, trash_file(dir, id))?;
    refresh(dir);
    super::chat_search::index::forget(dir, id);
    Ok(true)
}

/// Puts a deleted conversation back on the list. False when it is not in
/// the trash, or a conversation with its id has been saved since.
pub fn restore(dir: &Path, id: &str) -> std::io::Result<bool> {
    if !valid_id(id) {
        return Err(refused(id));
    }
    let _guard = lock();
    let (from, to) = (trash_file(dir, id), chat_file(dir, id));
    if !from.is_file() || to.exists() {
        return Ok(false);
    }
    std::fs::rename(from, to)?;
    refresh(dir);
    Ok(true)
}

/// The deleted conversations still in the trash, newest first.
pub fn trashed(dir: &Path) -> Vec<Entry> {
    let Ok(folder) = std::fs::read_dir(trash_dir(dir)) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = folder
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let id = path.file_stem()?.to_str().filter(|id| valid_id(id))?;
            let mut saved = read(&path)?;
            saved.id = id.to_string();
            Some(saved.entry())
        })
        .collect();
    entries.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.id.cmp(&b.id)));
    entries
}

/// Removes every file in the trash for good and says how many went. This
/// is the only call here that destroys a conversation.
pub fn empty_trash(dir: &Path) -> std::io::Result<usize> {
    let _guard = lock();
    let Ok(folder) = std::fs::read_dir(trash_dir(dir)) else {
        return Ok(0);
    };
    let mut removed = 0;
    for file in folder.flatten() {
        if file.path().is_file() {
            std::fs::remove_file(file.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Where in a conversation a search found its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Title,
    /// Something the person said.
    Said,
    /// Something the agent replied.
    Reply,
}

/// One conversation a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub entry: Entry,
    pub place: Place,
    /// The matching message's place in the transcript's items. None for a
    /// title.
    pub item: Option<usize>,
    /// The text around the match, on one line.
    pub snippet: String,
}

const SNIPPET_BEFORE: usize = 30;
const SNIPPET_AFTER: usize = 90;

/// Where a lower-case `query` first is in `text`, whatever the case of
/// the text, as a byte offset into `text`.
fn find(text: &str, query: &str) -> Option<usize> {
    if text.is_ascii() {
        return text.to_ascii_lowercase().find(query);
    }
    let lower = text.to_lowercase();
    let at = lower.find(query)?;
    // Lower case can be longer or shorter than the text it came from, so
    // the offset is walked back onto the original.
    let mut passed = 0;
    for (offset, c) in text.char_indices() {
        passed += c.to_lowercase().map(char::len_utf8).sum::<usize>();
        if passed > at {
            return Some(offset);
        }
    }
    Some(text.len())
}

/// A line of `text` around the byte `at`, with an ellipsis at a cut end.
fn snippet(text: &str, at: usize) -> String {
    let before = text[..at].chars().count();
    let start = before.saturating_sub(SNIPPET_BEFORE);
    let total = text.chars().count();
    let end = total.min(before + SNIPPET_AFTER);
    let part: String = text.chars().skip(start).take(end - start).collect();
    let mut line = part.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        line.insert(0, '…');
    }
    if end < total {
        line.push('…');
    }
    line
}

/// The first message in a conversation that holds the query. Only what
/// the person and the agent said is read: no tool steps, notes or errors.
fn find_in(transcript: &Transcript, query: &str) -> Option<(Place, usize, String)> {
    transcript
        .items
        .iter()
        .enumerate()
        .find_map(|(place, item)| {
            let (kind, text) = match item {
                Item::User { text } => (Place::Said, text),
                Item::Assistant { text, .. } => (Place::Reply, text),
                _ => return None,
            };
            let at = find(text, query)?;
            Some((kind, place, snippet(text, at)))
        })
}

/// The conversations that hold the query, whatever its case: first those
/// with it in the title, then those with it in what was said, each newest
/// first and each conversation once. An empty query finds nothing.
///
/// Titles come from the index. The second pass reads every other
/// conversation's file, so its cost grows with all that was ever said.
pub fn search(dir: &Path, query: &str) -> Vec<Hit> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let (mut titled, mut said) = (Vec::new(), Vec::new());
    for entry in list(dir) {
        if let Some(at) = find(&entry.title, &query) {
            titled.push(Hit {
                snippet: snippet(&entry.title, at),
                entry,
                place: Place::Title,
                item: None,
            });
            continue;
        }
        let found =
            read(&chat_file(dir, &entry.id)).and_then(|saved| find_in(&saved.transcript, &query));
        if let Some((place, item, snippet)) = found {
            said.push(Hit {
                entry,
                place,
                item: Some(item),
                snippet,
            });
        }
    }
    titled.append(&mut said);
    titled
}

/// The entries whose titles match what is typed in the switcher, best
/// first, scored as the project switcher scores names. Nothing typed
/// keeps them all in their order.
pub fn matching(entries: &[Entry], query: &str) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return entries.to_vec();
    }
    let mut scored: Vec<(i32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(place, entry)| Some((fuzzy::score(&query, &entry.title)?, place)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .map(|(_, place)| entries[place].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::event::{AgentEvent, Usage};
    use crate::chat::transcript::Status;

    /// A folder of its own for one test.
    pub(super) fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    pub(super) fn said(first: &str, reply: &str) -> Transcript {
        let mut transcript = Transcript::default();
        transcript.send(first.into());
        transcript.apply(AgentEvent::Session("s-1".into()));
        transcript.apply(AgentEvent::Text(reply.into()));
        transcript.apply(AgentEvent::Done(Usage::default()));
        transcript.exit(Some(0), "");
        transcript
    }

    pub(super) fn chat(id: &str, first: &str, at: u64) -> Saved {
        Saved {
            id: id.into(),
            created: at,
            updated: at,
            transcript: said(first, "A reply."),
            ..Saved::default()
        }
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(chats_dir(dir))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "index.json")
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_title_is_the_first_line_said_cut_at_a_word() {
        let title = |text: &str| title_of(&said(text, "ok"), None);
        assert_eq!(
            title("  Fix the login page  \nand more"),
            "Fix the login page"
        );
        assert_eq!(title("\n\n  second   line\twins "), "second line wins");
        let long = "Please look at why the nightly import of the customer ledger fails on Mondays";
        assert_eq!(
            title(long),
            "Please look at why the nightly import of the customer ledger…"
        );
        assert!(title(long).chars().count() <= TITLE_LIMIT + 1);
        // No space to cut at: the cut is by length.
        let solid = "x".repeat(200);
        assert_eq!(title(&solid), format!("{}…", "x".repeat(TITLE_LIMIT)));
        // A cut that lands on the end of a word keeps the word.
        let exact = format!("{} tail", "word ".repeat(12).trim_end());
        assert_eq!(title(&exact), format!("{}…", "word ".repeat(12).trim_end()));
        // Characters wider than a byte are counted as characters.
        let wide = "é".repeat(100);
        assert_eq!(title(&wide).chars().count(), TITLE_LIMIT + 1);
    }

    #[test]
    fn an_empty_chat_is_a_new_chat_and_a_given_name_wins() {
        assert_eq!(title_of(&Transcript::default(), None), UNTITLED);
        assert_eq!(title_of(&said("   \n ", "ok"), None), UNTITLED);
        assert_eq!(title_of(&said("hello", "ok"), Some("  ")), "hello");
        assert_eq!(
            title_of(&said("hello", "ok"), Some(" Ledger bug ")),
            "Ledger bug"
        );
    }

    #[test]
    fn ids_are_safe_file_names_and_differ() {
        let (a, b) = (new_id(), new_id());
        assert_ne!(a, b);
        assert!(valid_id(&a) && valid_id(&b));
        for bad in ["", "../escape", "a/b", "a.json", "index", "sp ace"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(!valid_id(&"a".repeat(81)));
        let dir = temp("ids");
        assert!(save(&dir, &chat("../escape", "hi", 1)).is_err());
        assert_eq!(load(&dir, "../escape"), None);
        assert!(!dir.exists());
    }

    #[test]
    fn a_conversation_saves_and_loads() {
        let dir = temp("round-trip");
        let mut saved = chat("c-1", "Why does the import fail?", 100);
        saved.agent = Agent::Codex;
        saved.model = Some("gpt-x".into());
        saved.directory = Some("/Users/demo/src/tide-times".into());
        saved.project = Some("tide-times".into());
        saved.mode = Mode::Edit;
        saved.trusted = true;
        let written = save(&dir, &saved).ok().flatten();
        let mut expected = saved.clone();
        expected.title = "Why does the import fail?".into();
        expected.turns = 1;
        assert_eq!(written.as_ref(), Some(&expected));
        assert_eq!(load(&dir, "c-1"), Some(expected));
        assert_eq!(files(&dir), ["c-1.json"]);
        assert_eq!(load(&dir, "c-2"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_empty_conversation_is_never_saved() {
        let dir = temp("empty");
        let mut empty = chat("c-1", "hi", 1);
        empty.transcript = Transcript::default();
        assert_eq!(save(&dir, &empty).ok(), Some(None));
        // A note from the agent with nothing said by the person is empty too.
        empty.transcript.apply(AgentEvent::Note("ready".into()));
        assert_eq!(save(&dir, &empty).ok(), Some(None));
        assert!(!chats_dir(&dir).exists());
    }

    #[test]
    fn saving_again_keeps_one_file_and_the_first_date() {
        let dir = temp("again");
        assert!(save(&dir, &chat("c-1", "first", 100)).is_ok());
        let mut later = chat("c-1", "first", 200);
        later.transcript.send("and then?".into());
        later.transcript.apply(AgentEvent::Text("More.".into()));
        later.transcript.exit(Some(0), "");
        assert!(save(&dir, &later).is_ok());
        let back = load(&dir, "c-1").unwrap_or_default();
        assert_eq!((back.created, back.updated, back.turns), (100, 200, 2));
        assert_eq!(files(&dir), ["c-1.json"]);
        // Saved once more with nothing new, as when its pane closes.
        later.updated = 300;
        assert!(save(&dir, &later).is_ok());
        assert_eq!(load(&dir, "c-1").map(|saved| saved.updated), Some(200));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_chat_closed_mid_turn_keeps_the_partial_reply_marked_stopped() {
        let dir = temp("mid-turn");
        let mut running = chat("c-1", "first", 100);
        running.transcript.send("write a long answer".into());
        running
            .transcript
            .apply(AgentEvent::TextDelta("Half of the ans".into()));
        assert_eq!(running.transcript.status, Status::Running);
        assert!(save(&dir, &running).is_ok());
        // The pane's own transcript is untouched: its run goes on.
        assert_eq!(running.transcript.status, Status::Running);
        let back = load(&dir, "c-1").unwrap_or_default();
        assert_eq!(back.transcript.status, Status::Idle);
        assert_eq!(
            back.transcript.items.last(),
            Some(&Item::Assistant {
                text: "Half of the ans".into(),
                streaming: false,
                unconfirmed: false,
                stopped: true,
            })
        );
        assert_eq!(back.transcript.session_id.as_deref(), Some("s-1"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_sensitive_chat_stays_marked_local_only() {
        let dir = temp("local-only");
        let mut sensitive = chat("c-1", "the private issue", 100);
        sensitive.agent = Agent::Qwen;
        sensitive.local_only = true;
        assert!(save(&dir, &sensitive).is_ok());
        assert!(save(&dir, &chat("c-2", "an open issue", 100)).is_ok());
        let back = load(&dir, "c-1").unwrap_or_default();
        assert!(back.local_only);
        assert!(back.agent.runs_locally());
        assert_eq!(load(&dir, "c-2").map(|saved| saved.local_only), Some(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_older_file_with_fields_missing_still_loads() {
        let dir = temp("older");
        let _ = std::fs::create_dir_all(chats_dir(&dir));
        let older = r#"{"id":"c-1","transcript":{"items":[{"kind":"user","text":"hi"},
            {"kind":"assistant","text":"hello"}],"session_id":null,"status":"running"},
            "a_field_from_the_future":1}"#;
        let _ = std::fs::write(chat_file(&dir, "c-1"), older);
        let back = load(&dir, "c-1").unwrap_or_else(|| panic!("the older file loads"));
        assert_eq!(back.agent, Agent::Claude);
        assert_eq!(back.mode, Mode::ReadOnly);
        assert_eq!(
            (back.created, back.local_only, back.named),
            (0, false, false)
        );
        assert_eq!(back.transcript.status, Status::Idle);
        // Junk is no conversation.
        let _ = std::fs::write(chat_file(&dir, "c-2"), "{not json");
        assert_eq!(load(&dir, "c-2"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_chat_with_no_mark_is_held_when_it_may_have_come_from_a_sensitive_issue() {
        let held = |mark, agent, title, directory| {
            held_to_local(None, mark, agent, title, directory, None)
        };
        let worktree = Some("/Users/demo/src/demo-api/worktrees/abc-12-add-thing");
        assert!(held(None, Agent::Local, Some("ABC-12 · Local"), None));
        assert!(held(None, Agent::Claude, None, worktree));
        // The mark decides when there is one.
        assert!(!held(Some(false), Agent::Claude, None, worktree));
        assert!(held(Some(true), Agent::Local, None, None));
        for title in ["Fix the importer", "pre-flight", "utf-8x", "-12"] {
            assert!(!held(
                None,
                Agent::Local,
                Some(title),
                Some("/tmp/demo-api")
            ));
        }
    }

    #[test]
    fn a_pane_becomes_a_conversation_and_comes_back_as_a_pane() {
        let pane = PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent: Agent::Codex,
                directory: Some("/Users/demo/src/tide-times/api".into()),
                mode: Mode::Edit,
                trusted: true,
                transcript: said("Tidy the importer", "Done."),
                model: Some("gpt-x".into()),
                local_only: Some(true),
                draft: "and the exporter".into(),
            },
        };
        let project = Some("/Users/demo/src/tide-times");
        let saved = Saved::of("c-1", &pane, project, true, 50).unwrap_or_default();
        assert_eq!(saved.title, "Tidy the importer");
        assert_eq!(saved.project.as_deref(), Some("tide-times"));
        assert_eq!((saved.created, saved.turns, saved.named), (50, 1, false));
        assert!(saved.local_only);
        assert_eq!(saved.pane(), pane);

        let named = PaneSpec {
            title: Some("Importer".into()),
            ..pane.clone()
        };
        let saved = Saved::of("c-1", &named, None, true, 50).unwrap_or_default();
        assert_eq!((saved.title.as_str(), saved.named), ("Importer", true));
        assert_eq!(saved.pane(), named);

        let web = PaneSpec {
            title: None,
            kind: PaneKind::Usage,
        };
        assert_eq!(Saved::of("c-1", &web, None, false, 50), None);
    }
}

#[cfg(test)]
mod list_tests {
    use super::tests::{chat, temp};
    use super::*;

    fn titles(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    fn rows(dir: &Path) -> Vec<Row> {
        std::fs::read_to_string(index_file(dir))
            .ok()
            .and_then(|text| serde_json::from_str::<Index>(&text).ok())
            .map(|index| index.rows)
            .unwrap_or_default()
    }

    #[test]
    fn the_list_is_newest_first_and_holds_no_transcript() {
        let dir = temp("list");
        assert_eq!(list(&dir), []);
        assert!(!dir.exists());
        for (id, first, at) in [
            ("c-1", "oldest", 100),
            ("c-2", "newest", 300),
            ("c-3", "middle", 200),
        ] {
            assert!(save(&dir, &chat(id, first, at)).is_ok());
        }
        let entries = list(&dir);
        assert_eq!(titles(&entries), ["newest", "middle", "oldest"]);
        assert_eq!(
            Some(&entries[0]),
            load(&dir, "c-2").map(|saved| saved.entry()).as_ref()
        );
        let index = std::fs::read_to_string(index_file(&dir)).unwrap_or_default();
        assert!(index.contains("newest") && !index.contains("A reply."));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_saves_of_one_id_leave_one_file_and_one_row() {
        let dir = temp("one-row");
        assert!(save(&dir, &chat("c-1", "first", 100)).is_ok());
        let mut again = chat("c-1", "first", 200);
        again.transcript.send("more".into());
        assert!(save(&dir, &again).is_ok());
        let files = scan(&dir);
        assert_eq!(files.len(), 1);
        assert_eq!(rows(&dir).len(), 1);
        let entries = list(&dir);
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].updated, entries[0].turns), (200, 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_or_broken_index_is_built_again_from_the_files() {
        let dir = temp("rebuild");
        assert!(save(&dir, &chat("c-1", "one", 100)).is_ok());
        assert!(save(&dir, &chat("c-2", "two", 200)).is_ok());
        let before = list(&dir);
        assert!(std::fs::remove_file(index_file(&dir)).is_ok());
        assert_eq!(list(&dir), before);
        assert_eq!(rows(&dir).len(), 2);
        for junk in ["{not json", r#"{"version":99,"rows":[]}"#] {
            let _ = std::fs::write(index_file(&dir), junk);
            assert_eq!(list(&dir), before, "{junk}");
            assert_eq!(rows(&dir).len(), 2, "{junk}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_stale_index_catches_up_with_the_files() {
        let dir = temp("stale");
        assert!(save(&dir, &chat("c-1", "one", 100)).is_ok());
        assert_eq!(titles(&list(&dir)), ["one"]);
        // Another window wrote a file, changed one and then removed one.
        let other = serde_json::to_string(&chat("c-2", "two", 200)).unwrap_or_default();
        let _ = std::fs::write(chat_file(&dir, "c-2"), other);
        assert_eq!(titles(&list(&dir)), ["two", "one"]);
        let mut changed = chat("c-1", "one", 300);
        changed.title = String::from("one, with a longer title");
        let changed = serde_json::to_string(&changed).unwrap_or_default();
        let _ = std::fs::write(chat_file(&dir, "c-1"), changed);
        assert_eq!(titles(&list(&dir)), ["one, with a longer title", "two"]);
        let _ = std::fs::remove_file(chat_file(&dir, "c-2"));
        assert_eq!(titles(&list(&dir)), ["one, with a longer title"]);
        assert_eq!(rows(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_corrupt_file_is_skipped_and_the_rest_are_listed() {
        let dir = temp("corrupt");
        assert!(save(&dir, &chat("c-1", "one", 100)).is_ok());
        assert!(save(&dir, &chat("c-3", "three", 300)).is_ok());
        let _ = std::fs::write(chat_file(&dir, "c-2"), "{\"id\":\"c-2\",\"transcr");
        // Files that are not conversations are not listed either.
        let _ = std::fs::write(chats_dir(&dir).join("notes.txt"), "hello");
        let _ = std::fs::write(chats_dir(&dir).join("c-4.json.tmp"), "{}");
        assert_eq!(titles(&list(&dir)), ["three", "one"]);
        assert_eq!(load(&dir, "c-2"), None);
        // The index remembers the bad file, so it is not read every time.
        let bad: Vec<Row> = rows(&dir)
            .into_iter()
            .filter(|row| row.entry.is_none())
            .collect();
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].id, "c-2");
        // Saving goes on working beside it, and a mended file comes back.
        assert!(save(&dir, &chat("c-5", "five", 500)).is_ok());
        assert_eq!(titles(&list(&dir)), ["five", "three", "one"]);
        let mended = serde_json::to_string(&chat("c-2", "two", 200)).unwrap_or_default();
        let _ = std::fs::write(chat_file(&dir, "c-2"), mended);
        assert_eq!(titles(&list(&dir)), ["five", "three", "two", "one"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_project_lists_only_its_own_conversations() {
        let dir = temp("project");
        for (id, project, at) in [
            ("c-1", Some("tide-times"), 100),
            ("c-2", Some("siopa"), 200),
            ("c-3", None, 300),
            ("c-4", Some("tide-times"), 400),
        ] {
            let mut saved = chat(id, id, at);
            saved.project = project.map(String::from);
            assert!(save(&dir, &saved).is_ok());
        }
        assert_eq!(titles(&list_for(&dir, "tide-times")), ["c-4", "c-1"]);
        assert_eq!(titles(&list_for(&dir, "/Users/demo/src/siopa")), ["c-2"]);
        assert_eq!(list_for(&dir, "eile"), []);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_sidebar_groups_by_day_on_the_local_clock() {
        let entry = |title: &str, updated: u64| Entry {
            title: title.into(),
            updated,
            ..Entry::default()
        };
        let day = 24 * 60 * 60;
        // Noon UTC on day 1,000.
        let now = 1_000 * day + 12 * 60 * 60;
        let entries = [
            entry("ahead", now + 60),
            entry("this morning", now - 11 * 60 * 60),
            entry("last night", now - 13 * 60 * 60),
            entry("two days", now - 2 * day),
            entry("six days", now - 6 * day),
            entry("a week", now - 7 * day),
            entry("29 days", now - 29 * day),
            entry("30 days", now - 30 * day),
            entry("never", 0),
        ];
        let shown = |offset: i64| -> Vec<(&str, Vec<String>)> {
            grouped_at(&entries, now, offset)
                .into_iter()
                .map(|(label, entries)| {
                    (
                        label,
                        entries.into_iter().map(|entry| entry.title).collect(),
                    )
                })
                .collect()
        };
        let names = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| String::from(*name)).collect()
        };
        assert_eq!(
            shown(0),
            [
                ("Today", names(&["ahead", "this morning"])),
                ("Yesterday", names(&["last night"])),
                ("This week", names(&["two days", "six days"])),
                ("This month", names(&["a week", "29 days"])),
                ("Older", names(&["30 days", "never"])),
            ]
        );
        // Two hours west it is 10:00, so 11 hours ago was yesterday too.
        assert_eq!(shown(-2 * 60 * 60)[0], ("Today", names(&["ahead"])));
        assert_eq!(
            shown(-2 * 60 * 60)[1],
            ("Yesterday", names(&["this morning", "last night"]))
        );
        // Eleven hours east it is 23:00, and all three were today.
        assert_eq!(
            shown(11 * 60 * 60)[0],
            ("Today", names(&["ahead", "this morning", "last night"]))
        );
        // Empty headings are left out, and the real clock is usable.
        assert_eq!(grouped_at(&entries[..1], now, 0).len(), 1);
        assert_eq!(
            grouped(&[entry("now", now_seconds())], now_seconds())[0].0,
            "Today"
        );
        assert!(local_offset(now).abs() <= 14 * 60 * 60 + 60 * 60);
    }
}

#[cfg(test)]
mod change_tests {
    use super::tests::{chat, temp};
    use super::*;
    use crate::chat::event::AgentEvent;

    fn titles(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    #[test]
    fn a_chosen_title_sticks_and_does_not_move_the_conversation() {
        let dir = temp("rename");
        assert!(save(&dir, &chat("c-1", "first words", 100)).is_ok());
        assert!(save(&dir, &chat("c-2", "newer", 200)).is_ok());
        assert_eq!(rename(&dir, "c-1", "  Ledger bug ").ok(), Some(true));
        assert_eq!(titles(&list(&dir)), ["newer", "Ledger bug"]);
        // The pane saves again with the title made from the message.
        let mut again = chat("c-1", "first words", 300);
        again.title = String::from("first words");
        again.transcript.send("more".into());
        assert!(save(&dir, &again).is_ok());
        let back = load(&dir, "c-1").unwrap_or_default();
        assert_eq!(
            (back.title.as_str(), back.named, back.turns),
            ("Ledger bug", true, 2)
        );
        assert_eq!(back.pane().title.as_deref(), Some("Ledger bug"));
        // A name given on the pane later replaces it.
        again.title = String::from("Importer");
        again.named = true;
        assert!(save(&dir, &again).is_ok());
        assert_eq!(titles(&list(&dir)), ["Importer", "newer"]);
        // No title goes back to the first thing said.
        assert_eq!(rename(&dir, "c-1", " ").ok(), Some(true));
        let back = load(&dir, "c-1").unwrap_or_default();
        assert_eq!((back.title.as_str(), back.named), ("first words", false));
        assert_eq!(rename(&dir, "c-9", "x").ok(), Some(false));
        assert!(rename(&dir, "../c-1", "x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_moves_to_the_trash_and_only_emptying_it_removes() {
        let dir = temp("delete");
        assert!(save(&dir, &chat("c-1", "keep me", 100)).is_ok());
        assert!(save(&dir, &chat("c-2", "a slip", 200)).is_ok());
        assert_eq!(delete(&dir, "c-2").ok(), Some(true));
        assert_eq!(titles(&list(&dir)), ["keep me"]);
        assert_eq!(load(&dir, "c-2"), None);
        assert!(trash_file(&dir, "c-2").is_file());
        assert_eq!(titles(&trashed(&dir)), ["a slip"]);
        assert_eq!(search(&dir, "slip"), []);
        // Deleting what is not there changes nothing.
        assert_eq!(delete(&dir, "c-2").ok(), Some(false));
        assert!(delete(&dir, "../c-1").is_err());

        assert_eq!(restore(&dir, "c-2").ok(), Some(true));
        assert_eq!(titles(&list(&dir)), ["a slip", "keep me"]);
        assert_eq!(load(&dir, "c-2").map(|saved| saved.turns), Some(1));
        assert_eq!(restore(&dir, "c-2").ok(), Some(false));

        // An id saved again since is not written over by a restore.
        assert_eq!(delete(&dir, "c-2").ok(), Some(true));
        assert!(save(&dir, &chat("c-2", "a new one", 300)).is_ok());
        assert_eq!(restore(&dir, "c-2").ok(), Some(false));
        assert_eq!(titles(&list(&dir)), ["a new one", "keep me"]);

        assert_eq!(empty_trash(&dir).ok(), Some(1));
        assert_eq!(empty_trash(&dir).ok(), Some(0));
        assert_eq!(trashed(&dir), []);
        assert_eq!(titles(&list(&dir)), ["a new one", "keep me"]);
        assert_eq!(empty_trash(&temp("no-trash")).ok(), Some(0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_finds_titles_first_then_what_was_said() {
        let dir = temp("search");
        let mut old = chat("c-1", "Why is the Ledger import slow?", 100);
        old.transcript.send("thanks".into());
        assert!(save(&dir, &old).is_ok());
        let mut reply = chat("c-2", "Tidy the importer", 300);
        reply.transcript = super::tests::said(
            "Tidy the importer",
            "The importer reads every row twice.\nThe LEDGER table has no index on its date column, which is why the nightly run takes so long to finish.",
        );
        assert!(save(&dir, &reply).is_ok());
        let mut steps = chat("c-3", "Something else", 200);
        steps.transcript.apply(AgentEvent::Tool {
            id: None,
            name: "Read".into(),
            summary: "ledger.rs".into(),
        });
        steps
            .transcript
            .apply(AgentEvent::Note("ledger note".into()));
        steps
            .transcript
            .apply(AgentEvent::Error("ledger failed".into()));
        assert!(save(&dir, &steps).is_ok());
        let _ = std::fs::write(chat_file(&dir, "c-4"), "ledger, but not json");

        let hits = search(&dir, "  lEdGeR ");
        let found: Vec<(&str, Place, Option<usize>)> = hits
            .iter()
            .map(|hit| (hit.entry.id.as_str(), hit.place, hit.item))
            .collect();
        assert_eq!(
            found,
            [("c-1", Place::Title, None), ("c-2", Place::Reply, Some(1))]
        );
        assert_eq!(hits[0].snippet, "Why is the Ledger import slow?");
        assert_eq!(
            hits[1].snippet,
            "…er reads every row twice. The LEDGER table has no index on its date column, which is why the nightly run takes so long t…"
        );
        // What the person said is found too, and a conversation is one hit.
        let hits = search(&dir, "the");
        let found: Vec<(&str, Place)> = hits
            .iter()
            .map(|hit| (hit.entry.id.as_str(), hit.place))
            .collect();
        assert_eq!(found, [("c-2", Place::Title), ("c-1", Place::Title)]);
        let hits = search(&dir, "thanks");
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].place, hits[0].item, hits[0].snippet.as_str()),
            (Place::Said, Some(2), "thanks")
        );
        assert_eq!(search(&dir, "nowhere"), []);
        assert_eq!(search(&dir, "   "), []);
        assert_eq!(search(&temp("search-none"), "ledger"), []);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_ignores_case_in_any_alphabet() {
        assert_eq!(find("Plain ASCII Text", "ascii"), Some(6));
        assert_eq!(find("Sa CHAFÉ inniu", "chafé"), Some(3));
        // The dotted capital I is longer in lower case than in upper.
        let text = "İİİ then CAFÉ";
        let at = find(text, "café").unwrap_or_default();
        assert_eq!(&text[at..], "CAFÉ");
        assert_eq!(snippet(text, at), "İİİ then CAFÉ");
        assert_eq!(find(text, "tea"), None);
        let long = format!("{} needle {}", "é".repeat(200), "ü".repeat(200));
        let line = snippet(&long, find(&long, "needle").unwrap_or_default());
        assert!(line.starts_with('…') && line.ends_with('…') && line.contains(" needle "));
        assert!(line.chars().count() <= SNIPPET_BEFORE + SNIPPET_AFTER + 2);
    }

    #[test]
    fn the_switcher_narrows_by_title_best_first() {
        let entry = |title: &str| Entry {
            title: title.into(),
            ..Entry::default()
        };
        let entries = [
            entry("Tidy the importer"),
            entry("Ledger bug"),
            entry("Blog draft"),
        ];
        assert_eq!(matching(&entries, " "), entries);
        assert_eq!(titles(&matching(&entries, "LB")), ["Ledger bug"]);
        assert_eq!(
            titles(&matching(&entries, "b")),
            ["Blog draft", "Ledger bug"]
        );
        assert_eq!(titles(&matching(&entries, "import")), ["Tidy the importer"]);
        assert_eq!(matching(&entries, "zzz"), []);
    }

    /// A measurement, not a check: `cargo test --lib -- --ignored
    /// --nocapture a_thousand`. It writes 1,000 conversations of 20
    /// messages, about 14 kB each, and times the calls a window makes.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn a_thousand_conversations_cost() {
        use std::time::Instant;

        let dir = temp("thousand");
        let _ = std::fs::create_dir_all(chats_dir(&dir));
        let filler = "The importer reads each row, checks the date and writes it back. ".repeat(7);
        for n in 0..1_000u64 {
            let mut saved = chat(
                &format!("c-{n}"),
                &format!("Question {n} about the importer"),
                n,
            );
            saved.title = title_of(&saved.transcript, None);
            for turn in 0..9 {
                saved.transcript.send(format!("{turn}: {filler}"));
                saved
                    .transcript
                    .apply(AgentEvent::Text(format!("{filler} {filler}")));
            }
            saved.transcript.exit(Some(0), "");
            let json = serde_json::to_vec(&saved).unwrap_or_default();
            let _ = std::fs::write(chat_file(&dir, &saved.id), json);
        }
        let bytes: u64 = scan(&dir).iter().map(|(_, size, _)| size).sum();
        let time = |what: &str, run: &dyn Fn() -> usize| {
            let start = Instant::now();
            let count = run();
            println!(
                "{what}: {:.1} ms ({count})",
                start.elapsed().as_secs_f64() * 1000.0
            );
        };
        println!("1000 conversations, {} kB in all", bytes / 1000);
        time("list, no index yet", &|| list(&dir).len());
        time("list, index in place", &|| list(&dir).len());
        time("search, in 11 titles", &|| {
            search(&dir, "question 12").len()
        });
        time("search, in every reply", &|| {
            search(&dir, "checks the date").len()
        });
        time("search, found nowhere", &|| {
            search(&dir, "not in any of them").len()
        });
        time("save one more", &|| {
            usize::from(save(&dir, &chat("c-new", "one more", 2_000)).is_ok())
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
