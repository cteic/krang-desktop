//! The PR feedback tab of the reviews pane: every line note the person
//! posted, with its kind, label and what became of it, and an export for
//! the reviewer study. What became of each note is read from GitHub when
//! the tab opens and on Refresh. Nothing here writes to GitHub.

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::{Column, Space, button, column, container, row, text, text_input};
use iced::{Element, Length, Padding, Task};

use crate::review::feedback::{self, Category, EXPORT_FOLDER, Kind, Posted};
use crate::review::outcome;
use crate::shell::layout::expand_home;
use crate::style::{self, Tone, size, space};

use super::read::gh_program;
use super::{Message, ReviewsMessage, ReviewsPane, Selected, heading, label, quiet};

/// How many characters of a note a row shows.
const CLIPPED: usize = 110;

/// What became of a note, for the filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Became {
    Fixed,
    NotFixed,
    NotRead,
}

impl Became {
    pub const ALL: [Became; 3] = [Became::Fixed, Became::NotFixed, Became::NotRead];

    fn label(self) -> &'static str {
        match self {
            Became::Fixed => "Fixed",
            Became::NotFixed => "Not fixed",
            Became::NotRead => "Not read yet",
        }
    }

    fn keeps(self, note: &Posted) -> bool {
        let outcome = &note.outcome;
        match self {
            Became::Fixed => outcome.fixed == Some(true),
            Became::NotFixed => outcome.read_at.is_some() && outcome.fixed != Some(true),
            Became::NotRead => outcome.read_at.is_none(),
        }
    }
}

/// The tab's own state.
pub struct Board {
    /// The tab is on show in place of the queue.
    pub shown: bool,
    notes: Vec<Posted>,
    repo: Option<String>,
    kind: Option<Kind>,
    category: Option<Category>,
    became: Option<Became>,
    /// GitHub is being asked what became of the notes.
    reading: bool,
    said: Option<String>,
    /// The folder an export goes to, as typed.
    folder: String,
    exported: Option<Result<String, String>>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            shown: false,
            notes: Vec::new(),
            repo: None,
            kind: None,
            category: None,
            became: None,
            reading: false,
            said: None,
            folder: EXPORT_FOLDER.to_string(),
            exported: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum FeedbackMessage {
    /// Show the tab, and ask GitHub what became of the notes.
    Show,
    Repo(Option<String>),
    Kind(Option<Kind>),
    Category(Option<Category>),
    Became(Option<Became>),
    /// Ask GitHub again.
    Refresh,
    Read(Arc<Result<Vec<Posted>, String>>),
    Folder(String),
    Export,
    /// Open a note's pull request at its line, by the note's id.
    Open(String),
}

/// Now, in seconds since 1970. `KRANG_NOW` sets it, for pictures that
/// must not change from run to run.
fn now() -> u64 {
    let set = std::env::var(super::super::dashboard::ENV_NOW).ok();
    set.and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(crate::shell::ledger::now_seconds)
}

impl Board {
    fn kept(&self, note: &Posted) -> bool {
        self.repo.as_ref().is_none_or(|repo| *repo == note.repo)
            && self.kind.is_none_or(|kind| kind == note.label.kind)
            && self
                .category
                .is_none_or(|category| note.label.category == Some(category))
            && self.became.is_none_or(|became| became.keeps(note))
    }
}

impl ReviewsPane {
    fn state_dir(&self) -> Option<PathBuf> {
        self.state.clone()
    }

    /// Asks GitHub what became of every note, off the window's thread.
    fn read_outcomes(&mut self, id: u64) -> Task<Message> {
        let Some(dir) = self.state_dir() else {
            return Task::none();
        };
        self.board.notes = feedback::load(&dir);
        if self.board.reading || self.board.notes.is_empty() {
            return Task::none();
        }
        self.board.reading = true;
        let notes = self.board.notes.clone();
        let at = now();
        let read = async move {
            let (program, path) = gh_program();
            let program = program.ok_or("the gh command was not found")?;
            Ok(outcome::read(&program, &path, notes, at).await)
        };
        Task::perform(read, move |read| {
            let read = FeedbackMessage::Read(Arc::new(read));
            Message::Reviews(id, ReviewsMessage::Feedback(read))
        })
    }

