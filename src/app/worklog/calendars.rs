//! The calendars a pane shows: reading their kept copies off the window's
//! thread, fetching the old ones, and what each has on a day. The Worklog
//! and Calendar panes each hold one of these.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use iced::Task;

use crate::shell::worklog::feeds::{self, Cached, Gaps, Loaded};
use crate::shell::worklog::zone::Zone;

use super::Message;

/// How old a calendar's copy may be before it is fetched again, in seconds.
const FRESH: u64 = 15 * 60;

/// What to do before the kept copies are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Nothing: only read them.
    Read,
    /// Fetch each calendar whose copy is missing or old.
    Old,
    /// Fetch every calendar.
    All,
}

/// When the files behind the calendars last changed.
pub type Stamp = Option<SystemTime>;

/// What was read of the calendars off the window's thread.
#[derive(Debug, Clone, Default)]
pub struct Fetched {
    /// Each calendar that was not fetched. None when only the kept copies
    /// were read.
    pub failures: Option<Vec<String>>,
    /// None when the reading stopped early: what is on show stays.
    pub loaded: Option<Loaded>,
    pub stamp: Stamp,
}

/// Changes when any pane writes a calendar's copy or takes one away.
fn stamp(dir: &Path) -> Stamp {
    std::fs::metadata(dir.join("calendars"))
        .ok()?
        .modified()
        .ok()
}

/// Fetches the calendars when asked, then reads what is kept of them.
pub fn fetched(dir: &Path, zone: &Zone, now: u64, ask: Ask) -> Fetched {
    // Two panes may ask at one time. The second waits, and then finds the
    // copies the first one fetched.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    // A settings file that is refused names no calendar to fetch.
    let failures = (ask != Ask::Read).then(|| {
        let mut calendars = feeds::load(dir).unwrap_or_default();
        if ask == Ask::Old {
            calendars.retain(|calendar| !fresh(feeds::fetched_at(dir, calendar), now));
        }
        feeds::refresh(dir, &calendars, now)
    });
    let stamp = stamp(dir);
    Fetched {
        failures,
        loaded: Some(feeds::open(dir, zone)),
        stamp,
    }
}

fn fresh(at: Option<u64>, now: u64) -> bool {
    at.is_some_and(|at| now.saturating_sub(at) < FRESH)
}

#[derive(Debug, Default)]
pub struct Calendars {
    /// Whether a calendar is named anywhere.
    pub any: bool,
    /// Why `settings.toml` was not used for calendars, when it was not.
    pub refused: Option<String>,
    /// The last good copy of each calendar.
    pub feeds: Vec<Cached>,
    /// How many events of those copies the viewer does not read in full.
    pub gaps: Gaps,
    pub fetching: bool,
    /// When a fetch was last started, so a failing one is not retried at
    /// every tick.
    attempted: Option<u64>,
    pub failures: Vec<String>,
    stamp: Stamp,
}

impl Calendars {
    /// Reads the settings and the kept copies, after fetching what `ask`
    /// says. All of it is off the window's thread: a calendar can be 20 MB
    /// long.
    pub fn read(
        &mut self,
        dir: Option<&Path>,
        zone: &Zone,
        now: u64,
        ask: Ask,
        done: impl Fn(Fetched) -> Message + Send + 'static,
    ) -> Task<Message> {
        let Some(dir) = dir.map(PathBuf::from) else {
            return Task::none();
        };
        self.fetching = true;
        if ask != Ask::Read {
            self.attempted = Some(now);
        }
        let zone = zone.clone();
        let read = move || fetched(&dir, &zone, now, ask);
        Task::perform(
            async move {
                let read = tokio::task::spawn_blocking(read).await;
                read.unwrap_or_else(|_| Fetched {
                    failures: Some(vec![String::from("the fetch stopped early")]),
                    ..Fetched::default()
                })
            },
            done,
        )
    }

    /// What is due: a fetch when any copy is missing or old and none was
    /// started lately, or a reading when another pane changed the copies.
    pub fn due(&self, dir: Option<&Path>, now: u64) -> Option<Ask> {
        if self.fetching {
            return None;
        }
        let old = self.feeds.iter().any(|cached| !fresh(cached.fetched, now));
        if old && !fresh(self.attempted, now) {
            return Some(Ask::Old);
        }
        (dir.and_then(stamp) != self.stamp).then_some(Ask::Read)
    }

    /// Takes in what was read.
    pub fn take(&mut self, read: Fetched) {
        self.fetching = false;
        if let Some(loaded) = read.loaded {
            self.refused = loaded.refused;
            self.any = !loaded.calendars.is_empty();
            self.feeds = loaded.feeds;
            self.gaps = loaded.gaps;
            self.stamp = read.stamp;
        }
        if let Some(failures) = read.failures {
            self.failures = failures;
        }
    }
}
