//! The calendars a pane shows: reading their kept copies off the window's
//! thread, fetching the old ones, and what each has on a day. The Worklog
//! and Calendar panes each hold one of these.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use iced::widget::column;
use iced::{Element, Task};

use crate::shell::worklog::agenda::MOST_A_DAY;
use crate::shell::worklog::feeds::{self, Cached, Calendar, Gaps, Loaded};
use crate::shell::worklog::looks::{self, Hue, Look};
use crate::shell::worklog::zone::{Zone, clock_text, day_label};
use crate::style::space;

use super::timeline::{Item, What, minute};
use super::{Message, meta};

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
pub type Stamp = [Option<SystemTime>; 3];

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

/// Changes when any pane writes a calendar's copy, adds or removes a
/// calendar, or changes how one is drawn.
fn stamp(dir: &Path) -> Stamp {
    ["calendars", "calendar-links.json", "calendar-looks.json"].map(|name| {
        let found = std::fs::metadata(dir.join(name)).ok()?;
        found.modified().ok()
    })
}

/// Fetches the calendars when asked, then reads what is kept of them.
pub fn fetched(dir: &Path, zone: &Zone, now: u64, ask: Ask) -> Fetched {
    // Two panes may ask at one time. The second waits, and then finds the
    // copies the first one fetched.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    // A settings file that is refused names no calendar to fetch.
    let failures = (ask != Ask::Read).then(|| {
        let (mut calendars, _) = feeds::load(dir);
        if ask == Ask::Old {
            calendars.retain(|calendar| !fresh(feeds::fetched_at(dir, calendar), now));
        }
        feeds::refresh(dir, &calendars, now)
    });
    // A calendar new to the list gets its colour before the stamp is
    // taken, so the file that keeps it does not read as a change.
    let (calendars, _) = feeds::load(dir);
    looks::resolve(dir, &calendars);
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

/// What the calendars have on one day.
#[derive(Debug, Clone, Default)]
pub struct OnDay {
    /// The events with a time.
    pub events: Vec<Item>,
    /// The titles of the events that last the whole day, with the colours
    /// of their calendars.
    pub all_day: Vec<(String, Hue)>,
    /// The calendars with more on the day than is drawn.
    pub crowded: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Calendars {
    /// Each calendar that is named, in the order of its copy in `feeds`.
    pub known: Vec<Calendar>,
    /// How each of them is drawn, in the same order.
    pub looks: Vec<Look>,
    /// Why `settings.toml` was not used for calendars, when it was not.
    refused: Option<String>,
    /// The last good copy of each calendar.
    pub feeds: Vec<Cached>,
    /// How many events of those copies the viewer does not read in full.
    gaps: Gaps,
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
        (dir.map(stamp).unwrap_or_default() != self.stamp).then_some(Ask::Read)
    }

    /// Takes in what was read.
    pub fn take(&mut self, read: Fetched) {
        self.fetching = false;
        if let Some(loaded) = read.loaded {
            self.refused = loaded.refused;
            self.known = loaded.calendars;
            self.looks = loaded.looks;
            self.feeds = loaded.feeds;
            self.gaps = loaded.gaps;
            self.stamp = read.stamp;
        }
        match read.failures {
            Some(failures) => self.failures = failures,
            // One that was removed since has nothing left to say.
            None => self.failures.retain(|line| {
                let named = |known: &Calendar| line.starts_with(&format!("{}: ", known.name));
                self.known.iter().any(named)
            }),
        }
    }

    pub fn on_day(&self, zone: &Zone, day: i64) -> OnDay {
        let mut found = OnDay::default();
        for (at, cached) in self.feeds.iter().enumerate() {
            // A hidden calendar is still kept, and shows again at once.
            let look = self.look(at);
            if !look.shown {
                continue;
            }
            let on_day = cached.feed.on_day(zone, day);
            if on_day.len() >= MOST_A_DAY {
                found.crowded.push(cached.name.clone());
            }
            for shown in on_day {
                if shown.all_day {
                    let title = format!("{} · {}", shown.title, cached.name);
                    found.all_day.push((title, look.hue));
                    continue;
                }
                let clock = |moment| clock_text(zone.wall(moment));
                let (start, end) = (clock(shown.start), clock(shown.end));
                // A zone that was not converted comes before the calendar's
                // name, where a narrow block still shows it.
                let unconverted = shown.unconverted.as_deref();
                let unconverted = unconverted.map(|zone| format!(" {zone} time, not converted"));
                let unconverted = unconverted.unwrap_or_default();
                found.events.push(Item {
                    what: What::Event(look.hue),
                    title: shown.title,
                    note: format!("{start} to {end}{unconverted} · {}", cached.name),
                    start: minute(zone, day, shown.start),
                    end: minute(zone, day, shown.end),
                });
            }
        }
        found
    }

    /// How the calendar at a place in the list is drawn.
    pub fn look(&self, at: usize) -> Look {
        let first = Look {
            hue: Hue::ALL[at % Hue::ALL.len()],
            shown: true,
        };
        self.looks.get(at).copied().unwrap_or(first)
    }

    /// When a calendar's copy was fetched, in words.
    pub fn fetched_words(cached: &Cached, zone: &Zone, now: u64) -> String {
        let Some(at) = cached.fetched.map(|at| at as i64) else {
            return String::from("not fetched yet");
        };
        let clock = clock_text(zone.wall(at));
        if zone.day(at) == zone.day(now as i64) {
            return format!("fetched {clock}");
        }
        format!("fetched {} {clock}", day_label(zone.day(at)))
    }

    /// What is known about each calendar: when it was fetched, what
    /// failed, and what the viewer does not read. It never shows a link.
    /// `place` names what is too full to draw when a calendar is crowded.
    /// It is empty on the page that adds a calendar.
    pub fn notes<'a>(
        &self,
        zone: &Zone,
        now: u64,
        crowded: &[String],
        place: &str,
    ) -> Element<'a, Message> {
        let mut notes = column![].spacing(space::XXS);
        if let Some(refused) = &self.refused {
            let which = match self.known.is_empty() {
                true => "Calendars",
                false => "Some calendars",
            };
            notes = notes.push(meta(format!("{which} are off: {refused}.")));
        } else if self.known.is_empty() && !self.fetching && !place.is_empty() {
            let how = "No calendar is set. Add one in the Calendar tab.";
            notes = notes.push(meta(how));
        }
        let mut fetched: Vec<String> = Vec::new();
        for cached in &self.feeds {
            let words = Self::fetched_words(cached, zone, now);
            fetched.push(format!("{} {words}", cached.name));
        }
        if self.fetching {
            fetched.push(String::from("fetching now"));
        }
        if !fetched.is_empty() {
            notes = notes.push(meta(format!("{}.", fetched.join(", "))));
        }
        if !self.failures.is_empty() {
            let failed = self.failures.join(". ");
            notes = notes.push(meta(format!(
                "Not fetched: {failed}. The last good copy is shown."
            )));
        }
        let Gaps {
            rules,
            zones,
            starts,
        } = self.gaps;
        if rules > 0 {
            notes = notes.push(meta(format!(
                "Repeating events with a rule this app does not read: {rules}. Only the first time of each is shown."
            )));
        }
        if zones > 0 {
            notes = notes.push(meta(format!(
                "Events in another time zone, not converted: {zones}. Each is drawn at its own clock time and names its zone."
            )));
        }
        if !crowded.is_empty() {
            let names = crowded.join(", ");
            notes = notes.push(meta(format!(
                "{place} is full. At most {MOST_A_DAY} events of one calendar are drawn: {names}."
            )));
        }
        if starts > 0 {
            notes = notes.push(meta(format!(
                "Events left out because their start could not be read: {starts}."
            )));
        }
        notes.into()
    }
}