    pub(super) fn feedback(&mut self, id: u64, message: FeedbackMessage) -> Task<Message> {
        let board = &mut self.board;
        match message {
            FeedbackMessage::Show => {
                board.shown = true;
                return self.read_outcomes(id);
            }
            FeedbackMessage::Refresh => return self.read_outcomes(id),
            FeedbackMessage::Repo(repo) => board.repo = repo,
            FeedbackMessage::Kind(kind) => board.kind = kind,
            FeedbackMessage::Category(category) => board.category = category,
            FeedbackMessage::Became(became) => board.became = became,
            FeedbackMessage::Read(read) => {
                board.reading = false;
                let read = match &*read {
                    Ok(read) => read,
                    Err(why) => {
                        board.said = Some(format!("GitHub was not asked: {why}"));
                        return Task::none();
                    }
                };
                board.said = None;
                let Some(dir) = self.state_dir() else {
                    return Task::none();
                };
                // Notes posted while GitHub was asked are kept as they are.
                let changed = feedback::change(&dir, |note| {
                    if let Some(new) = read.iter().find(|it| it.id == note.id) {
                        note.outcome = new.outcome.clone();
                        new.caught_by.iter().for_each(|name| note.caught(name));
                    }
                });
                match changed {
                    Ok(notes) => self.board.notes = notes,
                    Err(error) => self.board.said = Some(format!("Not saved: {error}")),
                }
            }
            FeedbackMessage::Folder(folder) => board.folder = folder,
            FeedbackMessage::Export => {
                let folder = expand_home(board.folder.trim());
                let notes = self.state_dir().map(|dir| feedback::load(&dir));
                let written = feedback::export(&notes.unwrap_or_default(), &folder);
                self.board.exported = Some(match written {
                    Ok(count) => Ok(format!(
                        "Wrote {} to {} as CSV and JSONL.",
                        notes_of(count),
                        self.board.folder.trim()
                    )),
                    Err(error) => Err(format!("Not exported: {error}")),
                });
            }
            FeedbackMessage::Open(note) => return self.open_note(id, &note),
        }
        Task::none()
    }

    /// Opens a note's pull request at its line when it is in the queue,
    /// and on GitHub when it is not.
    fn open_note(&mut self, id: u64, note: &str) -> Task<Message> {
        let Some(note) = self.board.notes.iter().find(|it| it.id == note).cloned() else {
            return Task::none();
        };
        let row = Selected::Pull(note.repo.clone(), note.number);
        if self.target(&row).is_none() {
            let open = ReviewsMessage::Open(note.url.clone());
            return Task::done(Message::Reviews(id, open));
        }
        let task = self.read_row(id, row);
        if let Some(screen) = &mut self.screen {
            screen.record.file = Some(note.path.clone());
            screen.record.line = if note.old { 0 } else { note.start };
        }
        task
    }
}

/// A row of choices, one of which is on.
fn chips<'a>(
    id: u64,
    name: &'a str,
    choices: Vec<(String, bool, FeedbackMessage)>,
) -> Element<'a, Message> {
    let mut line = row![container(quiet(name)).width(80.0)]
        .spacing(space::XS)
        .align_y(iced::Alignment::Center);
    for (words, on, message) in choices {
        line = line.push(
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::M]))
                .style(style::toggle(on))
                .on_press(Message::Reviews(id, ReviewsMessage::Feedback(message))),
        );
    }
    line.wrap().into()
}

fn notes_of(count: usize) -> String {
    match count {
        1 => String::from("1 note"),
        count => format!("{count} notes"),
    }
}

fn clipped(words: &str) -> String {
    let one: String = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match one.chars().count() > CLIPPED {
        true => format!("{}...", one.chars().take(CLIPPED).collect::<String>()),
        false => one,
    }
}

/// One posted note.
fn note_row<'a>(id: u64, note: &'a Posted) -> Element<'a, Message> {
    let side = if note.old { "old line" } else { "line" };
    let top = row![
        text(format!("#{}", note.number))
            .size(size::MONO)
            .font(style::mono())
            .style(style::muted),
        label(note.title.as_str())
            .width(Length::Fill)
            .wrapping(text::Wrapping::None),
        quiet(note.repo.as_str()).font(style::mono()),
        quiet(format!("posted {}", feedback::date(note.posted_at))),
    ]
    .spacing(space::L)
    .align_y(iced::Alignment::Center);
    let place = format!("{}, {side} {}", note.path, note.start);
    let middle = row![
        quiet(place).font(style::mono()),
        label(clipped(&note.text)).wrapping(text::Wrapping::None)
    ]
    .spacing(space::L);
    let mut kind = note.label.kind.label().to_string();
    if let Some(issue) = &note.issue {
        kind.push_str(&format!(" {issue}"));
    }
    let mut facts = vec![(kind, Tone::Muted)];
    let words = note.label.words();
    if !words.is_empty() {
        facts.push((words, Tone::Muted));
    }
    if note.issue_error.is_some() {
        facts.push((String::from("no issue made"), Tone::Wait));
    }
    let became = note.outcome.words();
    let tone = match note.outcome.fixed {
        Some(true) => Tone::Accent,
        _ if note.outcome.read_at.is_none() => Tone::Wait,
        _ => Tone::Muted,
    };
    facts.push((became, tone));
    facts.push(match note.caught_by.is_empty() {
        true => (String::from("AI missed it"), Tone::Bad),
        false => {
            let names: Vec<&str> = note
                .caught_by
                .iter()
                .map(|it| feedback::reviewer(it))
                .collect();
            (format!("caught by {}", names.join(", ")), Tone::Accent)
        }
    });
    let mut bottom = row![].spacing(space::L);
    for (words, tone) in facts {
        bottom = bottom.push(text(words).size(size::META).style(style::toned(tone)));
    }
    let open = FeedbackMessage::Open(note.id.clone());
    button(column![top, middle, bottom].spacing(space::XXS))
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::M]))
        .style(style::list_row(false))
        .on_press(Message::Reviews(id, ReviewsMessage::Feedback(open)))
        .into()
}

