//! Posting a review to GitHub. It takes two presses: the first asks GitHub
//! how the pull request stands and shows exactly what would be posted,
//! where and as whom. Only that page has the button that posts, and no key
//! presses it.

use std::sync::Arc;

use iced::widget::{Column, Space, button, column, container, row, scrollable, text, text_editor};
use iced::{Element, Length, Padding, Task};

use crate::review::marks::{Note, place};
use crate::review::post::{self, Draft, Failed, Preview, Verdict};
use crate::style::diff::{NOTE, PAGE};
use crate::style::{self, size, space};

use super::super::read::gh_program;
use super::super::{Message, ReviewsMessage, label, quiet};
use super::{Screen, ScreenMessage, Work};

#[derive(Default)]
pub enum Stage {
    #[default]
    Writing,
    /// GitHub is asked how the pull request stands. Nothing is posted.
    Asking,
    Shown(Box<Preview>),
    Posting,
    Posted(String),
}

#[derive(Default)]
pub struct Posting {
    pub verdict: Verdict,
    pub body: text_editor::Content,
    pub stage: Stage,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum PostMessage {
    Verdict(Verdict),
    Typed(text_editor::Action),
    /// The first press: show what would be posted.
    Look,
    Looked(Arc<Result<Preview, String>>),
    /// The second press: post what is shown.
    Send,
    Sent(Arc<Result<String, Failed>>),
    /// Back to the words.
    Edit,
    Close,
}

/// The `gh` a review may be posted with, or a pull request opened. The self-test reads and draws the
/// real window, so it may post to a stand-in only.
pub fn poster() -> Result<(std::path::PathBuf, String), String> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if set("KRANG_SELFTEST") && !set(crate::review::ENV_BIN) {
        return Err(String::from("a self-test never posts"));
    }
    let (program, path) = gh_program();
    let program = program.ok_or("the gh command was not found")?;
    Ok((program, path))
}

impl Screen {
    /// Whether the person who is signed in opened this pull request.
    fn own(&self) -> bool {
        match &self.target.change {
            Work::Pull(pull) => pull.author.eq_ignore_ascii_case(&self.target.viewer),
            Work::Branch(_) => false,
        }
    }

    /// Whether there is a pull request to post to.
    pub(super) fn may_post(&self) -> bool {
        matches!(self.target.change, Work::Pull(_)) && self.target.repo.is_some()
    }

    /// Opens the page a review is written on.
    pub(super) fn begin(&mut self) {
        match self.may_post() {
            true => self.posting = Some(Posting::default()),
            false => {
                self.said = Some(String::from(
                    "A branch has no pull request to write on yet.",
                ));
            }
        }
    }

    /// The notes to post, each at the line it is on now, and how many have
    /// lost their line.
    fn posted(&self) -> (Vec<Note>, usize) {
        let notes = self.record.notes.iter();
        let found: Vec<Note> = notes
            .filter_map(|note| {
                let entry = self.entries.iter().find(|it| it.file.path == note.path)?;
                let line = place(note, &entry.file)?;
                Some(Note {
                    line,
                    ..note.clone()
                })
            })
            .collect();
        let lost = self.record.notes.len() - found.len();
        (found, lost)
    }

    fn draft(&self) -> Option<Draft> {
        let Work::Pull(pull) = &self.target.change else {
            return None;
        };
        let posting = self.posting.as_ref()?;
        Some(Draft {
            repo: self.target.repo.clone()?,
            number: pull.number,
            head: self.record.head.clone(),
            verdict: posting.verdict,
            body: posting.body.text().trim().to_string(),
            notes: self.posted().0,
        })
    }

