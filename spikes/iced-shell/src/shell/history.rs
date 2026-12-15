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

use super::layout::{PaneKind, PaneSpec};
use super::ledger::now_seconds;
use super::projects::name_of;
use crate::chat::transcript::{Item, Transcript};
use crate::chat::{Agent, Mode};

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
        } = &pane.kind
        else {
            return None;
        };
        let name = pane.title.as_deref().map(str::trim).unwrap_or_default();
        Some(Self {
            id: id.to_string(),
            title: title_of(transcript, Some(name)),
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
        })
    }

    /// The pane that carries the conversation on. The transcript keeps the
    /// provider's session id, so the next message resumes that session.
    /// The caller must still read `local_only` and keep the pane off
    /// hosted agents when it is set.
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
            },
        }
    }
}

/// How many messages the person sent.
fn turns(transcript: &Transcript) -> usize {
    let said = |item: &&Item| matches!(item, Item::User { .. });
    transcript.items.iter().filter(said).count()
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
    serde_json::from_str(&text).ok()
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
        if before.transcript == record.transcript {
            record.updated = before.updated;
        }
    }
    if record.title.trim().is_empty() {
        record.title = title_of(&record.transcript, None);
    }
    record
}

/// Writes a conversation to its file and gives back what was written. A
/// conversation in which the person said nothing is not saved: `Ok(None)`.
///
/// Saving the same id again replaces the file. The first save's `created`
/// is kept, and so is a title the person gave with [`rename`]. A turn that
/// is still running is saved as stopped, see the top of this file.
pub fn save(dir: &Path, saved: &Saved) -> std::io::Result<Option<Saved>> {
    if !valid_id(&saved.id) {
        return Err(refused(&saved.id));
    }
    if turns(&saved.transcript) == 0 {
        return Ok(None);
    }
    let _guard = lock();
    let file = chat_file(dir, &saved.id);
    let record = record(saved, read(&file).as_ref());
    std::fs::create_dir_all(chats_dir(dir))?;
    let json = serde_json::to_vec(&record).map_err(std::io::Error::other)?;
    write(&file, &json)?;
    Ok(Some(record))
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
        saved.directory = Some("/Users/demo/src/tonnta".into());
        saved.project = Some("tonnta".into());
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
    fn a_pane_becomes_a_conversation_and_comes_back_as_a_pane() {
        let pane = PaneSpec {
            title: None,
            kind: PaneKind::Chat {
                agent: Agent::Codex,
                directory: Some("/Users/demo/src/tonnta/api".into()),
                mode: Mode::Edit,
                trusted: true,
                transcript: said("Tidy the importer", "Done."),
                model: Some("gpt-x".into()),
            },
        };
        let project = Some("/Users/demo/src/tonnta");
        let saved = Saved::of("c-1", &pane, project, true, 50).unwrap_or_default();
        assert_eq!(saved.title, "Tidy the importer");
        assert_eq!(saved.project.as_deref(), Some("tonnta"));
        assert_eq!((saved.created, saved.turns, saved.named), (50, 1, false));
        assert!(saved.local_only);
        assert_eq!(saved.pane(), pane);

        let named = PaneSpec {
            title: Some("Importer".into()),
            ..pane.clone()
        };
        let saved = Saved::of("c-1", &named, None, false, 50).unwrap_or_default();
        assert_eq!((saved.title.as_str(), saved.named), ("Importer", true));
        assert_eq!(saved.pane(), named);

        let web = PaneSpec {
            title: None,
            kind: PaneKind::Usage,
        };
        assert_eq!(Saved::of("c-1", &web, None, false, 50), None);
    }
}