/// The tab: what it is, the filters, the export and a row per note.
pub fn section<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let board = &pane.board;
    let read = board.notes.iter().filter_map(|it| it.outcome.read_at).max();
    let note = match (board.reading, read) {
        (true, _) => String::from("Asking GitHub what became of them..."),
        (false, Some(at)) => format!("Outcomes read {}", feedback::date(at)),
        (false, None) => String::new(),
    };
    let count = format!("{} posted", notes_of(board.notes.len()));
    let count = match note.is_empty() {
        true => count,
        false => format!("{count} · {note}"),
    };
    body = body.push(heading("PR feedback", count));
    body = body.push(quiet(format!(
        "Every note you posted on a line, with what became of it. Outcomes are read from GitHub, and nothing here writes to it. A CodeRabbit finding within {} lines of a note counts as caught.",
        feedback::NEAR
    )));
    if let Some(said) = &board.said {
        body = body.push(label(said.as_str()).style(style::bad));
    }
    let mut repos: Vec<&str> = board.notes.iter().map(|it| it.repo.as_str()).collect();
    repos.sort_unstable();
    repos.dedup();
    let mut choices = vec![(
        String::from("All"),
        board.repo.is_none(),
        FeedbackMessage::Repo(None),
    )];
    choices.extend(repos.into_iter().map(|repo| {
        let on = board.repo.as_deref() == Some(repo);
        (
            repo.to_string(),
            on,
            FeedbackMessage::Repo(Some(repo.to_string())),
        )
    }));
    let filters = column![chips(id, "Repository", choices)];
    let mut choices = vec![(
        String::from("All"),
        board.kind.is_none(),
        FeedbackMessage::Kind(None),
    )];
    choices.extend(Kind::ALL.map(|kind| {
        let on = board.kind == Some(kind);
        (
            kind.label().to_string(),
            on,
            FeedbackMessage::Kind(Some(kind)),
        )
    }));
    let filters = filters.push(chips(id, "Kind", choices));
    let all = board.category.is_none();
    let mut choices = vec![(String::from("All"), all, FeedbackMessage::Category(None))];
    choices.extend(Category::ALL.map(|category| {
        let on = board.category == Some(category);
        (
            category.label().to_string(),
            on,
            FeedbackMessage::Category(Some(category)),
        )
    }));
    let filters = filters.push(chips(id, "Category", choices));
    let mut choices = vec![(
        String::from("All"),
        board.became.is_none(),
        FeedbackMessage::Became(None),
    )];
    choices.extend(Became::ALL.map(|became| {
        let on = board.became == Some(became);
        (
            became.label().to_string(),
            on,
            FeedbackMessage::Became(Some(became)),
        )
    }));
    let filters = filters.push(chips(id, "Outcome", choices));
    body =
        body.push(container(filters.spacing(space::XS)).padding(Padding::default().top(space::M)));
    let say = move |message| Message::Reviews(id, ReviewsMessage::Feedback(message));
    let export = row![
        quiet("Export to"),
        text_input(EXPORT_FOLDER, &board.folder)
            .on_input(move |folder| say(FeedbackMessage::Folder(folder)))
            .size(size::LABEL)
            .padding(Padding::from([space::XS, space::M]))
            .width(Length::Fixed(360.0)),
        button(label("Export CSV and JSONL").style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::secondary)
            .on_press(say(FeedbackMessage::Export)),
    ]
    .spacing(space::M)
    .align_y(iced::Alignment::Center);
    body = body.push(container(export).padding(Padding::default().top(space::M)));
    match &board.exported {
        Some(Ok(words)) => body = body.push(quiet(words.as_str())),
        Some(Err(words)) => body = body.push(label(words.as_str()).style(style::bad)),
        None => {}
    }
    body = body.push(Space::new().height(space::S));
    let shown: Vec<&Posted> = board
        .notes
        .iter()
        .rev()
        .filter(|it| board.kept(it))
        .collect();
    if board.notes.is_empty() {
        body = body.push(quiet(
            "Nothing yet. A note on a line shows here once it is posted to GitHub.",
        ));
    } else if shown.is_empty() {
        body = body.push(quiet("No note matches these filters."));
    }
    for note in shown {
        body = body.push(note_row(id, note));
    }
    body
}
