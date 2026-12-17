//! Where comparisons are kept: JSON files under `compare/` in the state
//! folder, beside the chat history. `KRANG_STATE_DIR` moves it, so a test
//! never touches the real one.
//!
//! - `compare/runs/<id>.json`: each prompt run and eval run.
//! - `compare/evals/<id>.json`: each eval set.
//! - `compare/allowed.json`: the fingerprints of eval sets whose commands
//!   the person said yes to.
//! - `compare/folder/`: the empty folder agents answer in.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{EvalSet, Record};

pub fn root(dir: &Path) -> PathBuf {
    dir.join("compare")
}

fn runs_dir(dir: &Path) -> PathBuf {
    root(dir).join("runs")
}

fn sets_dir(dir: &Path) -> PathBuf {
    root(dir).join("evals")
}

fn allowed_file(dir: &Path) -> PathBuf {
    root(dir).join("allowed.json")
}

/// The folder agents are started in: empty, so a read-only agent finds
/// nothing of the person's there.
pub fn folder(dir: &Path) -> std::io::Result<PathBuf> {
    let folder = root(dir).join("folder");
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// The folder the eval sets are read from, made when missing.
pub fn sets_folder(dir: &Path) -> std::io::Result<PathBuf> {
    let folder = sets_dir(dir);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// A new id: the time, this process and a count.
pub fn new_id(kind: &str) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("{kind}-{millis:x}-{:x}-{count:x}", std::process::id())
}

/// An id is a file name, so it may hold only these characters.
pub fn valid_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.len() <= 80 && id.chars().all(plain)
}

fn refused(id: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!("not an id: {id:?}"),
    )
}

/// Writes to a temporary file and renames it over the old one, so a crash
/// mid-write leaves the last good file in place.
fn write(file: &Path, value: &impl serde::Serialize) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    let temporary = file.with_extension("json.tmp");
    std::fs::write(&temporary, json)?;
    std::fs::rename(temporary, file)
}

fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

fn json_files(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| {
            let id = path.file_stem()?.to_str()?.to_string();
            valid_id(&id).then_some((id, path))
        })
        .collect()
}

pub fn save(dir: &Path, record: &Record) -> std::io::Result<()> {
    if !valid_id(record.id()) {
        return Err(refused(record.id()));
    }
    write(&runs_dir(dir).join(format!("{}.json", record.id())), record)
}

pub fn load(dir: &Path, id: &str) -> Option<Record> {
    valid_id(id)
        .then(|| read(&runs_dir(dir).join(format!("{id}.json"))))
        .flatten()
}

/// Every kept run, newest first. A file that cannot be read is left out.
pub fn list(dir: &Path) -> Vec<Record> {
    let mut records: Vec<Record> = json_files(&runs_dir(dir))
        .into_iter()
        .filter_map(|(id, path)| {
            let record: Record = read(&path)?;
            (record.id() == id).then_some(record)
        })
        .collect();
    records.sort_by(|a, b| b.created().cmp(&a.created()).then(b.id().cmp(a.id())));
    records
}

/// Every eval set, by name. The file's name is the set's id.
pub fn sets(dir: &Path) -> Vec<EvalSet> {
    let mut sets: Vec<EvalSet> = json_files(&sets_dir(dir))
        .into_iter()
        .filter_map(|(id, path)| {
            let mut set: EvalSet = read(&path)?;
            set.id = id;
            Some(set)
        })
        .collect();
    sets.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    sets
}

pub fn save_set(dir: &Path, set: &EvalSet) -> std::io::Result<()> {
    if !valid_id(&set.id) {
        return Err(refused(&set.id));
    }
    write(&sets_dir(dir).join(format!("{}.json", set.id)), set)
}

/// The fingerprints of the eval sets whose commands may run.
pub fn allowed(dir: &Path) -> Vec<String> {
    read(&allowed_file(dir)).unwrap_or_default()
}

/// Notes the person's yes to an eval set's commands, as the set is now.
pub fn allow(dir: &Path, fingerprint: &str) -> std::io::Result<()> {
    let mut known = allowed(dir);
    if !known.iter().any(|known| known == fingerprint) {
        known.push(fingerprint.to_string());
    }
    write(&allowed_file(dir), &known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Agent;
    use crate::compare::{Answer, Case, Check, Run};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("krang-compare-store-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(id: &str, created: u64) -> Record {
        Record::Prompt(Run {
            id: String::from(id),
            created,
            prompt: String::from("Name the tide\nin one word"),
            local_only: false,
            answers: vec![Answer::new(Agent::Claude, None)],
            best: None,
        })
    }

    #[test]
    fn runs_read_back_newest_first() {
        let folder = Folder::new("runs");
        for (id, at) in [("old", 100), ("new", 300), ("mid", 200)] {
            assert!(save(&folder.0, &run(id, at)).is_ok());
        }
        let listed: Vec<String> = list(&folder.0).iter().map(|r| r.id().to_string()).collect();
        assert_eq!(listed, ["new", "mid", "old"]);
        assert_eq!(load(&folder.0, "mid"), Some(run("mid", 200)));
        assert_eq!(load(&folder.0, "../mid"), None);
        assert!(save(&folder.0, &run("a/b", 1)).is_err());
        assert_eq!(run("x", 1).title(), "Name the tide");
        // A broken file costs only itself.
        let _ = std::fs::write(runs_dir(&folder.0).join("broken.json"), "{");
        assert_eq!(list(&folder.0).len(), 3);
    }

    #[test]
    fn sets_and_their_yes_are_kept() {
        let folder = Folder::new("sets");
        let set = EvalSet {
            id: String::from("tides"),
            name: String::from("Tides"),
            local_only: true,
            cases: vec![Case {
                name: String::from("one"),
                prompt: String::from("When?"),
                checks: vec![Check::Command {
                    command: String::from("true"),
                }],
            }],
        };
        assert!(save_set(&folder.0, &set).is_ok());
        assert_eq!(sets(&folder.0), std::slice::from_ref(&set));
        assert!(set.needs_yes(&allowed(&folder.0)));
        assert!(allow(&folder.0, &set.fingerprint()).is_ok());
        assert!(allow(&folder.0, &set.fingerprint()).is_ok());
        assert_eq!(allowed(&folder.0).len(), 1);
        assert!(!set.needs_yes(&allowed(&folder.0)));
    }
}
