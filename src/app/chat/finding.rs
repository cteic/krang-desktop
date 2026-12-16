//! Find in an open chat: a bar over the transcript, the matching words
//! marked, and Up and Down to go from one matching message to the next.
//! The words are read as the chat search reads them, see
//! `crate::shell::chat_search`.

use std::ops::Range;

use iced::advanced::widget::operation::{Outcome, Scrollable as ScrollState};
use iced::advanced::widget::{Id, Operation, operation};
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::text::Span;
use iced::widget::{button, container, rich_text, row, span, text, text_input};
use iced::{Element, Length, Padding, Rectangle, Task, Vector};

use crate::chat::transcript::Item;
use crate::shell::chat_search::{Query, Unread};
use crate::style::{self, Icon, size, space};

use super::super::Message;
use super::{ChatMessage, ChatPane};

/// What is being found in a chat, and where.
#[derive(Debug, Default)]
pub struct Finding {
    pub(in crate::app) typed: String,
    query: Option<Result<Query, Unread>>,
    /// Each message that holds a word, by its place in the transcript, and
    /// where in its text the words are.
    pub(in crate::app) matches: Vec<(usize, Vec<Range<usize>>)>,
    /// The match on show.
    pub(in crate::app) current: usize,
}

#[derive(Debug, Clone)]
pub enum FindMessage {
    /// Open the bar, or give it the keyboard when it is open.
    Open,
    Typed(String),
    /// To the next match, or with -1 the one before.
    Step(i32),
    Close,
}

/// Room left above a match brought into view.
const ABOVE: f32 = space::XXL;

impl ChatPane {
    pub fn find_input_id(id: u64) -> Id {
        Id::from(format!("chat-find-{id}"))
    }

    pub fn item_id(id: u64, index: usize) -> Id {
        Id::from(format!("chat-item-{id}-{index}"))
    }

    /// Opens the find bar. `typed` replaces what is in it. `at` is the
    /// message to show, when it matches; otherwise the newest match is.
    pub(in crate::app) fn open_find(
        &mut self,
        id: u64,
        typed: Option<&str>,
        at: Option<usize>,
    ) -> Task<Message> {
        let finding = self.finding.get_or_insert_with(Finding::default);
        if let Some(typed) = typed {
            finding.typed = String::from(typed);
        }
        self.refind();
        if let Some(finding) = self.finding.as_mut() {
            let found = at.and_then(|at| finding.matches.iter().position(|(item, _)| *item == at));
            finding.current = found.unwrap_or(finding.matches.len().saturating_sub(1));
        }
        Task::batch([
            iced::widget::operation::focus(Self::find_input_id(id)),
            self.reveal(id),
        ])
    }

    pub(in crate::app) fn find(&mut self, id: u64, message: FindMessage) -> Task<Message> {
        if matches!(message, FindMessage::Open) {
            return self.open_find(id, None, None);
        }
        let Some(finding) = self.finding.as_mut() else {
            return Task::none();
        };
        match message {
            FindMessage::Open => {}
            FindMessage::Typed(typed) => {
                finding.typed = typed;
                self.refind();
                if let Some(finding) = self.finding.as_mut() {
                    finding.current = finding.matches.len().saturating_sub(1);
                }
            }
            FindMessage::Step(by) => {
                let count = finding.matches.len() as i32;
                if count > 0 {
                    finding.current = (finding.current as i32 + by).rem_euclid(count) as usize;
                }
            }
            FindMessage::Close => {
                self.finding = None;
                return iced::widget::operation::focus(Self::input_id(id));
            }
        }
        self.reveal(id)
    }

    /// Reads the bar's words again and finds them in the transcript. Called
    /// when either changes.
    pub(super) fn refind(&mut self) {
        let Some(finding) = self.finding.as_mut() else {
            return;
        };
        let query = Query::parse(&finding.typed);
        finding.matches.clear();
        if let Ok(query) = &query {
            for (index, item) in self.transcript.items.iter().enumerate() {
                let (Item::User { text } | Item::Assistant { text, .. }) = item else {
                    continue;
                };
                let marks = query.marks(text);
                if !marks.is_empty() {
                    finding.matches.push((index, marks));
                }
            }
        }
        finding.query = Some(query);
        finding.current = finding.current.min(finding.matches.len().saturating_sub(1));
    }

    /// Where the words are in message `index`, while the bar is open.
    pub(super) fn marks_of(&self, index: usize) -> Option<(&[Range<usize>], bool)> {
        let finding = self.finding.as_ref()?;
        let at = finding
            .matches
            .iter()
            .position(|(item, _)| *item == index)?;
        Some((&finding.matches[at].1, at == finding.current))
    }

    /// Scrolls the transcript so the match on show is near its top.
    fn reveal(&self, id: u64) -> Task<Message> {
        let finding = self.finding.as_ref();
        let Some((item, _)) = finding.and_then(|finding| finding.matches.get(finding.current))
        else {
            return Task::none();
        };
        iced::advanced::widget::operate(Reveal::new(
            Self::transcript_id(id),
            Self::item_id(id, *item),
        ))
    }

