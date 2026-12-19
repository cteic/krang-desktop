//! How the three steps from a local branch to a pull request are drawn:
//! the buttons in the open row, the page a person writes on, and the page
//! that shows exactly what its button does.

use std::path::Path;

use iced::widget::{
    Column, Space, button, checkbox, column, container, row, scrollable, text, text_editor,
    text_input,
};
use iced::{Element, Length, Padding};

use crate::review::commit::{self, Change, Kind};
use crate::review::local::{Branch, Commit};
use crate::review::repo::Repo;
use crate::review::{propose, push};
use crate::style::diff::{NOTE, PAGE};
use crate::style::{self, measure, size, space};

use super::local_view::outcomes;
use super::ship::{Done, MAX_FILES, Ship, ShipMessage, Shown, Stage, Step, barred, wrap};
use super::{Message, ReviewsMessage, label, quiet};

/// What each button in the open row opens.
const STEPS: [(Step, &str); 3] = [
    (Step::Commit, "Choose files to commit"),
    (Step::Push, "Show what a push would send"),
    (Step::Open, "Write a pull request"),
];

/// The three steps in the open row, each with why it is not offered.
pub fn steps<'a>(
    id: u64,
    branch: &Branch,
    repo: Option<&Repo>,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let mut buttons = row![].spacing(space::M);
    let mut reasons: Vec<String> = Vec::new();
    for (step, words) in STEPS {
        let why = barred(step, branch, repo);
        let open = Message::Reviews(id, ReviewsMessage::Begin(step));
        buttons = buttons.push(
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press_maybe(why.is_none().then_some(open)),
        );
        reasons.extend(why.filter(|why| !reasons.contains(why)));
    }
    body = body.push(quiet("Commit, push and open a pull request"));
    body = body.push(buttons.wrap());
    body = body.push(quiet(
        "Each opens a page that shows exactly what would happen. Nothing is written before you press the button on that page.",
    ));
    for why in reasons {
        body = body.push(quiet(why));
    }
    body
}

fn title<'a>(words: String) -> Element<'a, Message> {
    text(words)
        .size(size::SUBTITLE)
        .font(style::ui_strong())
        .into()
}

fn part<'a>(words: String) -> Element<'a, Message> {
    container(label(words).font(style::ui_strong()))
        .padding(Padding::default().top(space::M))
        .into()
}

fn fact<'a>(name: &'a str, value: String) -> Element<'a, Message> {
    row![
        container(quiet(name)).width(NOTE),
        label(value).width(Length::Fill)
    ]
    .spacing(space::M)
    .into()
}

fn quoted(words: &str) -> Element<'_, Message> {
    container(text(words).size(size::BODY))
        .padding(space::L)
        .width(Length::Fill)
        .style(style::well(false))
        .into()
}

fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}

fn counted(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {more}"),
    }
}

/// What is said beside a path: what happened to it, and whether it was
/// staged before.
fn state(change: &Change) -> String {
    let mut words = String::from(match (change.kind, change.untracked) {
        (Kind::New, true) => "new, not tracked by git yet",
        (Kind::New, false) => "new",
        (Kind::Changed, _) => "changed",
        (Kind::Deleted, _) => "deleted",
    });
    match change.barred {
        Some(why) => words.push_str(&format!(", not offered: {why}")),
        None if change.in_part() => {
            words.push_str(", staged and then changed again: all of it goes in");
        }
        None if change.staged => words.push_str(", staged"),
        None => {}
    }
    words
}

fn mono<'a>(words: String) -> iced::widget::Text<'a> {
    text(words).size(size::MONO).font(style::mono())
}

fn commits<'a>(commits: &'a [Commit], mut body: Column<'a, Message>) -> Column<'a, Message> {
    for commit in commits {
        let line = row![
            mono(short(&commit.hash)).style(style::muted),
            label(commit.subject.as_str())
        ];
        body = body.push(line.spacing(space::L));
    }
    body
}

fn hooks(hooks: &[String]) -> String {
    match hooks {
        [] => String::from("None is set up in this repository"),
        [one] => format!("{one} runs, and may say no"),
        more => format!("{} run, and may say no", more.join(", ")),
    }
}