    pub(super) fn post(&mut self, id: u64, message: PostMessage) -> Task<Message> {
        let draft = self.draft();
        let send = super::fetch::wrap(id, self.serial);
        let Some(posting) = &mut self.posting else {
            return Task::none();
        };
        match (message, &mut posting.stage) {
            (PostMessage::Verdict(verdict), Stage::Writing) => posting.verdict = verdict,
            (PostMessage::Typed(action), Stage::Writing) => posting.body.perform(action),
            (PostMessage::Look, Stage::Writing) => {
                let Some(draft) = draft else {
                    return Task::none();
                };
                posting.error = draft.lacks().map(String::from);
                if posting.error.is_some() {
                    return Task::none();
                }
                posting.stage = Stage::Asking;
                let look = async move {
                    let (program, path) = poster()?;
                    post::look(&program, &path, draft).await
                };
                return Task::perform(look, move |looked| {
                    send(ScreenMessage::Post(PostMessage::Looked(Arc::new(looked))))
                });
            }
            (PostMessage::Looked(looked), Stage::Asking) => match &*looked {
                Ok(preview) => posting.stage = Stage::Shown(Box::new(preview.clone())),
                Err(error) => {
                    posting.error = Some(error.clone());
                    posting.stage = Stage::Writing;
                }
            },
            (PostMessage::Send, Stage::Shown(preview)) => {
                let preview = preview.clone();
                // The page has no button from here on, so one preview is
                // posted once.
                posting.stage = Stage::Posting;
                let post = async move {
                    let (program, path) = poster().map_err(Failed::Not)?;
                    post::send(&program, &path, &preview).await
                };
                return Task::perform(post, move |sent| {
                    send(ScreenMessage::Post(PostMessage::Sent(Arc::new(sent))))
                });
            }
            (PostMessage::Sent(sent), Stage::Posting) => match &*sent {
                Ok(url) => {
                    posting.stage = Stage::Posted(url.clone());
                    let (posted, _) = self.posted();
                    let left = |note: &Note| {
                        let same = |it: &Note| it.text == note.text && it.on == note.on;
                        !posted.iter().any(|it| it.path == note.path && same(it))
                    };
                    self.record.notes.retain(left);
                    self.save();
                }
                Err(failed) => {
                    posting.stage = Stage::Writing;
                    posting.error = Some(match failed {
                        Failed::Not(why) => format!("Not posted. {why}"),
                        Failed::Unknown(why) => format!(
                            "It may have been posted: {why}. Look at the pull request on GitHub before you press again."
                        ),
                    });
                }
            },
            (PostMessage::Edit, Stage::Shown(_)) => posting.stage = Stage::Writing,
            // What is on its way to GitHub is waited for.
            (PostMessage::Close, stage) if !matches!(stage, Stage::Posting) => {
                self.posting = None;
                return self.again(id);
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn post_page<'a>(&'a self, id: u64, posting: &'a Posting) -> Element<'a, Message> {
        let act = |words: &'a str, message: PostMessage| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press(self.send(id, ScreenMessage::Post(message)))
        };
        let mut body = column![].spacing(space::M).max_width(PAGE);
        body = match &posting.stage {
            Stage::Writing | Stage::Asking => self.writing(id, posting, body),
            Stage::Shown(preview) => {
                let acts = row![
                    act(post_words(preview.draft().verdict), PostMessage::Send)
                        .style(style::primary),
                    act("Back to editing", PostMessage::Edit),
                ];
                shown(preview, body).push(acts.spacing(space::M))
            }
            Stage::Posting => body.push(label("Posting to GitHub...")),
            Stage::Posted(url) => {
                let open = Message::Reviews(id, ReviewsMessage::Open(url.clone()));
                body.push(text("Posted").size(size::SUBTITLE).font(style::ui_strong()))
                    .push(label("The notes that were posted are no longer kept here."))
                    .push(
                        row![
                            act("Open on GitHub", PostMessage::Close).on_press(open),
                            act("Back to the diff", PostMessage::Close),
                        ]
                        .spacing(space::M),
                    )
            }
        };
        scrollable(container(body).padding(space::XL))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }

    fn writing<'a>(
        &'a self,
        id: u64,
        posting: &'a Posting,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let say = super::fetch::wrap(id, self.serial);
        body = body.push(
            text("Write a review")
                .size(size::SUBTITLE)
                .font(style::ui_strong()),
        );
        body = body.push(quiet(
            "Nothing is posted from this page. The next one shows exactly what would be.",
        ));
        let mut verdicts = row![].spacing(space::S);
        for verdict in Verdict::offered(self.own()) {
            let message = ScreenMessage::Post(PostMessage::Verdict(*verdict));
            verdicts = verdicts.push(
                button(label(verdict.label()).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(posting.verdict == *verdict))
                    .on_press(say(message)),
            );
        }
        body = body.push(verdicts);
        if self.own() {
            body = body.push(quiet("You opened this pull request. GitHub does not let an author approve their own, so only a comment is offered."));
        }
        let typed = say.clone();
        body = body.push(
            text_editor(&posting.body)
                .placeholder("What you want to say about the whole change")
                .size(size::BODY)
                .height(NOTE * 2.0)
                .padding(space::M)
                .style(style::composer)
                .on_action(move |action| typed(ScreenMessage::Post(PostMessage::Typed(action)))),
        );
        let (notes, lost) = self.posted();
        body = body.push(quiet(match notes.len() {
            0 => String::from("No note on a line goes with it."),
            1 => String::from("1 note on a line goes with it."),
            count => format!("{count} notes on lines go with it."),
        }));
        if lost > 0 {
            body = body.push(label(format!("{lost} of your notes are on lines that are gone. They are not posted, and stay here.")).style(style::wait));
        }
        if let Some(error) = &posting.error {
            body = body.push(label(error.as_str()).style(style::bad));
        }
        let asking = matches!(posting.stage, Stage::Asking);
        let words = match asking {
            true => "Asking GitHub...",
            false => "Show what will be posted",
        };
        let look = button(label(words).style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::primary)
            .on_press_maybe((!asking).then(|| say(ScreenMessage::Post(PostMessage::Look))));
        let back = button(label("Cancel").style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::secondary)
            .on_press(say(ScreenMessage::Post(PostMessage::Close)));
        body.push(row![look, back].spacing(space::M))
    }
}

/// What the button that posts says it does.
fn post_words(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Comment => "Post this comment to GitHub",
        Verdict::Approve => "Approve on GitHub",
        Verdict::RequestChanges => "Request changes on GitHub",
    }
}

