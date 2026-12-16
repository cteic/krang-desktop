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

use super::super::{App, Body, Message};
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

    pub fn finding(&self) -> Option<&Finding> {
        self.finding.as_ref()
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

impl App {
    /// The focused pane, when it is a chat.
    pub(in crate::app) fn focused_chat(&self) -> Option<u64> {
        let id = self.focused_id()?;
        let chat = matches!(
            self.panes.get(&id).map(|pane| &pane.body),
            Some(Body::Chat(_))
        );
        chat.then_some(id)
    }

    /// The focused chat, when its find bar is open.
    pub(in crate::app) fn finding_chat(&self) -> Option<u64> {
        let id = self.focused_chat()?;
        match self.panes.get(&id).map(|pane| &pane.body) {
            Some(Body::Chat(chat)) if chat.finding().is_some() => Some(id),
            _ => None,
        }
    }

    /// Up or Down in a chat with its find bar open: to the match before or
    /// the next, while the bar has the keyboard. In the message box the
    /// keys move the cursor as before.
    pub(in crate::app) fn find_step(&self, id: u64, by: i32) -> Task<Message> {
        let bar = ChatPane::find_input_id(id);
        iced::advanced::widget::operate(operation::focusable::is_focused(bar)).then(
            move |focused| match focused {
                true => Task::done(Message::Chat(id, ChatMessage::Find(FindMessage::Step(by)))),
                false => Task::none(),
            },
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

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::super::super::{App, Body, Message, Options, shortcuts::Action};
    use super::*;
    use crate::chat::event::AgentEvent;
    use crate::chat::transcript::Transcript;
    use crate::shell::layout::{PaneKind, PaneSpec, TabSpec, Tree};

    /// A chat in which tides come up twelve times, then the ledger once.
    fn transcript() -> Transcript {
        let mut transcript = Transcript::default();
        for (said, reply) in [("Tell me about TIDES", "They are long."); 12]
            .into_iter()
            .chain([("Why is the ledger slow?", "The tides of the ledger.")])
        {
            transcript.send(String::from(said));
            transcript.apply(AgentEvent::Text(String::from(reply)));
            transcript.exit(Some(0), "");
        }
        transcript
    }

    fn shows(app: &App, words: &str) -> bool {
        simulator(app.view()).find(words).is_ok()
    }

    fn pane(app: &App, id: u64) -> &ChatPane {
        match app.panes.get(&id).map(|pane| &pane.body) {
            Some(Body::Chat(chat)) => chat,
            _ => panic!("pane {id} is not a chat"),
        }
    }

    #[test]
    fn cmd_f_finds_in_the_open_chat_and_steps_through_the_matches() {
        let dir = std::env::temp_dir().join(format!("krang-find-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let (mut app, _unrun) = App::boot(Options {
            state_dir: Some(dir.clone()),
            ..Options::default()
        });
        app.persist = false;
        let (tab, _unrun) = app.build_tab(TabSpec {
            title: String::from("chat"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Chat {
                    agent: crate::chat::Agent::Claude,
                    directory: Some(String::from("/tmp")),
                    mode: crate::chat::Mode::ReadOnly,
                    trusted: true,
                    transcript: transcript(),
                    model: None,
                    local_only: Some(false),
                    draft: String::new(),
                },
            }),
            focus: Some(0),
            maximized: false,
            project: None,
        });
        app.tabs.push(tab);
        app.active = app.tabs.len() - 1;
        let Some(id) = app.focused_chat() else {
            panic!("no chat has the keyboard");
        };
        let _ = app.update(Message::Shortcut(Action::Find));
        assert!(pane(&app, id).finding().is_some());
        assert!(shows(&app, "Previous") && shows(&app, "Next"));
        let say = |find| Message::Chat(id, ChatMessage::Find(find));
        let _ = app.update(say(FindMessage::Typed(String::from("tides"))));
        let count = |app: &App| {
            pane(app, id)
                .finding()
                .map(|f| (f.current, f.matches.len()))
        };
        // Thirteen messages say tides. The newest match is shown first.
        assert_eq!(count(&app), Some((12, 13)));
        assert!(shows(&app, "13 of 13"));
        let _ = app.update(say(FindMessage::Step(1)));
        assert_eq!(count(&app), Some((0, 13)));
        let _ = app.update(say(FindMessage::Step(-1)));
        assert_eq!(count(&app), Some((12, 13)));
        // The words are marked where they are, whatever their case.
        let chat = pane(&app, id);
        let first = chat.finding().map(|f| f.matches[0].clone());
        let Some((item, marks)) = first else {
            panic!("no match");
        };
        let Some(Item::User { text }) = chat.transcript.items.get(item) else {
            panic!("the first match is not what was said");
        };
        let marked: Vec<&str> = marks.iter().map(|mark| &text[mark.clone()]).collect();
        assert_eq!(marked, ["TIDES"]);
        // Each marked message has an id the scroll looks for.
        assert!(
            simulator(app.view())
                .find(ChatPane::item_id(id, item))
                .is_ok()
        );
        let _ = app.update(say(FindMessage::Typed(String::from("t"))));
        assert!(shows(&app, "Type 2 letters or more"));
        let _ = app.update(say(FindMessage::Typed(String::from("nowhere"))));
        assert!(shows(&app, "Not in this chat"));
        let _ = app.update(Message::Shortcut(Action::Escape));
        assert!(pane(&app, id).finding().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The scroll lands with the message a little below the view's top.
    #[test]
    fn reveal_brings_a_message_near_the_top_of_an_anchored_transcript() {
        use iced::advanced::Widget;
        use iced::advanced::layout::{Layout, Limits};
        use iced::advanced::widget::Tree as State;
        use iced::widget::{Space, column};
        use iced::{Size, Theme};

        use super::super::super::scroll::{self, Locate};

        let id = Id::new("transcript");
        let items = (0..20).map(|n| {
            container(Space::new().height(100.0))
                .id(Id::from(format!("item-{n}")))
                .into()
        });
        let mut widget: iced::widget::Scrollable<'static, (), Theme, ()> =
            scroll::anchored(column(items), id.clone());
        let mut state = State::new(&widget as &dyn Widget<(), Theme, ()>);
        let mut run = |operation: &mut dyn Operation<()>| {
            let limits = Limits::new(Size::ZERO, Size::new(400.0, 500.0));
            let node = widget.layout(&mut state, &(), &limits);
            widget.operate(&mut state, Layout::new(&node), &(), operation);
        };
        let mut reveal = Reveal::new(id.clone(), Id::from("item-5"));
        run(&mut reveal);
        let Outcome::Chain(mut scroll) = Operation::<()>::finish(&reveal) else {
            panic!("the message was not found");
        };
        run(scroll.as_mut());
        let mut locate = Locate::new(id);
        run(&mut operation::black_box(&mut locate));
        let place = Operation::finish(&locate);
        // 2,000 high in a view of 500. The message starts at 500.
        let Outcome::Some(place) = place else {
            panic!("no place");
        };
        assert_eq!(place.hidden - place.below, 500.0 - ABOVE);
        // A message that is not there scrolls nothing.
        let mut missing = Reveal::new(Id::new("transcript"), Id::from("item-99"));
        run(&mut missing);
        assert!(matches!(Operation::<()>::finish(&missing), Outcome::None));
    }
}