impl Ship {
    fn act<'a>(
        &self,
        id: u64,
        words: impl text::IntoFragment<'a>,
        message: ShipMessage,
    ) -> iced::widget::Button<'a, Message> {
        button(label(words).style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::secondary)
            .on_press(wrap(id, self.serial, message))
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let mut body = column![].spacing(space::M).max_width(PAGE);
        body = match &self.stage {
            Stage::Writing | Stage::Looking => self.writing(id, body),
            Stage::Shown(shown) => self.shown(id, shown, body),
            Stage::Sending => {
                let (doing, what) = match self.step {
                    Step::Commit => ("Committing...", "The hooks run now. They can take minutes."),
                    Step::Push => ("Pushing...", "The hooks run now. They can take minutes."),
                    Step::Open => (
                        "Opening the pull request on GitHub...",
                        "GitHub is asked once more how things stand, and then to open it.",
                    ),
                };
                body.push(title(String::from(doing))).push(quiet(what))
            }
            Stage::Done(done) => self.done(id, done, body),
        };
        scrollable(container(body).padding(space::XL))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }

    /// The page before anything was asked: what to choose and to write.
    fn writing<'a>(&'a self, id: u64, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let name = &self.branch.name;
        let looking = matches!(self.stage, Stage::Looking);
        let (look, asking) = match self.step {
            Step::Commit => ("Show what will be committed", "Reading the files..."),
            Step::Push => ("Ask origin again", "Asking origin what it has..."),
            Step::Open => ("Show what will be opened", "Asking GitHub..."),
        };
        body = match self.step {
            Step::Commit => {
                let folder = style::tilde(Path::new(self.branch.folder(&self.project)));
                body = body.push(title(format!("Commit to {name}")));
                body = body.push(quiet(format!(
                    "In {folder}. Nothing is committed from this page. The next one shows exactly what would be."
                )));
                self.choosing(id, body)
            }
            Step::Push => body.push(title(format!("Push {name}"))).push(quiet(
                "Nothing is pushed from this page. The next one shows exactly what would go.",
            )),
            Step::Open => {
                body = body.push(title(format!("Open a pull request for {name}")));
                body = body.push(quiet(
                    "Nothing is opened from this page. The next one shows exactly what would be.",
                ));
                self.proposing(id, body)
            }
        };
        if let Some(stopped) = &self.stopped {
            body = body.push(label(stopped.why.as_str()).style(style::bad));
            if let Some(printed) = &stopped.printed {
                body = body.push(style::code_block(printed, false));
            }
        }
        let press = wrap(id, self.serial, ShipMessage::Look);
        let look = self
            .act(id, if looking { asking } else { look }, ShipMessage::Look)
            .style(style::primary)
            .on_press_maybe((!looking).then_some(press));
        let back = self.act(id, "Cancel", ShipMessage::Close);
        body.push(row![look, back].spacing(space::M))
    }

    /// The unsaved files to tick, and the message.
    fn choosing<'a>(&'a self, id: u64, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let Some(files) = &self.files else {
            return body.push(quiet("Reading the files..."));
        };
        body = body.push(part(format!(
            "{} of {} ticked",
            self.ticked.len(),
            counted(files.len(), "unsaved file", "unsaved files")
        )));
        for change in files {
            let (serial, path) = (self.serial, change.path.clone());
            let tick = move |on| wrap(id, serial, ShipMessage::Tick(path.clone(), on));
            let tick = checkbox(self.ticked.contains(&change.path))
                .label(change.path.as_str())
                .size(measure::TICK)
                .text_size(size::MONO)
                .font(style::mono())
                .style(style::tick)
                .width(Length::Fill)
                .on_toggle_maybe(change.barred.is_none().then_some(tick));
            let line = row![tick, quiet(state(change))].spacing(space::L);
            body = body.push(line.align_y(iced::Center));
        }
        if self.hidden > 0 {
            let words = format!(
                "{} more are not listed and not committed: the list stops at {MAX_FILES}.",
                self.hidden
            );
            body = body.push(label(words).style(style::wait));
        }
        let left = files
            .iter()
            .filter(|change| change.staged && !self.ticked.contains(&change.path))
            .count();
        if left > 0 {
            body = body.push(quiet(format!(
                "{} and not ticked. What was staged before stays staged and is not committed now.",
                counted(left, "file is staged", "files are staged")
            )));
        }
        body = body.push(part(String::from("Message")));
        body.push(self.editor(
            id,
            "type(scope): what it does, then an empty line, then why",
        ))
    }

    fn editor<'a>(&'a self, id: u64, hint: &'a str) -> Element<'a, Message> {
        let serial = self.serial;
        text_editor(&self.words)
            .placeholder(hint)
            .size(size::BODY)
            .height(NOTE * 2.0)
            .padding(space::M)
            .style(style::composer)
            .on_action(move |action| wrap(id, serial, ShipMessage::Typed(action)))
            .into()
    }

    /// The title, the base and the text, with the checks beside them.
    fn proposing<'a>(&'a self, id: u64, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let serial = self.serial;
        let field = |hint: &'a str, value: &'a str, message: fn(String) -> ShipMessage| {
            text_input(hint, value)
                .size(size::BODY)
                .padding(space::M)
                .style(style::input)
                .on_input(move |typed| wrap(id, serial, message(typed)))
        };
        body = body.push(part(String::from("Title")));
        body = body.push(field("What it does", &self.title, ShipMessage::Title));
        body = body.push(part(String::from("Merges into")));
        body = body.push(field("The base branch", &self.base, ShipMessage::Base));
        body = body.push(part(String::from("Text")));
        body = body.push(self.editor(id, "What it changes and why"));
        body = body.push(
            checkbox(self.draft)
                .label("Open it as a draft, so nobody is asked to review it yet")
                .size(measure::TICK)
                .text_size(size::LABEL)
                .style(style::tick)
                .on_toggle(move |on| wrap(id, serial, ShipMessage::Draft(on))),
        );
        match self.checks.is_empty() {
            true => body.push(quiet(
                "The checks have not run yet. The next page runs them.",
            )),
            false => outcomes(&self.checks, body),
        }
    }

    /// Exactly what the button does, and the button.
    fn shown<'a>(
        &'a self,
        id: u64,
        shown: &'a Shown,
        body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let (body, does) = match shown {
            Shown::Commit(preview) => (
                commit_shown(preview, body),
                match preview.files().len() {
                    1 => String::from("Commit this file"),
                    files => format!("Commit these {files} files"),
                },
            ),
            Shown::Push(preview) => (
                push_shown(preview, self.branch.dirty, body),
                format!(
                    "Push {} to origin",
                    counted(preview.commits().len(), "commit", "commits")
                ),
            ),
            Shown::Open(preview) => (
                open_shown(preview, body),
                String::from(match preview.draft().draft {
                    true => "Open this draft pull request on GitHub",
                    false => "Open this pull request on GitHub",
                }),
            ),
        };
        let send = self.act(id, does, ShipMessage::Send).style(style::primary);
        let back = match self.step {
            Step::Push => self.act(id, "Cancel", ShipMessage::Close),
            _ => self.act(id, "Back to editing", ShipMessage::Edit),
        };
        body.push(Space::new().height(space::S))
            .push(row![send, back].spacing(space::M))
    }

    fn done<'a>(
        &'a self,
        id: u64,
        done: &'a Done,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let back = self.act(id, "Back to the queue", ShipMessage::Close);
        match done {
            Done::Commit(made) => {
                body = body.push(title(String::from("Committed")));
                body = body.push(label(format!("{} {}", short(&made.hash), made.subject)));
                body = body.push(quiet(format!(
                    "{}. It is on this Mac only: nothing was pushed.",
                    counted(made.files, "file", "files")
                )));
                if let Some(altered) = made.altered {
                    body = body.push(label(altered).style(style::wait));
                }
                body.push(back)
            }
            Done::Push(branch, to, count) => body
                .push(title(String::from("Pushed")))
                .push(label(format!(
                    "{} of {branch} went to {to}.",
                    counted(*count, "commit", "commits")
                )))
                .push(quiet("No pull request was opened."))
                .push(back),
            Done::Open(url) => {
                let open = Message::Reviews(id, ReviewsMessage::Open(url.clone()));
                let open = self
                    .act(id, "Open on GitHub", ShipMessage::Close)
                    .on_press(open);
                body.push(title(String::from("The pull request is open")))
                    .push(mono(url.clone()))
                    .push(row![open, back].spacing(space::M))
            }
        }
    }
}

