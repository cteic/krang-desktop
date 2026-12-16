//! Writes the workspace off the window's thread.
//!
//! A workspace holds every open transcript, so turning a large one into
//! text and writing it takes longer than a frame. One thread does that. It
//! holds at most one workspace that waits, always the newest, so an older
//! save can never land after a newer one.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::layout::Workspace;
use super::store;

/// How long a dropped saver waits for its last write.
const LAST_WRITE: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Desk {
    waiting: Option<Workspace>,
    writing: bool,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    changed: Condvar,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Saver {
    shared: Arc<Shared>,
}

impl Saver {
    /// A saver for a state folder. None when it has no thread to write on.
    pub fn new(dir: PathBuf) -> Option<Self> {
        Self::writing(move |workspace| {
            if let Err(error) = store::save(&dir, workspace) {
                eprintln!("krang-desktop: could not save the workspace: {error}");
            }
        })
    }

    fn writing(write: impl Fn(&Workspace) + Send + 'static) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let desk = Arc::clone(&shared);
        std::thread::Builder::new()
            .name(String::from("saver"))
            .spawn(move || {
                while let Some(workspace) = next(&desk) {
                    write(&workspace);
                    desk.desk().writing = false;
                    desk.changed.notify_all();
                }
            })
            .map_err(|error| eprintln!("krang-desktop: the workspace cannot be saved: {error}"))
            .ok()?;
        Some(Self { shared })
    }

    /// Hands over a workspace to write. It takes the place of one that
    /// still waits.
    pub fn save(&self, workspace: Workspace) {
        self.shared.desk().waiting = Some(workspace);
        self.shared.changed.notify_all();
    }

    /// Waits until everything handed over is written. False when that took
    /// longer than `within`.
    pub fn settle(&self, within: Duration) -> bool {
        let end = Instant::now() + within;
        let mut desk = self.shared.desk();
        while desk.writing || desk.waiting.is_some() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let woken = self.shared.changed.wait_timeout(desk, left);
            desk = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }
}

/// The next workspace to write, once there is one. None when the saver is
/// gone and nothing waits.
fn next(shared: &Shared) -> Option<Workspace> {
    let mut desk = shared.desk();
    loop {
        if let Some(workspace) = desk.waiting.take() {
            desk.writing = true;
            return Some(workspace);
        }
        if desk.closed {
            return None;
        }
        let woken = shared.changed.wait(desk);
        desk = woken.unwrap_or_else(PoisonError::into_inner);
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.settle(LAST_WRITE);
        self.shared.desk().closed = true;
        self.shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(active: usize) -> Workspace {
        Workspace {
            version: super::super::layout::WORKSPACE_VERSION,
            tabs: Vec::new(),
            active,
        }
    }

    #[test]
    fn a_slow_write_is_followed_by_the_newest_and_never_by_an_older_one() {
        let written = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&written);
        let saver = Saver::writing(move |workspace| {
            std::thread::sleep(Duration::from_millis(5));
            log.lock().unwrap().push(workspace.active);
        })
        .unwrap();
        for number in 0..200 {
            saver.save(numbered(number));
            if number % 50 == 0 {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        assert!(saver.settle(Duration::from_secs(5)));
        let written = written.lock().unwrap().clone();
        assert_eq!(written.last(), Some(&199));
        assert!(written.is_sorted(), "{written:?}");
        assert!(written.len() < 200, "each save was written");
    }

    #[test]
    fn the_last_save_is_written_before_the_saver_goes() {
        let written = Arc::new(Mutex::new(None));
        let log = Arc::clone(&written);
        let saver = Saver::writing(move |workspace| {
            std::thread::sleep(Duration::from_millis(60));
            *log.lock().unwrap() = Some(workspace.active);
        })
        .unwrap();
        saver.save(numbered(1));
        std::thread::sleep(Duration::from_millis(10));
        saver.save(numbered(2));
        assert!(!saver.settle(Duration::from_millis(1)));
        drop(saver);
        assert_eq!(*written.lock().unwrap(), Some(2));
    }
}
