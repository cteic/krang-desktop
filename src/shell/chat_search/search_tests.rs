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