fn commit_shown<'a>(
    preview: &'a commit::Preview,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    body = body
        .push(title(String::from("This is what will be committed")))
        .push(fact("As", preview.author().to_string()))
        .push(fact("On", preview.branch().to_string()))
        .push(fact("After", short(preview.head())))
        .push(fact("Hooks", hooks(preview.hooks())))
        .push(quoted(preview.message()));
    for warning in preview.warnings() {
        body = body.push(label(warning).style(style::wait));
    }
    body = body.push(part(counted(preview.files().len(), "file", "files")));
    for file in preview.files() {
        let lines = match file.lines {
            Some((added, removed)) => format!("+{added} -{removed}"),
            None => String::from("no lines counted"),
        };
        body = body.push(
            row![
                mono(file.change.path.clone()).width(Length::Fill),
                quiet(state(&file.change)),
                quiet(lines)
            ]
            .spacing(space::L),
        );
    }
    if !preview.left().is_empty() {
        body = body.push(part(String::from("Staged before, and not in this commit")));
        body = body.push(quiet("These stay staged as they are."));
        for change in preview.left() {
            body = body.push(mono(change.path.clone()));
        }
    }
    body
}

fn push_shown<'a>(
    preview: &'a push::Preview,
    dirty: Option<usize>,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let (name, slug) = (preview.branch(), preview.repo().slug());
    let there = match preview.there() {
        Some(there) => format!("{name}, now at {}", short(there)),
        None => format!("{name}, a new branch there"),
    };
    body = body
        .push(title(String::from("This is what will be pushed")))
        .push(fact("From", format!("{name} at {}", short(preview.head()))))
        .push(fact("Remote", format!("origin, {slug} on GitHub")))
        .push(fact("Address", preview.address().to_string()))
        .push(fact("Branch", there))
        .push(fact("Hooks", hooks(preview.hooks())));
    body = body.push(part(format!(
        "{}, newest first",
        counted(preview.commits().len(), "commit", "commits")
    )));
    body = commits(preview.commits(), body);
    body = body.push(quiet(
        "Only this branch goes. It is not forced, so origin takes it only when it adds to what is there.",
    ));
    if let Some(unsaved) = dirty.filter(|unsaved| *unsaved > 0) {
        body = body.push(quiet(format!(
            "The folder had {} when the queue was read. What is not committed does not go.",
            counted(unsaved, "unsaved file", "unsaved files")
        )));
    }
    body
}

