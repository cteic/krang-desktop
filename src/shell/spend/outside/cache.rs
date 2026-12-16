//! Finds the record files and reads the ones that changed.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::records::{self, Found, Shape, hash};

/// Raised when what is read from a line changes, so every file is read again.
const VERSION: u32 = 1;
/// How many files are read at once, so a first read leaves the Mac usable.
const READERS: usize = 4;

/// One record file: which it is, as a hash of its path, and its numbers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    key: u64,
    size: u64,
    /// Nanoseconds since 1970.
    modified: u64,
    pub found: Found,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    version: u32,
    files: Vec<Kept>,
}

pub struct Refreshed {
    pub files: Vec<Kept>,
    pub opened: usize,
    pub unread: u64,
}

struct Record {
    shape: Shape,
    path: PathBuf,
    /// The session's id, where the file's place says it.
    name: String,
    key: u64,
    size: u64,
    modified: u64,
}

/// Every file under a folder that `take` wants, links left alone.
fn walk(folder: &Path, take: &mut dyn FnMut(PathBuf)) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(&entry.path(), take),
            Ok(kind) if kind.is_file() => take(entry.path()),
            _ => {}
        }
    }
}

/// The record files last written at `since` or later. An older one has no
/// reply new enough to count.
fn records(home: &Path, since: u64) -> Vec<Record> {
    let mut records = Vec::new();
    let mut add = |shape: Shape, path: PathBuf, name: String| {
        let Some(about) = std::fs::metadata(&path).ok() else {
            return;
        };
        let modified = about.modified().ok();
        let modified = modified
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .unwrap_or_default();
        if modified.as_secs() < since {
            return;
        }
        records.push(Record {
            shape,
            key: hash(&path.to_string_lossy()),
            path,
            name,
            size: about.len(),
            modified: u64::try_from(modified.as_nanos()).unwrap_or(u64::MAX),
        });
    };
    let lines = |path: &Path| path.extension().is_some_and(|kind| kind == "jsonl");
    let stem = |path: &Path| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    for (folder, shape) in [
        (".claude/projects", Shape::Claude),
        (".codex/sessions", Shape::Codex),
        (".codex/archived_sessions", Shape::Codex),
    ] {
        walk(&home.join(folder), &mut |path| {
            if lines(&path) {
                let name = stem(&path);
                add(shape, path, name);
            }
        });
    }
    walk(&home.join(".qwen/projects"), &mut |path| {
        let chats = path
            .parent()
            .is_some_and(|folder| folder.ends_with("chats"));
        if chats && lines(&path) {
            let name = stem(&path);
            add(Shape::Qwen, path, name);
        }
    });
    for (folder, cli) in [("antigravity", false), ("antigravity-cli", true)] {
        let brain = home.join(".gemini").join(folder).join("brain");
        for conversation in std::fs::read_dir(brain).into_iter().flatten().flatten() {
            // The full transcript has the same counts and more words.
            let path = conversation
                .path()
                .join(".system_generated/logs/transcript.jsonl");
            if path.is_file() {
                let name = conversation.file_name().to_string_lossy().into_owned();
                add(Shape::Antigravity(cli), path, name);
            }
        }
    }
    records
}

fn load(state: &Path) -> HashMap<u64, Kept> {
    std::fs::read(state.join("outside-cache.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Cache>(&bytes).ok())
        .filter(|cache| cache.version == VERSION)
        .map(|cache| {
            cache
                .files
                .into_iter()
                .map(|file| (file.key, file))
                .collect()
        })
        .unwrap_or_default()
}

fn save(state: &Path, files: &[Kept]) -> std::io::Result<()> {
    let cache = Cache {
        version: VERSION,
        files: files.to_vec(),
    };
    std::fs::create_dir_all(state)?;
    let next = state.join("outside-cache.json.next");
    std::fs::write(&next, serde_json::to_vec(&cache)?)?;
    std::fs::rename(next, state.join("outside-cache.json"))
}

/// The numbers of every record file, reading only those that are new or
/// changed since the last time.
pub fn refresh(home: &Path, state: &Path, since: u64) -> Refreshed {
    let mut known = load(state);
    let before = known.len();
    let (mut files, mut changed) = (Vec::new(), Vec::new());
    for record in records(home, since) {
        match known.remove(&record.key) {
            Some(kept) if (kept.size, kept.modified) == (record.size, record.modified) => {
                files.push(kept);
            }
            _ => changed.push(record),
        }
    }
    let opened = changed.len();
    // The largest first, so one long file is not left to run alone.
    changed.sort_by_key(|record| std::cmp::Reverse(record.size));
    let next = AtomicUsize::new(0);
    let work = || {
        let mut read = Vec::new();
        while let Some(record) = changed.get(next.fetch_add(1, Ordering::Relaxed)) {
            let found = File::open(&record.path).and_then(|file| {
                records::read(record.shape, &record.name, BufReader::new(file), since)
            });
            read.push(found.map(|found| Kept {
                key: record.key,
                size: record.size,
                modified: record.modified,
                found,
            }));
        }
        read
    };
    let mut unread = 0;
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..READERS.min(opened))
            .map(|_| scope.spawn(work))
            .collect();
        for reader in readers {
            for read in reader.join().unwrap_or_default() {
                match read {
                    Ok(kept) => files.push(kept),
                    Err(_) => unread += 1,
                }
            }
        }
    });
    // A cache that cannot be written only makes the next read slower.
    if opened > 0 || files.len() != before {
        let _ = save(state, &files);
    }
    Refreshed {
        files,
        opened,
        unread,
    }
}
