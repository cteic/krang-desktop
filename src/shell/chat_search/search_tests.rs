//! The search's rules, each against a state folder of its own.

use std::path::{Path, PathBuf};

use super::scan::{Found, Request, Speaker, search};
use super::{Query, Unread};
use crate::chat::Agent;
use crate::chat::event::{AgentEvent, Usage};
use crate::chat::transcript::{Item, Transcript};
use crate::shell::history::{self, Saved};

pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("krang-search-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A conversation of turns, each what the person said and the reply.
pub(super) fn chat(id: &str, at: u64, turns: &[(&str, &str)]) -> Saved {
    let mut transcript = Transcript::default();
    for (said, reply) in turns {
        transcript.send(String::from(*said));
        transcript.apply(AgentEvent::Text(String::from(*reply)));
        transcript.apply(AgentEvent::Done(Usage::default()));
        transcript.exit(Some(0), "");
    }
    Saved {
        id: id.into(),
        created: at,
        updated: at,
        transcript,
        ..Saved::default()
    }
}

fn keep(dir: &Path, saved: &Saved) {
    assert!(matches!(history::save(dir, saved), Ok(Some(_))));
}

pub(super) fn ask(dir: &Path, typed: &str) -> Found {
    find(dir, request(typed))
}

pub(super) fn request(typed: &str) -> Request {
    Request {
        query: Query::parse(typed).unwrap_or_default(),
        ..Request::default()
    }
}

pub(super) fn find(dir: &Path, request: Request) -> Found {
    search(dir, &request, &|| false, &mut |_| {})
}

fn ids(found: &Found) -> Vec<&str> {
    found.hits.iter().map(|hit| hit.entry.id.as_str()).collect()
}

/// Three chats about an importer, a ledger and a blog.
fn three(dir: &Path) {
    keep(
        dir,
        &chat(
            "c-old",
            100,
            &[
                (
                    "Why is the ledger import slow?",
                    "The date column has no index.",
                ),
                ("thanks", "You're welcome."),
            ],
        ),
    );
    keep(
        dir,
        &chat(
            "c-new",
            300,
            &[
                ("Tidy the importer", "Done."),
                (
                    "And the ledger?",
                    "The LEDGER import reads every row twice.",
                ),
            ],
        ),
    );
    keep(
        dir,
        &chat("c-blog", 200, &[("Draft a post", "Here is a café review.")]),
    );
}

#[test]
fn words_match_in_any_order_best_then_newest() {
    let folder = Folder::new("order");
    three(&folder.0);
    // Both say ledger and import in one message. The newer comes first.
    let found = ask(&folder.0, "import LEDGER");
    assert_eq!(ids(&found), ["c-new", "c-old"]);
    assert!(found.done && found.damaged == 0);
    let first = &found.hits[0];
    let kept = history::load(&folder.0, "c-new").unwrap_or_default();
    let item = first.item.and_then(|item| kept.transcript.items.get(item));
    assert!(
        matches!(item, Some(Item::Assistant { text, .. }) if text.contains("LEDGER import")),
        "{item:?}"
    );
    let line = first.line.clone().unwrap_or_default();
    assert_eq!(line.marked(), ["LEDGER", "import"]);
    // Every word must be in the chat somewhere, not in one message.
    assert_eq!(ids(&ask(&folder.0, "ledger review")), Vec::<&str>::new());
    assert_eq!(ids(&ask(&folder.0, "ledger tidy")), ["c-new"]);
    // A chat with all the words in one message beats one that spreads them.
    let mut spread = chat("c-spread", 400, &[("index", "slow")]);
    spread.title = String::from("Spread");
    spread.named = true;
    keep(&folder.0, &spread);
    assert_eq!(ids(&ask(&folder.0, "slow index")), ["c-spread", "c-old"]);
    keep(&folder.0, &chat("c-one", 50, &[("a slow index", "ok")]));
    assert_eq!(ask(&folder.0, "slow index").hits[0].entry.id, "c-one");
}

#[test]
fn quotes_case_and_accents() {
    let folder = Folder::new("quotes");
    three(&folder.0);
    assert_eq!(
        ids(&ask(&folder.0, "\"ledger import\"")),
        ["c-new", "c-old"]
    );
    assert_eq!(
        ids(&ask(&folder.0, "\"import ledger\"")),
        Vec::<&str>::new()
    );
    assert_eq!(ids(&ask(&folder.0, "CAFE")), ["c-blog"]);
    let line = ask(&folder.0, "cafe").hits[0]
        .line
        .clone()
        .unwrap_or_default();
    assert_eq!(line.marked(), ["café"]);
}

#[test]
fn filters_narrow_by_project_agent_and_speaker() {
    let folder = Folder::new("filters");
    let mut mine = chat("c-1", 100, &[("Explain the ledger", "It is a table.")]);
    mine.project = Some(String::from("tide-times"));
    keep(&folder.0, &mine);
    let mut theirs = chat("c-2", 200, &[("What table?", "The ledger table.")]);
    theirs.agent = Agent::Codex;
    theirs.project = Some(String::from("siopa"));
    keep(&folder.0, &theirs);

    assert_eq!(ids(&ask(&folder.0, "ledger")), ["c-2", "c-1"]);
    let here = Request {
        project: Some(String::from("tide-times")),
        ..request("ledger")
    };
    assert_eq!(ids(&find(&folder.0, here)), ["c-1"]);
    let codex = Request {
        agent: Some(Agent::Codex),
        ..request("ledger")
    };
    assert_eq!(ids(&find(&folder.0, codex)), ["c-2"]);
    let me = Request {
        speaker: Speaker::Me,
        ..request("ledger")
    };
    assert_eq!(ids(&find(&folder.0, me)), ["c-1"]);
    let agent = Request {
        speaker: Speaker::Agent,
        ..request("ledger")
    };
    let found = find(&folder.0, agent);
    assert_eq!(ids(&found), ["c-2"]);
    assert_eq!(found.hits[0].item, Some(1));
    // The title is what the person said, so it does not count for the agent.
    let agent = Request {
        speaker: Speaker::Agent,
        ..request("explain")
    };
    assert_eq!(ids(&find(&folder.0, agent)), Vec::<&str>::new());
}

#[test]
fn a_held_chat_is_found_without_its_title_or_text_until_revealed() {
    let folder = Folder::new("held");
    let mut held = chat("c-1", 100, &[("Payroll for the ledger", "Private sums.")]);
    held.local_only = true;
    held.agent = Agent::Local;
    keep(&folder.0, &held);
    let found = ask(&folder.0, "ledger");
    assert_eq!(ids(&found), ["c-1"]);
    assert!(found.hits[0].hidden());
    let shown = Request {
        reveal_held: true,
        ..request("ledger")
    };
    let found = find(&folder.0, shown);
    assert!(!found.hits[0].hidden());
    assert_eq!(
        found.hits[0].line.clone().unwrap_or_default().marked(),
        ["ledger"]
    );
}

#[test]
fn deleted_chats_damaged_files_and_other_records_are_not_searched() {
    let folder = Folder::new("only-ours");
    three(&folder.0);
    assert_eq!(history::delete(&folder.0, "c-old").ok(), Some(true));
    assert_eq!(ids(&ask(&folder.0, "slow")), Vec::<&str>::new());
    // A damaged file is counted, and the rest are still searched.
    let chats = history::chats_dir(&folder.0);
    let _ = std::fs::write(
        chats.join("c-bad.json"),
        "{\"id\":\"c-bad\",\"transcr ledger",
    );
    // Records of other programs beside the history are never read.
    let other = folder.0.join("projects");
    let _ = std::fs::create_dir_all(&other);
    let _ = std::fs::write(other.join("c-9.json"), "ledger ledger");
    let _ = std::fs::write(chats.join("notes.txt"), "ledger");
    let found = ask(&folder.0, "ledger");
    assert_eq!(ids(&found), ["c-new"]);
    assert_eq!(found.damaged, 1);
    // Restored from the trash, it is found again.
    assert_eq!(history::restore(&folder.0, "c-old").ok(), Some(true));
    assert_eq!(ids(&ask(&folder.0, "slow")), ["c-old"]);
}

#[test]
fn a_stale_search_stops_and_says_it_is_not_done() {
    let folder = Folder::new("stale");
    three(&folder.0);
    let mut parts = 0;
    let found = search(&folder.0, &request("ledger"), &|| true, &mut |_| parts += 1);
    assert!(!found.done);
    assert_eq!(found.read, 0);
    assert_eq!(parts, 1);
    assert_eq!(Query::parse("x"), Err(Unread::TooShort));
}

/// Peak memory of this process so far, in megabytes.
fn peak_mb() -> f64 {
    // SAFETY: `getrusage` writes only to the value it is handed.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    // Bytes on macOS, kilobytes on Linux.
    let scale = if cfg!(target_os = "macos") {
        1.0
    } else {
        1024.0
    };
    usage.ru_maxrss as f64 * scale / 1e6
}

/// Writes a file and asks the system not to keep it in its cache, so the
/// first search reads it from the disk.
fn write_uncached(file: &Path, bytes: &[u8]) {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    let Ok(mut out) = std::fs::File::create(file) else {
        return;
    };
    #[cfg(target_os = "macos")]
    // SAFETY: the descriptor is open for the whole call.
    unsafe {
        libc::fcntl(out.as_raw_fd(), libc::F_NOCACHE, 1);
    }
    let _ = out.write_all(bytes);
}

/// Asks the system to drop a file from its cache. Unverified beyond the
/// times it gives: a cold search that is no slower than a warm one means
/// it did not work.
fn evict(file: &Path) {
    use std::os::fd::AsRawFd;
    let Ok(open) = std::fs::File::open(file) else {
        return;
    };
    let length = open.metadata().map_or(0, |about| about.len() as usize);
    if length == 0 {
        return;
    }
    // SAFETY: the mapping covers the open file and is undone before return.
    unsafe {
        let at = libc::mmap(
            std::ptr::null_mut(),
            length,
            libc::PROT_READ,
            libc::MAP_SHARED,
            open.as_raw_fd(),
            0,
        );
        if at != libc::MAP_FAILED {
            libc::msync(at, length, libc::MS_INVALIDATE);
            libc::munmap(at, length);
        }
    }
}

/// A measurement, not a check:
/// `cargo test --release --lib -- --ignored --nocapture two_thousand`.
/// It writes 2,000 made-up conversations of about 50 kB each, 100 MB in
/// all, and times searches the way the window runs them.
#[test]
#[ignore = "a measurement, run by hand"]
fn two_thousand_chats_cost() {
    use std::time::Instant;

    let folder = Folder::new("two-thousand");
    let chats = history::chats_dir(&folder.0);
    let _ = std::fs::create_dir_all(&chats);
    // Made-up words, so the text has a vocabulary and not one sentence.
    let syllables = [
        "ka", "lo", "mi", "ter", "sun", "dra", "pel", "vo", "ix", "neb", "ru", "sta",
    ];
    let mut seed: u64 = 7;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let word = |next: &mut dyn FnMut() -> u64| {
        let length = 1 + next() % 3;
        (0..length)
            .map(|_| syllables[(next() % syllables.len() as u64) as usize])
            .collect::<String>()
    };
    let mut bytes = 0;
    let start = Instant::now();
    for n in 0..2_000u64 {
        let mut turns = Vec::new();
        for turn in 0..12 {
            let mut said: Vec<String> = (0..40).map(|_| word(&mut next)).collect();
            let mut reply: Vec<String> = (0..640).map(|_| word(&mut next)).collect();
            if n % 200 == 0 && turn == 5 {
                reply.push(String::from("zanzibar ledger"));
            }
            said.push(String::from("importer"));
            reply.push(String::from("the importer, with café"));
            turns.push((said.join(" "), reply.join(" ")));
        }
        let turns: Vec<(&str, &str)> = turns
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let mut saved = chat(&format!("c-{n}"), 1_000 + n, &turns);
        saved.title = history::title_of(&saved.transcript, None);
        saved.project = Some(String::from(if n % 2 == 0 {
            "tide-times"
        } else {
            "siopa"
        }));
        let json = serde_json::to_vec(&saved).unwrap_or_default();
        bytes += json.len();
        write_uncached(&chats.join(format!("c-{n}.json")), &json);
    }
    println!(
        "2000 conversations, {} MB, written in {:.1} s",
        bytes / 1_000_000,
        start.elapsed().as_secs_f64()
    );
    let start = Instant::now();
    let listed = history::list(&folder.0).len();
    println!(
        "the history's own index of {listed}: {:.0} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    println!("peak memory after the history's index: {:.0} MB", peak_mb());
    let start = Instant::now();
    let words = super::index::may_hold(&folder.0, &Query::parse("anything").unwrap_or_default());
    let size = std::fs::metadata(chats.join("search.idx")).map_or(0, |about| about.len());
    println!(
        "the word index, built from nothing: {:.0} ms, {} kB, {} chats may hold 'anything'",
        start.elapsed().as_secs_f64() * 1e3,
        size / 1000,
        words.len()
    );
    for n in 0..2_000 {
        evict(&chats.join(format!("c-{n}.json")));
    }
    println!("peak memory before searching: {:.0} MB", peak_mb());
    let time = |what: &str, typed: &str| {
        let start = Instant::now();
        let mut first = None;
        let found = search(&folder.0, &request(typed), &|| false, &mut |found| {
            if first.is_none() && !found.hits.is_empty() {
                first = Some(start.elapsed());
            }
        });
        println!(
            "{what}: first {} ms, all {:.0} ms, {} found, peak memory {:.0} MB",
            first.map_or(String::from("-"), |at| format!(
                "{:.0}",
                at.as_secs_f64() * 1e3
            )),
            start.elapsed().as_secs_f64() * 1e3,
            found.hits.len(),
            peak_mb()
        );
    };
    time("rare words, cold", "zanzibar ledger");
    time("rare words, warm", "zanzibar ledger");
    time("in every chat, warm", "importer cafe");
    time("found nowhere, warm", "\"not in any\"");
}

#[test]
fn the_word_index_is_put_right_and_matches_the_chats_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("index");
    three(&folder.0);
    let chats = history::chats_dir(&folder.0);
    let words = chats.join("search.idx");
    for id in ["c-old", "c-new", "c-blog"] {
        let file = chats.join(format!("{id}.json"));
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
    assert_eq!(ids(&ask(&folder.0, "slow")), ["c-old"]);
    let mode = std::fs::metadata(&words).map(|about| about.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
    // Deleting a chat takes it out of the index at once.
    assert!(
        std::fs::read_to_string(&words)
            .unwrap_or_default()
            .contains("c-old")
    );
    assert_eq!(history::delete(&folder.0, "c-old").ok(), Some(true));
    let text = std::fs::read_to_string(&words).unwrap_or_default();
    assert!(!text.contains("c-old") && !text.contains("slow"), "{text}");
    // A damaged index is read as empty and built again.
    let _ = std::fs::write(&words, "junk\tc-new\n");
    assert_eq!(ids(&ask(&folder.0, "ledger")), ["c-new"]);
    assert!(
        std::fs::read_to_string(&words)
            .unwrap_or_default()
            .starts_with("krang-chat-words")
    );
    // A chat changed behind the index's back is read again.
    keep(
        &folder.0,
        &chat("c-blog", 500, &[("Draft a post", "About tides now.")]),
    );
    assert_eq!(ids(&ask(&folder.0, "tides")), ["c-blog"]);
    assert_eq!(ids(&ask(&folder.0, "cafe")), Vec::<&str>::new());
}

/// The made-up archive imported beside one chat had in this app.
fn imported(dir: &Path) {
    let rules = crate::shell::import::place::Rules {
        projects: [(
            String::from("tide-times"),
            String::from("/made-up/src/tide-times"),
        )]
        .into(),
        sources: PathBuf::from("/made-up/sources"),
        ..Default::default()
    };
    let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive");
    crate::shell::import::run::import(dir, &archive, &rules).unwrap();
    keep(
        dir,
        &chat(
            "here",
            50,
            &[("the harbour list again", "Read from the file.")],
        ),
    );
}

#[test]
fn imported_chats_are_found_and_filtered_by_source() {
    use super::scan::SourceFilter;
    use crate::shell::import::Source;
    let folder = Folder::new("source");
    imported(&folder.0);
    let titles = |from| {
        let found = find(
            &folder.0,
            Request {
                from,
                ..request("harbour list")
            },
        );
        let mut titles: Vec<String> = found
            .hits
            .iter()
            .map(|hit| hit.entry.title.clone())
            .collect();
        titles.sort();
        titles
    };
    assert_eq!(
        titles(SourceFilter::Anywhere),
        ["Add the harbour list", "the harbour list again"]
    );
    assert_eq!(titles(SourceFilter::Here), ["the harbour list again"]);
    assert_eq!(
        titles(SourceFilter::Imported(Source::ClaudeCode)),
        ["Add the harbour list"]
    );
    assert!(titles(SourceFilter::Imported(Source::Codex)).is_empty());
    // An imported chat was had in another app, so an agent filter of this
    // one leaves it out.
    let claude = find(
        &folder.0,
        Request {
            agent: Some(Agent::Claude),
            ..request("harbour list")
        },
    );
    assert_eq!(ids(&claude), ["here"]);
}

#[test]
fn noise_is_found_only_when_asked_for() {
    let folder = Folder::new("noise");
    imported(&folder.0);
    assert!(ask(&folder.0, "help").hits.is_empty());
    let shown = find(
        &folder.0,
        Request {
            show_noise: true,
            ..request("help")
        },
    );
    assert_eq!(shown.hits.len(), 1);
    assert!(shown.hits[0].entry.noise());
}

#[test]
fn a_held_imported_chat_is_found_without_its_text() {
    let folder = Folder::new("held-import");
    imported(&folder.0);
    let found = ask(&folder.0, "draught bedroom");
    assert_eq!(found.hits.len(), 1);
    assert!(found.hits[0].hidden());
    assert!(found.hits[0].entry.local_only);
}
