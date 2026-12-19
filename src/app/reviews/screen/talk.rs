//! Notes on lines, which stay on this Mac until they are posted, and a
//! question to an agent about one hunk, which is typed and never sent.

use iced::widget::{Space, button, column, container, row, text_editor};
use iced::{Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::review::diff::{Line, Sign};
use crate::review::feedback::{Category, Kind, Severity};
use crate::review::marks::Note;
use crate::style::diff::NOTE;
use crate::style::{self, size, space};

use super::super::{Message, ReviewsMessage, label, quiet};
use super::sheet::Item;
use super::{Act, Screen, ScreenMessage, Work};

/// The most lines of a hunk that are typed into a chat.
const ASKED: usize = 160;

/// What is open under the diff.
#[derive(Default)]
pub enum Dock {
    #[default]
    Closed,
    /// A note being written, and its place among the notes when it is one
    /// that was kept before.
    Note(Note, text_editor::Content, Option<usize>),
    /// Which agent to ask.
    Ask,
}

#[derive(Debug, Clone)]
pub enum TalkMessage {
    Typed(text_editor::Action),
    /// Fix now or follow-up.
    Kind(Kind),
    /// A press on the category or severity that is set takes it off.
    Category(Category),
    Severity(Severity),
    Keep,
    Drop,
    Close,
}

pub fn field(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("review-note-{id}"))
}

impl Screen {
    /// The line of the diff the keys are on, on the side a note on it is
    /// for. None for a line that the diff leaves out.
    fn here(&self) -> Option<&super::sheet::Shown> {
        match self.page.rows.get(self.page.cursor)?.item {
            Item::Line(left, right) => self.page.sheet.lines.get(right.or(left)?),
            _ => None,
        }
    }

    /// Opens the editor for a note on the line the keys are on, or for the
    /// note the keys are on.
    pub(super) fn write(&mut self, id: u64) -> Task<Message> {
        let row = self.page.rows.get(self.page.cursor).map(|row| row.item);
        let kept = match row {
            Some(Item::Remark(at)) => self.page.remarks.get(at).and_then(|it| it.note),
            _ => None,
        };
        let before = kept.and_then(|at| self.record.notes.get(at).cloned());
        let note = before.or_else(|| {
            let (shown, entry) = (self.here()?, self.entry()?);
            let old = shown.new.is_none();
            let number = if old { shown.old } else { shown.new }?;
            let same = |line: &&Line| match old {
                true => line.old == Some(number) && line.sign == Sign::Removed,
                false => line.new == Some(number),
            };
            Some(Note {
                path: entry.file.path.clone(),
                old,
                line: number,
                on: entry.file.lines().find(same)?.text.clone(),
                text: String::new(),
                label: Default::default(),
            })
        });
        let Some(note) = note else {
            self.said = Some(String::from(
                "A note goes on a line of the diff. GitHub takes none on the lines between.",
            ));
            return Task::none();
        };
        let content = text_editor::Content::with_text(&note.text);
        self.dock = Dock::Note(note, content, kept);
        iced::widget::operation::focus(field(id))
    }

    pub(super) fn talk(&mut self, id: u64, message: TalkMessage) -> Task<Message> {
        match (message, &mut self.dock) {
            (TalkMessage::Typed(action), Dock::Note(_, content, _)) => {
                content.perform(action);
                return Task::none();
            }
            (TalkMessage::Kind(kind), Dock::Note(note, _, _)) => {
                note.label.kind = kind;
                return Task::none();
            }
            (TalkMessage::Category(category), Dock::Note(note, _, _)) => {
                let label = &mut note.label;
                label.category = (label.category != Some(category)).then_some(category);
                return Task::none();
            }
            (TalkMessage::Severity(severity), Dock::Note(note, _, _)) => {
                let label = &mut note.label;
                label.severity = (label.severity != Some(severity)).then_some(severity);
                return Task::none();
            }
            (TalkMessage::Keep, Dock::Note(note, content, kept)) => {
                let words = content.text().trim().to_string();
                let note = Note {
                    text: words,
                    ..note.clone()
                };
                match (*kept, note.text.is_empty()) {
                    (Some(at), true) => drop(self.record.notes.remove(at)),
                    (Some(at), false) => self.record.notes[at] = note,
                    (None, true) => {}
                    (None, false) => self.record.notes.push(note),
                }
            }
            (TalkMessage::Drop, Dock::Note(_, _, Some(at))) => {
                self.record.notes.remove(*at);
            }
            (TalkMessage::Close | TalkMessage::Drop, _) => {
                self.dock = Dock::Closed;
                return Task::none();
            }
            _ => return Task::none(),
        }
        self.dock = Dock::Closed;
        self.save();
        self.again(id)
    }

    /// What is typed into a chat about the hunk the keys are on.
    pub fn question(&self) -> Option<String> {
        let entry = self.entry()?;
        let sheet = &self.page.sheet;
        let lines = self.page.rows[self.page.cursor..].iter();
        let before = self.page.rows[..self.page.cursor].iter().rev();
        let line = lines.chain(before).find_map(|row| match row.item {
            Item::Line(left, right) => right.or(left),
            _ => None,
        })?;
        let hunk = sheet.hunks.iter().find(|it| it.lines.contains(&line))?;
        // A long hunk is cut around the line the keys are on.
        let start = hunk.lines.start.max(line.saturating_sub(ASKED / 2));
        let end = hunk.lines.end.min(start + ASKED);
        let mut asked = match &self.target.change {
            Work::Pull(pull) => format!("Pull request #{}: {}\n", pull.number, pull.title),
            Work::Branch(branch) => format!("Branch {}\n", branch.name),
        };
        let (head, base) = self.target.branches();
        let number = sheet.lines[line].new.or(sheet.lines[line].old);
        asked.push_str(&format!(
            "Branch: {head} (merges into {base}), commit {}\nFile: {}, near line {}\n\n```diff\n",
            self.record.head,
            entry.file.path,
            number.unwrap_or_default()
        ));
        for line in &sheet.lines[start..end] {
            let sign = match line.sign {
                Sign::Same => ' ',
                Sign::Added => '+',
                Sign::Removed => '-',
            };
            asked.push_str(&format!("{sign}{}\n", line.text));
        }
        asked.push_str(
            "```\n\nDo not change anything. Read the code around this first.\n\nMy question: ",
        );
        Some(asked)
    }

