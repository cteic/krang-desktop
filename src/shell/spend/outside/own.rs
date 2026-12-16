//! The sessions this app ran, so their turns are not counted a second time.
//!
//! The chat history names the session of each conversation. A conversation
//! can be deleted for good, so each session is also noted, as a hash, in a
//! file of its own.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::records::hash;
use crate::shell::{history, jsonl};

fn file(state: &Path) -> PathBuf {
    state.join("own-sessions.jsonl")
}

/// Keeps a session as one this app ran.
pub fn note(state: &Path, session: &str) -> std::io::Result<()> {
    let session = hash(session);
    let (kept, _) = jsonl::read::<u64>(&file(state));
    if kept.contains(&session) {
        return Ok(());
    }
    jsonl::append(&file(state), &session)
}

#[derive(Deserialize)]
struct Chat {
    transcript: Transcript,
}

#[derive(Deserialize)]
struct Transcript {
    session_id: Option<String>,
}

/// Every session this app is known to have run, hashed. One that only the
/// history names is noted too, so deleting the chat does not lose it.
pub fn sessions(state: &Path) -> HashSet<u64> {
    let mut own: HashSet<u64> = jsonl::read(&file(state)).0.into_iter().collect();
    for folder in [history::chats_dir(state), history::trash_dir(state)] {
        for chat in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let chat = std::fs::read(chat.path()).unwrap_or_default();
            let chat = serde_json::from_slice::<Chat>(&chat).ok();
            let Some(session) = chat.and_then(|chat| chat.transcript.session_id) else {
                continue;
            };
            if own.insert(hash(&session)) {
                let _ = jsonl::append(&file(state), &hash(&session));
            }
        }
    }
    own
}
