//! Posting a review to GitHub. It takes two presses: the first asks GitHub
//! how the pull request stands and shows exactly what would be posted,
//! where and as whom. Only that page has the button that posts, and no key
//! presses it.

use std::sync::Arc;

use iced::widget::{Column, Space, button, column, container, row, scrollable, text, text_editor};
use iced::{Element, Length, Padding, Task};

use crate::review::feedback::{self, Found, Kind, ON_GITHUB, Posted, RUN_HERE};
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

/// A follow-up's issue in Krang Work: the note's id, where the note is,
/// and the issue's id or why it was not made. None while it is made.
pub struct Filing {
    pub id: String,
    pub place: String,
    pub made: Option<Result<String, String>>,
}

#[derive(Default)]
pub struct Posting {
    pub verdict: Verdict,
    pub body: text_editor::Content,
    pub stage: Stage,
    pub error: Option<String>,
    /// How many posted notes were added to PR feedback, or why none were.
    pub kept: Option<Result<usize, String>>,
    pub filings: Vec<Filing>,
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
    /// A follow-up's issue was made, or was not: the note's id, and the
    /// issue's id or why.
    Filed(String, Arc<Result<String, String>>),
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

/// The `krang` a follow-up's issue is made with. The self-test may use
/// a stand-in only.
fn filer() -> Result<std::path::PathBuf, String> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if set("KRANG_SELFTEST") && !set(crate::work::ENV_BIN) {
        return Err(String::from("a self-test makes no issue"));
    }
    crate::work::add::found().ok_or_else(|| String::from("the krang command was not found"))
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
        // An issue may be made after the page was closed. It is kept all
        // the same.
        if let PostMessage::Filed(note, made) = message {
            self.filed(&note, &made);
            return Task::none();
        }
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
                    let kept = self.keep_posted(&posted, url);
                    return self.follow_ups(id, kept);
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
                for filing in &posting.filings {
                    body = body.push(filed_words(filing));
                }
                let open = Message::Reviews(id, ReviewsMessage::Open(url.clone()));
                body.push(text("Posted").size(size::SUBTITLE).font(style::ui_strong()))
                    .push(label("The notes that were posted are no longer kept here."))
                    .push(kept_words(posting))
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
        if let Some(words) = labelled(note) {
            body = body.push(quiet(words));
        }
    }
    body.push(Space::new().height(space::S))
}

/// What a note's kind and label say, when either was chosen.
pub fn labelled(note: &Note) -> Option<String> {
    let label = note.label;
    let words = label.words();
    match (label.kind, words.is_empty()) {
        (Kind::FixNow, true) => None,
        (Kind::FixNow, false) => Some(words),
        (Kind::FollowUp, true) => Some(String::from(
            "Follow-up: an issue is made in Krang Work once it is posted",
        )),
        (Kind::FollowUp, false) => Some(format!(
            "Follow-up, {}: an issue is made in Krang Work once it is posted",
            words.to_lowercase()
        )),
    }
}

/// How many posted notes went to PR feedback.
fn kept_words<'a>(posting: &Posting) -> iced::widget::Text<'a> {
    match &posting.kept {
        None => quiet(""),
        Some(Ok(0)) => quiet("No note on a line went with it, so PR feedback has nothing new."),
        Some(Ok(1)) => quiet("The note was added to PR feedback."),
        Some(Ok(count)) => quiet(format!("The {count} notes were added to PR feedback.")),
        Some(Err(why)) => label(format!(
            "The notes could not be added to PR feedback: {why}"
        ))
        .style(style::bad),
    }
}

/// Whether a follow-up's issue was made.
fn filed_words<'a>(filing: &Filing) -> iced::widget::Text<'a> {
    match &filing.made {
        None => quiet(format!(
            "Making an issue in Krang Work for {}...",
            filing.place
        )),
        Some(Ok(issue)) => label(format!(
            "Made {issue} in Krang Work for {}. It waits for your approval.",
            filing.place
        )),
        Some(Err(why)) => label(format!(
            "No issue was made for {}: {why}. The note is posted all the same.",
            filing.place
        ))
        .style(style::wait),
    }
}

