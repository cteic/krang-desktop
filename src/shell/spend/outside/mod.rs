//! Turns run outside this app: what the other coding apps on this Mac wrote
//! in their own session records, summed by app and day.
//!
//! Nothing here starts a program, and no file is changed but two of the
//! app's own in the state folder. `outside-cache.json` has the numbers of
//! each record file, so the next read opens only what changed.
//! `own-sessions.jsonl` has the hash of each session this app ran, which is
//! how those turns are left out. Neither has a word, a path or a name from
//! a record.

mod antigravity;
mod cache;
mod claude;
mod codex;
mod own;
mod qwen;
pub mod records;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use super::history::Reading;
use super::{Clock, DAY, Span};
use crate::chat::Agent;
use records::{App, Found, Row};

pub use own::note;

/// What one app used on one local day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used {
    pub day: i64,
    pub app: App,
    pub turns: u64,
    /// Tokens sent fresh. The two cached counts are not in it.
    pub input: u64,
    pub read: u64,
    pub written: u64,
    pub output: u64,
}

impl Used {
    fn none(day: i64, app: App) -> Self {
        Self {
            day,
            app,
            turns: 0,
            input: 0,
            read: 0,
            written: 0,
            output: 0,
        }
    }

    fn add(&mut self, other: &Used) {
        self.turns += other.turns;
        self.input += other.input;
        self.read += other.read;
        self.written += other.written;
        self.output += other.output;
    }

    /// Tokens in and out that were not read from or written to a cache.
    pub fn fresh(&self) -> u64 {
        self.input + self.output
    }
}

/// The last 30 local days outside this app.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outside {
    /// When the records were read, in seconds since 1970.
    pub at: u64,
    /// Newest day first, then by app. A day with nothing is not there.
    pub days: Vec<Used>,
    /// Turns this app ran, found in the same records and left out.
    pub left_out: u64,
    /// Lines that are damaged or of a shape this build does not know.
    pub skipped: u64,
    /// Files that could not be opened.
    pub unread: u64,
    /// The record files that count, and how many had to be opened.
    pub files: usize,
    pub opened: usize,
    /// The newest allowance in Codex's records.
    pub limits: Option<Reading>,
}

impl Outside {
    /// The days of a span that ends today.
    pub fn within(&self, span: Span, clock: Clock) -> impl Iterator<Item = &Used> {
        let first = clock.today() - span.days() + 1;
        let shown = first..=clock.today();
        self.days
            .iter()
            .filter(move |used| shown.contains(&used.day))
    }

    /// One sum for each app over a span, most fresh tokens first.
    pub fn by_app(&self, span: Span, clock: Clock) -> Vec<Used> {
        let mut sums: Vec<Used> = Vec::new();
        for used in self.within(span, clock) {
            let at = sums.iter().position(|sum| sum.app == used.app);
            let at = at.unwrap_or_else(|| {
                sums.push(Used::none(used.day, used.app));
                sums.len() - 1
            });
            sums[at].add(used);
        }
        sums.sort_by_key(|sum| (std::cmp::Reverse(sum.fresh()), sum.app));
        sums
    }
}

/// Reads the records under a home folder. This can open thousands of files
/// the first time, so call it away from the window's own thread.
pub fn read(home: &Path, state: &Path, clock: Clock) -> Outside {
    // Two panes that open together read one after the other, and the second
    // finds everything in the cache.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let first = (clock.today() - Span::Month.days() + 1) * DAY as i64 - clock.offset;
    let since = u64::try_from(first).unwrap_or(0);
    let kept = cache::refresh(home, state, since);
    let found: Vec<&Found> = kept.files.iter().map(|file| &file.found).collect();
    let (days, left_out) = sum(&found, &own::sessions(state), clock);
    let limits = found.iter().filter_map(|found| found.limits.as_ref());
    Outside {
        at: clock.now,
        days,
        left_out,
        skipped: found.iter().map(|found| found.skipped).sum(),
        unread: kept.unread,
        files: kept.files.len(),
        opened: kept.opened,
        limits: limits
            .max_by_key(|(at, _)| *at)
            .map(|(at, meters)| Reading {
                at: *at,
                agent: Agent::Codex,
                meters: meters.clone(),
            }),
    }
}

/// Sums replies by day and app, and counts the turns that were left out
/// because this app ran their session. A reply copied to a second file, as
/// when a session is resumed, counts once.
fn sum(found: &[&Found], own: &HashSet<u64>, clock: Clock) -> (Vec<Used>, u64) {
    let mut replies: HashMap<u64, (App, bool, Row)> = HashMap::new();
    for part in found.iter().flat_map(|found| &found.parts) {
        let ours = own.contains(&part.session);
        for row in &part.rows {
            let kept = replies.entry(row.id).or_insert((part.app, ours, *row));
            kept.1 |= ours;
            kept.2.output = kept.2.output.max(row.output);
            kept.2.turn = kept.2.turn.max(row.turn);
        }
    }
    let mut days: HashMap<(i64, App), Used> = HashMap::new();
    let mut day = |at: u64, app: App, used: &dyn Fn(&mut Used)| {
        let day = clock.day(at);
        used(days.entry((day, app)).or_insert(Used::none(day, app)));
    };
    // A turn is on the day of its last reply, as this app's own turns are.
    let mut turns: HashMap<u64, (App, bool, u64)> = HashMap::new();
    for (app, ours, row) in replies.values() {
        if row.turn != 0 {
            let turn = turns.entry(row.turn).or_insert((*app, *ours, row.at));
            if row.at >= turn.2 {
                *turn = (*app, *ours, row.at);
            }
        }
        if !ours {
            day(row.at, *app, &|used| {
                used.input += row.input;
                used.read += row.read;
                used.written += row.written;
                used.output += row.output;
            });
        }
    }
    let mut left_out = 0;
    for (app, ours, at) in turns.values() {
        if *ours {
            left_out += 1;
        } else {
            day(*at, *app, &|used| used.turns += 1);
        }
    }
    let mut days: Vec<Used> = days.into_values().collect();
    days.sort_by_key(|used| (std::cmp::Reverse(used.day), used.app));
    (days, left_out)
}

#[cfg(test)]
mod tests;