/// Exactly what will be posted, where, and as whom.
fn shown<'a>(preview: &'a Preview, mut body: Column<'a, Message>) -> Column<'a, Message> {
    let draft = preview.draft();
    let short: String = draft.head.chars().take(12).collect();
    body = body.push(
        text("This is what will be posted")
            .size(size::SUBTITLE)
            .font(style::ui_strong()),
    );
    let facts = [
        ("As", preview.viewer().to_string()),
        ("Kind", draft.verdict.label().to_string()),
        (
            "On",
            format!(
                "{} #{} {}",
                draft.repo.slug(),
                draft.number,
                preview.title()
            ),
        ),
        ("Commit", short),
    ];
    for (name, value) in facts {
        body = body.push(
            row![
                container(quiet(name)).width(NOTE),
                label(value).width(Length::Fill)
            ]
            .spacing(space::M),
        );
    }
    let quoted = |words: &'a str| {
        container(text(words).size(size::BODY))
            .padding(space::L)
            .width(Length::Fill)
            .style(style::well(false))
    };
    body = match draft.body.is_empty() {
        true => body.push(quiet("With no words of its own.")),
        false => body.push(quoted(&draft.body)),
    };
    for note in &draft.notes {
        let side = if note.old { "old line" } else { "line" };
        body = body.push(quiet(format!("{}, {side} {}", note.path, note.line)).font(style::mono()));
        body = body.push(quoted(&note.text));
    }
    body.push(Space::new().height(space::S))
}