impl Screen {
    /// Adds the notes GitHub took to PR feedback, with the reviewers that
    /// found something near each. Gives what was added.
    fn keep_posted(&mut self, notes: &[Note], review: &str) -> Vec<Posted> {
        let (Work::Pull(pull), Some(repo)) = (&self.target.change, &self.target.repo) else {
            return Vec::new();
        };
        let slug = repo.slug();
        let at = crate::shell::ledger::now_seconds();
        let mut posted: Vec<Posted> = notes
            .iter()
            .map(|note| Posted {
                id: feedback::id(&slug, pull.number, &note.path, note.line, &note.text, at),
                repo: slug.clone(),
                number: pull.number,
                title: pull.title.clone(),
                url: pull.url.clone(),
                review_url: review.to_string(),
                head: self.record.head.clone(),
                path: note.path.clone(),
                old: note.old,
                start: note.line,
                end: note.line,
                text: note.text.clone(),
                label: note.label,
                posted_at: at,
                outcome: Default::default(),
                caught_by: Vec::new(),
                issue: None,
                issue_error: None,
            })
            .collect();
        let threads = pull
            .threads
            .iter()
            .filter(|it| it.from_coderabbit() && !it.old);
        let mut found: Vec<Found> = threads
            .filter_map(|thread| {
                Some(Found {
                    reviewer: ON_GITHUB,
                    path: thread.path.clone(),
                    line: thread.line?,
                })
            })
            .collect();
        let state = self.state.as_deref();
        let here = crate::review::rabbit::kept(state, &self.target.folder, &pull.head);
        let here = here.filter(|stored| stored.head == self.record.head);
        found.extend(
            here.into_iter()
                .flat_map(|stored| stored.findings)
                .filter_map(|it| {
                    Some(Found {
                        reviewer: RUN_HERE,
                        path: it.file,
                        line: it.line?,
                    })
                }),
        );
        feedback::catch(&mut posted, &found);
        let kept = match (state, posted.is_empty()) {
            (_, true) => Ok(0),
            (None, false) => Err(String::from("this review has no state folder")),
            (Some(dir), false) => feedback::add(dir, &posted)
                .map(|()| posted.len())
                .map_err(|error| error.to_string()),
        };
        let failed = kept.is_err();
        if let Some(posting) = &mut self.posting {
            posting.kept = Some(kept);
        }
        if failed { Vec::new() } else { posted }
    }

    /// Makes an issue in Krang Work for each follow-up, off the window's
    /// thread, one task each.
    fn follow_ups(&mut self, id: u64, posted: Vec<Posted>) -> Task<Message> {
        let send = super::fetch::wrap(id, self.serial);
        let mut tasks = Vec::new();
        for note in posted
            .into_iter()
            .filter(|it| it.label.kind == Kind::FollowUp)
        {
            let place = format!("{}, line {}", note.path, note.start);
            if let Some(posting) = &mut self.posting {
                posting.filings.push(Filing {
                    id: note.id.clone(),
                    place,
                    made: None,
                });
            }
            let title = crate::work::add::title(&note.text, &note.repo, note.number);
            let words =
                crate::work::add::description(&note.url, &note.path, note.start, &note.text);
            let make = move || {
                let program = filer()?;
                crate::work::add::issue(&program, &title, &words)
            };
            let made = super::super::read::blocking(make, Err);
            let send = send.clone();
            let note = note.id;
            tasks.push(Task::perform(made, move |made| {
                send(ScreenMessage::Post(PostMessage::Filed(
                    note.clone(),
                    Arc::new(made),
                )))
            }));
        }
        Task::batch(tasks)
    }

    /// Keeps a follow-up's issue, or why it was not made, with its note.
    fn filed(&mut self, note: &str, made: &Result<String, String>) {
        if let Some(posting) = &mut self.posting
            && let Some(filing) = posting.filings.iter_mut().find(|it| it.id == note)
        {
            filing.made = Some(made.clone());
        }
        let Some(dir) = self.state.clone() else {
            return;
        };
        let changed = feedback::change(&dir, |it| {
            if it.id == note {
                (it.issue, it.issue_error) = match made {
                    Ok(issue) => (Some(issue.clone()), None),
                    Err(why) => (None, Some(why.clone())),
                };
            }
        });
        if let Err(error) = changed {
            self.said = Some(format!("PR feedback could not be saved: {error}"));
        }
    }
}
