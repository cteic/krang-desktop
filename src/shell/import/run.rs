//! One import: read the archive, place each chat, and keep it in the
//! history. Only the app's own `chats/` folder is written.

use std::collections::BTreeSet;
use std::path::Path;

use super::archive::{self, Chat};
use super::place::{Placement, Rules};
use super::{ARCHIVE, Origin};
use crate::chat::transcript::{Item, Transcript};
use crate::chat::{Agent, Mode};
use crate::shell::history::{self, Put, Saved};

/// What a message whose speaker the export lost starts with.
pub const SPEAKER_UNKNOWN: &str = "Speaker not recorded";

/// What one import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub added: usize,
    pub updated: usize,
    pub same: usize,
    /// Chats placed in the Archive, noise left out.
    pub archive: usize,
    pub noise: usize,
    /// Chats held to models on this Mac.
    pub held: usize,
    /// The projects that got at least one chat, the Archive left out.
    pub projects: BTreeSet<String>,
    /// One line for each chat that was not imported, and why.
    pub skipped: Vec<String>,
}

impl Report {
    pub fn total(&self) -> usize {
        self.added + self.updated + self.same
    }

    /// One line for the settings page. Example: "15 chats: 9 in 7
    /// projects, 5 in Archive, 1 hidden as noise. 15 new."
    pub fn summary(&self) -> String {
        let total = self.total();
        let placed = total - self.archive - self.noise;
        let projects = self.projects.len();
        let mut line = format!(
            "{total} {}: {placed} in {projects} {}, {} in {ARCHIVE}, {} hidden as noise.",
            plural(total, "chat", "chats"),
            plural(projects, "project", "projects"),
            self.archive,
            self.noise,
        );
        line.push_str(&match (self.added, self.updated) {
            (0, 0) => String::from(" Nothing new."),
            (added, 0) => format!(" {added} new."),
            (0, updated) => format!(" {updated} changed."),
            (added, updated) => format!(" {added} new, {updated} changed."),
        });
        if !self.skipped.is_empty() {
            let count = self.skipped.len();
            line.push_str(&format!(
                " {count} {} could not be read.",
                plural(count, "chat", "chats")
            ));
        }
        line
    }
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

/// Imports the archive at `archive` into the history in `state`. Refused
/// when the history would be written inside the archive.
pub fn import(state: &Path, archive: &Path, rules: &Rules) -> Result<Report, String> {
    let chats_dir = history::chats_dir(state);
    if let (Ok(archive_real), Ok(state_real)) =
        (std::fs::canonicalize(archive), std::fs::canonicalize(state))
        && (state_real.starts_with(&archive_real) || chats_dir.starts_with(&archive_real))
    {
        return Err(String::from(
            "The app's state folder is inside the archive, so nothing was imported: the archive is never written.",
        ));
    }
    let read = archive::read(archive)?;
    let mut report = Report {
        skipped: read.skipped,
        ..Report::default()
    };
    for chat in read.chats {
        let placement = rules.place(&chat.row, first_message(&chat));
        let saved = saved(&chat, &placement);
        let put = history::put_imported(state, &saved)
            .map_err(|error| format!("The history could not be written: {error}"))?;
        match put {
            Put::Added => report.added += 1,
            Put::Updated => report.updated += 1,
            Put::Same => report.same += 1,
        }
        if placement.noise {
            report.noise += 1;
        } else if placement.project == ARCHIVE {
            report.archive += 1;
        } else {
            report.projects.insert(placement.project.clone());
        }
        report.held += usize::from(placement.local_only);
    }
    history::reindex(state);
    Ok(report)
}

/// What a chat opens with. A message whose speaker was lost counts.
fn first_message(chat: &Chat) -> &str {
    let said = chat.items.iter().find_map(|item| match item {
        Item::User { text } => Some(text.as_str()),
        Item::Note { text } => Some(text.strip_prefix(SPEAKER_UNKNOWN).unwrap_or(text)),
        _ => None,
    });
    said.unwrap_or_default()
}

/// The history's id for a chat: its source and its id in the archive, so
/// a second import writes the same file.
pub fn chat_id(origin: &Origin) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let id = origin.id.trim();
    let candidate = format!("imp-{}-{id}", origin.source.key());
    if id.chars().all(plain) && history::valid_id(&candidate) {
        return candidate;
    }
    format!("imp-{}-{:016x}", origin.source.key(), fnv(id))
}

/// FNV-1a, which is the same on every build and every machine.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn saved(chat: &Chat, placement: &Placement) -> Saved {
    let origin = Origin {
        source: chat.source,
        id: chat.row.id.clone(),
        path: chat.row.path.clone(),
        noise: placement.noise,
        began: chat.row.created,
    };
    let transcript = Transcript {
        items: chat.items.clone(),
        origin: Some(Box::new(origin.clone())),
        ..Transcript::default()
    };
    let title = match chat.row.title.trim() {
        "" => history::title_of(&transcript, None),
        title => title.to_string(),
    };
    let created = chat.row.created;
    let updated = chat.row.updated.max(created);
    Saved {
        id: chat_id(&origin),
        title,
        named: true,
        agent: match chat.source {
            super::Source::Codex => Agent::Codex,
            _ => Agent::Claude,
        },
        model: None,
        directory: placement.directory.clone(),
        project: Some(placement.project.clone()),
        mode: Mode::ReadOnly,
        trusted: false,
        local_only: placement.local_only,
        created,
        updated,
        turns: 0,
        transcript,
        draft: String::new(),
    }
}
