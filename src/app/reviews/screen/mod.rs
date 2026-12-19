//! The screen that reads one pull request or one local branch, a file at
//! a time. It is laid out for one person with many stacked changes to
//! read: see `docs/reviewing.md` for what it is for and the keys.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Rectangle;

use crate::review::Pull;
use crate::review::diff::File;
use crate::review::local::Branch;
use crate::review::marks::{Mark, Record, Seen, Subject};
use crate::review::noise;
use crate::review::repo::Repo;
use crate::review::source::Reading;
use crate::review::words::{fresh, line_prints};

mod about;
mod facts;
mod fetch;
mod keys;
mod list;
mod paint;
mod posting;
mod rows;
mod sheet;
mod state;
mod talk;
mod update;
mod view;

/// What the self-test does that no key does.
pub mod for_test {
    use super::*;
    use iced::widget::text_editor::Action;

    /// Writes a note in the open box and keeps it.
    pub fn note(typed: Action) -> Vec<ScreenMessage> {
        let messages = [TalkMessage::Typed(typed), TalkMessage::Keep];
        messages.map(ScreenMessage::Talk).to_vec()
    }

    /// Marks the note in the open box a follow-up, a bug of high
    /// severity, without keeping it.
    pub fn labelled() -> Vec<ScreenMessage> {
        use crate::review::feedback::{Category, Kind, Severity};
        let messages = [
            TalkMessage::Kind(Kind::FollowUp),
            TalkMessage::Category(Category::Bug),
            TalkMessage::Severity(Severity::High),
        ];
        messages.map(ScreenMessage::Talk).to_vec()
    }

    /// Writes a comment and asks for the page that shows it.
    pub fn look(typed: Action) -> Vec<ScreenMessage> {
        let messages = [PostMessage::Typed(typed), PostMessage::Look];
        messages.map(ScreenMessage::Post).to_vec()
    }

    /// Makes the first file one that was viewed before its last changed
    /// lines were written.
    pub fn older(screen: &mut Screen) {
        let Some(entry) = screen.entries.first_mut() else {
            return;
        };
        let mut seen = Seen::of(&entry.file, "");
        seen.print = 0;
        seen.lines.truncate(seen.lines.len() * 2 / 3);
        screen.record.seen.insert(entry.file.path.clone(), seen);
        *entry = Entry::of(entry.file.clone(), &screen.record);
    }
}

#[cfg(test)]
mod facts_tests;
#[cfg(test)]
mod tests;

pub use fetch::read;
pub use keys::{Act, act};
use paint::Paint;
pub use posting::poster;
use posting::{PostMessage, Posting};
use sheet::{Remark, Row, Sheet};
use talk::{Dock, TalkMessage};

#[derive(Debug, Clone)]
pub enum ScreenMessage {
    Read(Arc<Result<Reading, String>>),
    /// How the change stands to its base, from git on this Mac.
    Local(Arc<facts::Local>),
    /// A file's colours, by its path.
    Painted(String, Arc<Vec<Paint>>),
    /// A whole file, for the lines its diff leaves out.
    Whole(String, Arc<Result<Vec<String>, String>>),
    Bounds(Rectangle),
    /// How far down the diff is, and how high the part in view is.
    Scrolled(f32, f32),
    /// The list of files was scrolled.
    Listed(f32),
    Act(Act),
    /// Show a file, or with None what the change is about.
    Show(Option<usize>),
    /// Show a file at one of its lines, by the line's place in the diff.
    Find(usize, usize),
    Talk(TalkMessage),
    Post(PostMessage),
    /// A press on a row: the keys act on it from now on.
    Press(usize),
}

/// What the pane does after the screen has taken a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Stay,
    /// Go back to the queue.
    Leave,
    /// Go to the next review to read, or to the one before.
    Move(i32),
}