fn open_shown<'a>(
    preview: &'a propose::Preview,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let draft = preview.draft();
    let kind = match draft.draft {
        true => "Draft: nobody is asked to review it yet",
        false => "Ready for review",
    };
    body = body
        .push(title(String::from("This is what will be opened")))
        .push(fact("As", preview.viewer().to_string()))
        .push(fact("In", format!("{} on GitHub", draft.repo.slug())))
        .push(fact(
            "Merges",
            format!("{} into {}", draft.branch, draft.base),
        ))
        .push(fact("Commit", short(preview.head())))
        .push(fact("Kind", String::from(kind)))
        .push(fact("Title", draft.title.clone()));
    body = match draft.body.is_empty() {
        true => body.push(quiet("With no text of its own.")),
        false => body.push(quoted(&draft.body)),
    };
    let Some(work) = preview.work() else {
        let words = format!(
            "The checks did not run: this Mac does not have origin's {}. Fetch it in a terminal to run them.",
            draft.base
        );
        return body.push(label(words).style(style::wait));
    };
    body = body.push(part(format!(
        "{}, {} changed",
        counted(work.commits.len(), "commit", "commits"),
        counted(work.files.len(), "file", "files")
    )));
    body = commits(&work.commits, body);
    body = outcomes(&work.checks, body);
    if work.older {
        let words = format!(
            "Compared with {} as this Mac last fetched it. It has moved on GitHub since.",
            draft.base
        );
        body = body.push(label(words).style(style::wait));
    }
    if work.checks.iter().any(|check| !check.passed) {
        body = body.push(quiet(
            "A failed check is a warning. The button still works.",
        ));
    }
    body
}