    /// The folder a chat about this change works in: the branch's own
    /// worktree when there is one.
    pub fn place(&self) -> &str {
        match &self.target.change {
            Work::Branch(branch) => branch.folder(&self.target.folder),
            Work::Pull(_) => self
                .target
                .worktree
                .as_deref()
                .unwrap_or(&self.target.folder),
        }
    }

    pub(super) fn dock<'a>(&'a self, id: u64, available: &[Agent]) -> Option<Element<'a, Message>> {
        let say = |message| self.send(id, ScreenMessage::Talk(message));
        let plain = |words: &'a str, message| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XS, space::L]))
                .style(style::secondary)
                .on_press(say(message))
        };
        let body = match &self.dock {
            Dock::Closed => return None,
            Dock::Note(note, content, kept) => {
                let send = super::fetch::wrap(id, self.serial);
                let input = text_editor(content)
                    .id(field(id))
                    .placeholder("Your note on this line")
                    .size(size::BODY)
                    .height(NOTE)
                    .padding(space::M)
                    .style(style::composer)
                    .on_action(move |action| send(ScreenMessage::Talk(TalkMessage::Typed(action))));
                let keep = button(label("Keep note").style(style::inherit))
                    .padding(Padding::from([space::XS, space::L]))
                    .style(style::primary)
                    .on_press(say(TalkMessage::Keep));
                let side = if note.old { "old line" } else { "line" };
                let mut acts = row![
                    quiet(format!(
                        "{}, {side} {}. It stays on this Mac until you post it.",
                        note.path, note.line
                    )),
                    Space::new().width(Length::Fill),
                ];
                if kept.is_some() {
                    acts = acts.push(plain("Delete", TalkMessage::Drop));
                }
                acts = acts.push(plain("Cancel", TalkMessage::Close)).push(keep);
                let choices = choices(note, say);
                column![input, choices, acts.spacing(space::M).align_y(iced::Center)]
            }
            Dock::Ask => {
                let mut agents = row![].spacing(space::M);
                for agent in available {
                    agents = agents.push(
                        button(label(format!("Ask {}", agent.label())).style(style::inherit))
                            .padding(Padding::from([space::XS, space::L]))
                            .style(style::secondary)
                            .on_press(Message::Reviews(id, ReviewsMessage::Ask(*agent))),
                    );
                }
                agents = agents.push(plain("Cancel", TalkMessage::Close));
                let words = match available.is_empty() {
                    true => "No agent is installed.",
                    false => {
                        "A read-only chat opens beside, with this part of the diff typed in. You finish the question and send it."
                    }
                };
                column![agents.wrap(), quiet(words)]
            }
        };
        Some(
            container(body.spacing(space::S))
                .padding(Padding::from([space::M, space::L]))
                .width(Length::Fill)
                .into(),
        )
    }

    /// The buttons that do with the mouse what `c`, `a` and `w` do.
    pub(super) fn talks(&self, id: u64) -> Element<'_, Message> {
        row![
            self.press(id, "Note", Act::Note),
            self.press(id, "Ask an agent", Act::Ask),
        ]
        .spacing(space::S)
        .into()
    }
}

/// Fix now or follow-up, then a category and a severity, one press each.
/// Both may be left empty.
fn choices<'a>(note: &Note, say: impl Fn(TalkMessage) -> Message) -> Element<'a, Message> {
    let choice = |words: &'static str, on: bool, message: TalkMessage| {
        button(label(words).style(style::inherit))
            .padding(Padding::from([space::XXS, space::M]))
            .style(style::toggle(on))
            .on_press(say(message))
    };
    let label_of = note.label;
    let mut kinds = row![].spacing(space::XS);
    for kind in Kind::ALL {
        kinds = kinds.push(choice(
            kind.label(),
            label_of.kind == kind,
            TalkMessage::Kind(kind),
        ));
    }
    let mut labels = row![].spacing(space::XS);
    for category in Category::ALL {
        let on = label_of.category == Some(category);
        labels = labels.push(choice(
            category.label(),
            on,
            TalkMessage::Category(category),
        ));
    }
    labels = labels.push(Space::new().width(space::M));
    for severity in Severity::ALL {
        let on = label_of.severity == Some(severity);
        labels = labels.push(choice(
            severity.label(),
            on,
            TalkMessage::Severity(severity),
        ));
    }
    let said = match label_of.kind {
        Kind::FixNow => "Posted as a comment.",
        Kind::FollowUp => "Posted as a comment. Once it is posted, an issue is made in Krang Work.",
    };
    row![
        kinds,
        quiet(said),
        Space::new().width(space::L),
        labels.wrap()
    ]
    .spacing(space::M)
    .align_y(iced::Center)
    .wrap()
    .into()
}