/// What is being read.
#[derive(Debug, Clone)]
pub struct Target {
    pub subject: Subject,
    /// The project's folder, where git is asked.
    pub folder: String,
    pub repo: Option<Repo>,
    pub change: Work,
    /// The account `gh` is signed in as.
    pub viewer: String,
    /// Its place in its stack from the base up, and the stack's length.
    pub place: Option<(usize, usize)>,
    /// When the queue was read, as `09:00`: what GitHub said is from then.
    pub read: Option<String>,
    /// Where a pull request's branch is checked out here, if it is.
    pub worktree: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Work {
    Pull(Box<Pull>),
    Branch(Box<Branch>),
}

impl Target {
    pub fn title(&self) -> String {
        match &self.change {
            Work::Pull(pull) => format!("#{} {}", pull.number, pull.title),
            Work::Branch(branch) => branch.name.clone(),
        }
    }

    /// The branch that is read and the one it is compared with.
    pub fn branches(&self) -> (&str, &str) {
        match &self.change {
            Work::Pull(pull) => (&pull.head, &pull.base),
            Work::Branch(branch) => (&branch.name, &branch.base),
        }
    }

    /// Where the diff came from.
    fn origin(&self, remote: bool) -> &'static str {
        match (&self.change, remote) {
            (Work::Branch(_), _) => "read with git",
            (Work::Pull(_), false) => "read with git on this Mac",
            (Work::Pull(_), true) => "read from GitHub",
        }
    }
}

/// One file of the change, with what is known about it.
pub struct Entry {
    pub file: File,
    /// Why it is folded, when it is.
    pub folded: Option<&'static str>,
    pub mark: Mark,
    /// Lines worth a second look, by their place in the file's lines.
    pub checks: Vec<(usize, &'static str)>,
    /// Which changed lines are new since it was viewed, and how many it
    /// had then that are gone now. Only for a file that changed since.
    pub fresh: Option<(Vec<bool>, usize)>,
}

impl Entry {
    fn of(file: File, record: &Record) -> Self {
        let mark = record.mark(&file);
        let seen = record.seen.get(&file.path);
        let since = seen.filter(|_| mark == Mark::Changed);
        let folded = noise::folded(&file);
        let lines = file.lines().enumerate().filter(|_| folded.is_none());
        let checks =
            lines.filter_map(|(at, line)| Some((at, noise::second_look(line.sign, &line.text)?)));
        Self {
            folded,
            mark,
            checks: checks.collect(),
            fresh: since.map(|seen| fresh(&seen.lines, &line_prints(&file))),
            file,
        }
    }
}

pub enum Loaded {
    Reading,
    Failed(String),
    Ready,
}

/// The file on show, laid out.
#[derive(Default)]
pub struct Page {
    pub sheet: Sheet,
    pub rows: Vec<Row>,
    pub remarks: Vec<Remark>,
    /// The folds that are open, by their hunk.
    pub opened: HashSet<usize>,
    /// The row the keys act on.
    pub cursor: usize,
    /// A folded file that was opened all the same.
    pub unfolded: bool,
}

pub struct Screen {
    /// Told apart from every other screen this pane has shown.
    pub serial: u64,
    pub target: Target,
    pub loaded: Loaded,
    pub remote: bool,
    pub record: Record,
    pub entries: Vec<Entry>,
    /// What git said about the base. None until it has answered.
    pub local: Option<Arc<facts::Local>>,
    /// The file on show. None shows what the change is about.
    pub at: Option<usize>,
    pub page: Page,
    /// Colours and whole files that have arrived, by path.
    pub paints: HashMap<String, Arc<Vec<Paint>>>,
    pub wholes: HashMap<String, Vec<String>>,
    /// Two versions side by side, when there is room.
    pub split: Option<bool>,
    /// Only what is new since each file was viewed.
    pub since: bool,
    /// The list of files shows, or hides to leave the diff more room.
    pub files: bool,
    pub bounds: Rectangle,
    pub offset: f32,
    /// How high the diff's own room is, under the file's name.
    pub height: f32,
    /// How far down the list of files is.
    pub listed: f32,
    /// What its author wrote, parsed.
    pub words: Vec<iced::widget::markdown::Item>,
    pub dock: Dock,
    /// The review that is being written for GitHub, over the diff.
    pub posting: Option<Posting>,
    /// What went wrong last, such as a mark that could not be saved.
    pub said: Option<String>,
    /// Where marks are kept. None keeps nothing.
    state: Option<PathBuf>,
}