    /// The bar over the transcript, when it is open.
    pub(super) fn find_bar(&self, id: u64) -> Option<Element<'_, ChatMessage>> {
        let finding = self.finding.as_ref()?;
        let say = |message| ChatMessage::Find(message);
        let input = text_input("Find in this chat", &finding.typed)
            .id(Self::find_input_id(id))
            .size(size::BODY)
            .padding(Padding::from([space::XS, space::M]))
            .style(style::bare_input)
            .on_input(move |typed| say(FindMessage::Typed(typed)))
            .on_submit(say(FindMessage::Step(1)));
        let count = finding.matches.len();
        let state = match &finding.query {
            Some(Err(Unread::TooShort)) => String::from("Type 2 letters or more"),
            Some(Err(Unread::Empty)) | None => String::new(),
            Some(Ok(_)) if count == 0 => String::from("Not in this chat"),
            Some(Ok(_)) => format!("{} of {count}", finding.current + 1),
        };
        let step = |label: &'static str, by: i32, says: &'static str| {
            let press = button(text(label).size(size::META).style(style::inherit))
                .padding(Padding::from([space::XXS, space::S]))
                .style(style::quiet)
                .on_press_maybe((count > 1).then_some(say(FindMessage::Step(by))));
            style::hint(press, says, None)
        };
        let close = button(style::close_mark())
            .padding(Padding::from([space::XXS, space::S]))
            .style(style::quiet)
            .on_press(say(FindMessage::Close));
        let bar = row![
            style::icon(Icon::Search),
            container(input).width(Length::Fill),
            text(state)
                .size(size::META)
                .style(style::muted)
                .wrapping(text::Wrapping::None),
            step("Previous", -1, "The match before, or press Up"),
            step("Next", 1, "The next match, or press Down"),
            style::hint(close, "Close find, Esc", None),
        ]
        .spacing(space::S)
        .align_y(iced::Alignment::Center);
        Some(
            container(bar)
                .padding(Padding::from([space::XS, space::L]))
                .style(style::composer_card(true))
                .into(),
        )
    }
}

/// `text` drawn with its `marks` picked out. The match on show is marked
/// more strongly than the others.
pub(super) fn marked<'a>(
    said: &'a str,
    marks: &[Range<usize>],
    current: bool,
    mode: style::Mode,
    font_size: f32,
) -> Element<'a, ChatMessage> {
    let tokens = mode.tokens();
    let (ink, fill) = match current {
        true => (tokens.accent_ink, tokens.accent),
        false => (tokens.ink, tokens.accent_soft),
    };
    let mut spans: Vec<Span<'a, (), iced::Font>> = Vec::new();
    let mut at = 0;
    for mark in marks {
        if mark.start < at || mark.end > said.len() {
            continue;
        }
        if mark.start > at {
            spans.push(span(&said[at..mark.start]));
        }
        spans.push(
            span(&said[mark.clone()])
                .color(ink)
                .background(fill)
                .border(iced::border::rounded(style::radius::XS)),
        );
        at = mark.end;
    }
    if at < said.len() {
        spans.push(span(&said[at..]));
    }
    rich_text(spans)
        .size(font_size)
        .line_height(style::leading::PROSE)
        .into()
}

/// Finds where a message is in a transcript, then scrolls it into view.
/// The transcript is anchored to its bottom, see `super::super::scroll`.
struct Reveal {
    scroll: Id,
    item: Id,
    view: Option<(Rectangle, Rectangle)>,
    target: Option<Rectangle>,
}

impl Reveal {
    fn new(scroll: Id, item: Id) -> Self {
        Self {
            scroll,
            item,
            view: None,
            target: None,
        }
    }

    /// How far from the bottom the transcript is scrolled to show it.
    fn offset(&self) -> Option<f32> {
        let ((bounds, content), target) = (self.view?, self.target?);
        let hidden = (content.height - bounds.height).max(0.0);
        let top = (target.y - content.y - ABOVE).clamp(0.0, hidden);
        Some(hidden - top)
    }
}

impl<T: Send + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn ScrollState,
    ) {
        if id == Some(&self.scroll) {
            self.view = Some((bounds, content_bounds));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.item) {
            self.target = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<T> {
        match self.offset() {
            Some(y) => Outcome::Chain(Box::new(operation::scrollable::scroll_to(
                self.scroll.clone(),
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ))),
            None => Outcome::None,
        }
    }
}

impl ChatPane {
    /// A message that holds the words, with them marked. Markdown is not
    /// drawn while it is marked: the text is shown as it was written.
    pub(super) fn found_view<'a>(
        &'a self,
        item: &'a Item,
        marks: &[Range<usize>],
        current: bool,
        mode: style::Mode,
        focused: bool,
    ) -> Element<'a, ChatMessage> {
        match item {
            Item::User { text: said } => container(
                container(marked(said, marks, current, mode, size::PROSE))
                    .padding(Padding::from([space::L, space::XXL]))
                    .max_width(style::measure::SAID)
                    .style(style::bubble(focused)),
            )
            .align_right(Length::Fill)
            .into(),
            Item::Assistant { text: said, .. } => marked(said, marks, current, mode, size::PROSE),
            _ => iced::widget::Space::new().into(),
        }
    }
}
