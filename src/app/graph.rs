//! The graph pane: Krang's questions, claims, evidence and decisions, and
//! how they link projects. Chat and Code are two views of one store, so a
//! link may cross. The pane reads the tracker and never writes to it.

mod drawing;

use std::fmt;
use std::sync::Arc;

use iced::widget::{Space, button, column, container, pick_list, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::shell::prefs::Side;
use crate::style::{self, measure, size, space};
use crate::work::nodes::{self, Filter, Graph, Kind, Node, Show, Status};

use super::{App, Body, Message, Pane};

#[derive(Debug, Clone)]
pub enum GraphMessage {
    Refresh,
    Loaded(Arc<Result<Vec<Node>, String>>),
    /// One side, or both with none.
    Side(Option<Side>),
    Show(Show),
    Group(Pick<String>),
    Kind(Pick<Kind>),
    /// Open a node's card, on its own side when one side is shown.
    Open(String),
    /// To the node the open one was reached from.
    Back,
    Close,
    /// The map of the nodes, or the list of them.
    Map(bool),
    /// Draw what is around the open node, or list its links.
    Draw(bool),
    /// A source or a pull request, in the browser.
    Link(String),
    Copy(String),
}

/// A choice in a list whose first line is every one of them.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick<T> {
    Every(&'static str),
    One(T),
}

impl<T> Pick<T> {
    fn one(self) -> Option<T> {
        match self {
            Pick::Every(_) => None,
            Pick::One(one) => Some(one),
        }
    }

    fn of(one: Option<T>, every: &'static str) -> Self {
        one.map_or(Pick::Every(every), Pick::One)
    }
}

impl<T: fmt::Display> fmt::Display for Pick<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Pick::Every(words) => out.write_str(words),
            Pick::One(one) => one.fmt(out),
        }
    }
}

const EVERY_PROJECT: &str = "Every project";
const EVERY_KIND: &str = "Every kind";

/// The width of the kind at the start of a row.
const KIND_WIDTH: f32 = 64.0;

pub struct GraphPane {
    pub filter: Filter,
    graph: Graph,
    error: Option<String>,
    loading: bool,
    /// The nodes opened one from another; the last is on show.
    trail: Vec<String>,
    /// The nodes are drawn as a map, and not listed.
    map: bool,
    /// The open node's links are drawn, and not listed.
    drawn: bool,
    /// The day, as `2026-03-02`, for a decision's review date.
    today: String,
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn meta<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META)
}

pub fn side_name(side: Side) -> &'static str {
    match side {
        Side::Chat => "Chat",
        Side::Code => "Code",
    }
}

fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// The day now, by UTC: a review date needs no finer clock.
fn today() -> String {
    let day = super::worklog::now(None) / 86_400;
    let (year, month, day) = crate::shell::spend::date(i64::try_from(day).unwrap_or_default());
    format!("{year:04}-{month:02}-{day:02}")
}

impl GraphPane {
    pub fn new(id: u64, side: Option<Side>) -> (Self, Task<Message>) {
        let pane = Self {
            filter: Filter {
                side,
                ..Filter::default()
            },
            graph: Graph::default(),
            error: None,
            loading: true,
            trail: Vec::new(),
            map: true,
            drawn: true,
            today: today(),
        };
        (pane, load(id))
    }

    /// The node whose card is open.
    pub fn open(&self) -> Option<&Node> {
        self.graph.get(self.trail.last()?)
    }

    /// The first node with a link that crosses sides, for the self-test.
    pub fn first_crossing(&self) -> Option<&Node> {
        let nodes = self.graph.nodes();
        nodes.iter().find(|node| self.graph.crosses(node))
    }

    /// With one side on show, the side follows the open node.
    fn follow(&mut self) {
        if let Some(side) = self.open().map(Node::side)
            && self.filter.side.is_some_and(|shown| shown != side)
        {
            self.filter.side = Some(side);
            self.filter.group = None;
        }
    }

    pub fn update(&mut self, id: u64, message: GraphMessage) -> Task<Message> {
        match message {
            GraphMessage::Refresh => {
                self.loading = true;
                self.today = today();
                return load(id);
            }
            GraphMessage::Loaded(result) => {
                self.loading = false;
                match &*result {
                    Ok(nodes) => {
                        self.graph = Graph::new(nodes.clone());
                        self.error = None;
                        let graph = &self.graph;
                        self.trail.retain(|node| graph.get(node).is_some());
                    }
                    Err(error) => self.error = Some(error.clone()),
                }
            }
            GraphMessage::Side(side) => {
                self.filter.side = side;
                self.filter.group = None;
                let away = |node: &Node| side.is_some_and(|side| side != node.side());
                if self.open().is_some_and(away) {
                    self.trail.clear();
                }
            }
            GraphMessage::Show(show) => self.filter.show = show,
            GraphMessage::Group(group) => self.filter.group = group.one(),
            GraphMessage::Kind(kind) => self.filter.kind = kind.one(),
            GraphMessage::Open(node) => {
                if self.graph.get(&node).is_some() && self.trail.last() != Some(&node) {
                    self.trail.push(node);
                }
                self.follow();
                return iced::widget::operation::scroll_to(
                    Self::scroll_id(id),
                    scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
            }
            GraphMessage::Back => {
                self.trail.pop();
                self.follow();
            }
            GraphMessage::Close => self.trail.clear(),
            GraphMessage::Draw(drawn) => self.drawn = drawn,
            GraphMessage::Map(map) => {
                self.map = map;
                self.trail.clear();
            }
            // The window does these, see `App::graph`.
            GraphMessage::Link(_) | GraphMessage::Copy(_) => {}
        }
        Task::none()
    }

    pub fn status_note(&self) -> String {
        if self.loading {
            return String::from("Loading");
        }
        if self.error.is_some() {
            return String::from("Failed");
        }
        let filter = |show| Filter {
            side: self.filter.side,
            show,
            ..Filter::default()
        };
        let count = |show| self.graph.listed(&filter(show), &self.today).own.len();
        let (all, gaps) = (count(Show::Standing), count(Show::Gaps));
        match gaps {
            0 => format!("{all} nodes"),
            gaps => format!("{all} nodes · {gaps} need work"),
        }
    }

    pub fn context(&self) -> String {
        String::from(self.filter.side.map_or("Chat and Code", side_name))
    }

    fn head(&self, id: u64) -> Element<'_, Message> {
        let sides = [
            (Some(Side::Chat), "Chat"),
            (Some(Side::Code), "Code"),
            (None, "Both"),
        ];
        let switch = row(sides.map(|(side, words)| {
            button(label(words).font(style::ui_medium()).style(style::inherit))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::segment(self.filter.side == side))
                .on_press(Message::Graph(id, GraphMessage::Side(side)))
                .into()
        }))
        .spacing(space::XXS);
        let shape = row([(true, "Map"), (false, "List")].map(|(map, words)| {
            button(label(words).font(style::ui_medium()).style(style::inherit))
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::segment(self.map == map))
                .on_press(Message::Graph(id, GraphMessage::Map(map)))
                .into()
        }))
        .spacing(space::XXS);
        let mut groups = vec![Pick::Every(EVERY_PROJECT)];
        groups.extend(
            self.graph
                .groups(self.filter.side)
                .into_iter()
                .map(Pick::One),
        );
        let mut kinds = vec![Pick::Every(EVERY_KIND)];
        kinds.extend(Kind::ALL.map(Pick::One));
        row![
            container(switch).padding(space::XXS).style(style::segments),
            container(shape).padding(space::XXS).style(style::segments),
            picker(Show::ALL.to_vec(), self.filter.show, move |show| {
                Message::Graph(id, GraphMessage::Show(show))
            }),
            picker(
                groups,
                Pick::of(self.filter.group.clone(), EVERY_PROJECT),
                move |group| Message::Graph(id, GraphMessage::Group(group))
            ),
            picker(kinds, Pick::of(self.filter.kind, EVERY_KIND), move |kind| {
                Message::Graph(id, GraphMessage::Kind(kind))
            }),
            button(label("Refresh").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::quiet)
                .on_press(Message::Graph(id, GraphMessage::Refresh)),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(space::S)
        .into()
    }

    /// One node in a list, its title cut to a line or whole. `away` is a
    /// node of the side not shown.
    fn line<'a>(
        &'a self,
        id: u64,
        node: &'a Node,
        away: bool,
        title: text::Wrapping,
    ) -> Element<'a, Message> {
        let chosen = self.open().is_some_and(|open| open.id == node.id);
        // A proposed node is a belief to check, so it never looks settled.
        let ink = match (away, node.status) {
            (false, Status::Confirmed) => style::ink,
            _ => style::muted,
        };
        let gaps = self.graph.gaps(node, &self.today);
        let gaps: Vec<&str> = gaps.into_iter().map(nodes::Gap::label).collect();
        let mut line = row![
            meta(node.kind.label())
                .width(KIND_WIDTH)
                .style(style::muted),
            label(node.title.as_str())
                .width(Length::Fill)
                .wrapping(title)
                .style(ink),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        if let Some((with, against)) = self.graph.weight(node)
            && with + against > 0
        {
            line = line.push(meta(format!("{with} for, {against} against")).style(style::muted));
        }
        if !gaps.is_empty() && !away {
            line = line.push(meta(gaps.join(" · ")).style(style::wait));
        }
        if away {
            line = line.push(meta(side_name(node.side())).style(style::accent));
        }
        line = line.push(meta(node.status.label()).style(match node.status {
            Status::Confirmed => style::ok,
            _ => style::muted,
        }));
        button(line)
            .width(Length::Fill)
            .padding(Padding::from([space::S, space::M]))
            .style(style::list_row(chosen))
            .on_press(Message::Graph(id, GraphMessage::Open(node.id.clone())))
            .into()
    }

    fn scene(&self, id: u64, side: Option<Side>) -> drawing::Scene<'_> {
        drawing::Scene {
            id,
            graph: &self.graph,
            open: self.trail.last().map(String::as_str),
            side,
            today: &self.today,
        }
    }

    /// The open node: what it says, where it came from and every link.
    fn card<'a>(&'a self, id: u64, node: &'a Node) -> Element<'a, Message> {
        let act = |words: &'a str, message| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::quiet)
                .on_press(Message::Graph(id, message))
        };
        let mut about = vec![
            node.kind.label(),
            node.status.label(),
            side_name(node.side()),
            node.group(),
        ];
        about.extend(node.sensitive.then_some("sensitive"));
        let mut top = row![
            meta(about.join(" · "))
                .width(Length::Fill)
                .style(style::muted)
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let drawing = drawing::around(self.scene(id, Some(node.side())), node);
        if drawing.is_some() {
            top = top.push(match self.drawn {
                true => act("List links", GraphMessage::Draw(false)),
                false => act("Draw links", GraphMessage::Draw(true)),
            });
        }
        if self.trail.len() > 1 {
            top = top.push(act("Back", GraphMessage::Back));
        }
        top = top.push(act("Close", GraphMessage::Close));
        let mut body = column![
            top,
            text(node.title.as_str())
                .size(size::HEADING)
                .font(style::ui_strong()),
        ]
        .spacing(space::M);
        // Where it came from goes before what an agent made of it.
        if let Some(source) = &node.source {
            let dated = match &node.source_date {
                Some(date) => format!("Source, {date}"),
                None => String::from("Source"),
            };
            body = body.push(meta(dated).style(style::muted));
            body = body.push(link(id, source));
        }
        if !node.text.trim().is_empty() {
            body = body.push(label(node.text.trim()));
        }
        for gap in self.graph.gaps(node, &self.today) {
            body = body.push(label(gap_advice(gap)).style(style::wait));
        }
        let drawing = drawing.filter(|_| self.drawn);
        let listed = match &drawing {
            Some(_) => &[],
            None => self.graph.near(&node.id),
        };
        if let Some(drawing) = drawing {
            body = body.push(drawing);
        }
        let mut heading = None;
        for near in listed {
            let words = near.relation.words(near.outward);
            if heading != Some(words) {
                heading = Some(words);
                body = body.push(meta(words).style(style::muted));
            }
            body = body.push(match self.graph.get(&near.id) {
                Some(other) => {
                    self.line(id, other, other.side() != node.side(), text::Wrapping::Word)
                }
                None => label(format!("{} (not in the list)", near.id))
                    .style(style::muted)
                    .into(),
            });
        }
        if !node.issues.is_empty() {
            body = body.push(meta("Issues").style(style::muted));
            body = body.push(label(node.issues.join(", ")));
        }
        if !node.prs.is_empty() {
            body = body.push(meta("Pull requests").style(style::muted));
            for pr in &node.prs {
                body = body.push(link(id, pr));
            }
        }
        if node.status == Status::Proposed {
            let command =
                |verb| format!("krang node {verb} {} --version {}", node.id, node.version);
            body = body.push(meta("Only you decide, in a terminal").style(style::muted));
            for (verb, copy) in [("confirm", "Copy confirm"), ("reject", "Copy reject")] {
                let command = command(verb);
                body = body.push(
                    row![
                        text(command.clone()).size(size::MONO).font(style::mono()),
                        act(copy, GraphMessage::Copy(command)),
                    ]
                    .spacing(space::M)
                    .align_y(Alignment::Center)
                    .wrap(),
                );
            }
        }
        container(body)
            .padding(Padding::from([space::L, space::XL]))
            .width(Length::Fill)
            .style(style::well(false))
            .into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let mut body = column![self.head(id)].spacing(space::XS);
        if let Some(error) = &self.error {
            body = body.push(
                container(label(format!("Krang did not answer: {error}")))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        }
        if let Some(node) = self.open() {
            body = body
                .push(Space::new().height(space::S))
                .push(self.card(id, node));
        }
        let listing = self.graph.listed(&self.filter, &self.today);
        if listing.own.is_empty() && self.error.is_none() && !self.loading {
            body = body.push(label(self.nothing()).style(style::muted));
        }
        if self.map && !listing.own.is_empty() {
            let mut all = listing.own.clone();
            all.extend(&listing.across);
            if self.open().is_some() {
                // The card has its own drawing, and closing it returns here.
                return self.scrolled(id, body);
            }
            if let Some(map) = drawing::map(self.scene(id, self.filter.side), &all) {
                body = body.push(Space::new().height(space::S)).push(map);
                return self.scrolled(id, body);
            }
            let many = format!(
                "{} nodes are too many to draw clearly. Pick a project or a kind to see the map.",
                all.len()
            );
            body = body.push(label(many).style(style::wait));
        }
        let mut group = None;
        for node in listing.own {
            if group != Some(node.group()) {
                group = Some(node.group());
                body = body.push(section(node.group()));
            }
            body = body.push(self.line(id, node, false, text::Wrapping::None));
        }
        if !listing.across.is_empty() {
            let other = match self.filter.side {
                Some(Side::Chat) => "Linked from Code",
                _ => "Linked from Chat",
            };
            body = body.push(section(other));
            for node in listing.across {
                body = body.push(self.line(id, node, true, text::Wrapping::None));
            }
        }
        if self.graph.nodes().len() >= nodes::LIMIT {
            let most = format!("Showing the newest {} nodes only.", nodes::LIMIT);
            body = body.push(label(most).style(style::muted));
        }
        self.scrolled(id, body)
    }

    fn scrolled<'a>(
        &self,
        id: u64,
        body: iced::widget::Column<'a, Message>,
    ) -> Element<'a, Message> {
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .id(Self::scroll_id(id))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    fn nothing(&self) -> &'static str {
        match (self.graph.nodes().is_empty(), self.filter.show) {
            (true, _) => {
                "No nodes yet. Ask an agent to propose one, or add one with krang node add."
            }
            (false, Show::Gaps) => "Nothing needs work here.",
            (false, _) => "No nodes match.",
        }
    }

    /// The name of the pane's scrolling area.
    pub fn scroll_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("graph-{id}"))
    }
}

/// What would close a gap.
fn gap_advice(gap: nodes::Gap) -> &'static str {
    match gap {
        nodes::Gap::Unanswered => "No claim or decision answers this yet.",
        nodes::Gap::Unsupported => "No evidence supports this yet.",
        nodes::Gap::Contested => "Some evidence opposes this.",
        nodes::Gap::Unreasoned => "This names no claim it rests on.",
        nodes::Gap::ReviewDue => "Its review date has passed. Read it as a question again.",
    }
}

fn section(words: &str) -> Element<'_, Message> {
    container(meta(words).style(style::muted))
        .padding(Padding::default().top(space::L))
        .into()
}

/// A link when it is a web address, and plain words when it is not.
fn link(id: u64, to: &str) -> Element<'_, Message> {
    match is_web(to) {
        true => button(label(to))
            .padding(space::NONE)
            .style(style::link)
            .on_press(Message::Graph(id, GraphMessage::Link(to.to_string())))
            .into(),
        false => label(to).into(),
    }
}

fn picker<'a, T: Clone + PartialEq + fmt::Display + 'a>(
    choices: Vec<T>,
    chosen: T,
    pick: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    pick_list(choices, Some(chosen), pick)
        .width(measure::PICKER)
        .text_size(size::LABEL)
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::picker)
        .menu_style(style::picker_menu)
        .into()
}

/// Asks `krang` for the nodes, off the window's thread.
fn load(id: u64) -> Task<Message> {
    Task::perform(
        async {
            let asked = tokio::task::spawn_blocking(|| nodes::fetch(&super::work::krang()?));
            asked.await.unwrap_or_else(|error| Err(error.to_string()))
        },
        move |result| Message::Graph(id, GraphMessage::Loaded(Arc::new(result))),
    )
}

impl App {
    /// A graph pane's message. A link goes to the browser only when it is
    /// a web address: an agent may have written it.
    pub(super) fn graph(&mut self, id: u64, message: GraphMessage) -> Task<Message> {
        match message {
            GraphMessage::Link(link) => {
                if is_web(&link) {
                    let _ = open::that_detached(link);
                }
                Task::none()
            }
            GraphMessage::Copy(words) => Task::batch([
                iced::clipboard::write(words),
                self.say(String::from("Copied")),
            ]),
            message => {
                let Some(Pane {
                    body: Body::Graph(pane),
                    ..
                }) = self.panes.get_mut(&id)
                else {
                    return Task::none();
                };
                let task = pane.update(id, message);
                self.save();
                task
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::app::{Options, Pinned};
    use crate::shell::layout::{GraphView, PaneKind};

    const PANE: u64 = 7;
    const CLAIM: &str = "The small model reads tide tables well enough.";
    const LAUNCH: &str = "Launch the tide app in spring.";

    /// The made-up nodes of `scripts/fake-krang`.
    fn made_up() -> Vec<Node> {
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/fake-krang");
        nodes::fetch(std::path::Path::new(fake)).unwrap_or_else(|error| panic!("{error}"))
    }

    fn pane(side: Option<Side>) -> GraphPane {
        GraphPane {
            filter: Filter {
                side,
                ..Filter::default()
            },
            graph: Graph::new(made_up()),
            error: None,
            loading: false,
            trail: Vec::new(),
            map: false,
            drawn: false,
            today: String::from("2026-03-02"),
        }
    }

    fn shows(pane: &GraphPane, words: &str) -> bool {
        simulator(pane.view(PANE)).find(words).is_ok()
    }

    /// Clicks the text that reads `words` and gives the pane what it sent.
    fn click(pane: &mut GraphPane, words: &str) {
        let mut ui = simulator(pane.view(PANE));
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        let sent: Vec<Message> = ui.into_messages().collect();
        for message in sent {
            if let Message::Graph(PANE, message) = message {
                let _ = pane.update(PANE, message);
            }
        }
    }

    #[test]
    fn each_side_shows_its_own_and_marks_what_crosses() {
        let mut pane = pane(Some(Side::Code));
        assert!(shows(&pane, CLAIM));
        assert!(shows(&pane, "Linked from Chat"));
        assert!(shows(&pane, LAUNCH));
        assert!(shows(&pane, "1 for, 1 against"));
        assert!(shows(&pane, "contested"));
        click(&mut pane, "Both");
        assert_eq!(pane.filter.side, None);
        assert!(shows(&pane, LAUNCH));
        assert!(!shows(&pane, "Linked from Chat"));
    }

    #[test]
    fn a_link_across_moves_the_pane_to_the_other_side_and_back() {
        let mut pane = pane(Some(Side::Code));
        click(&mut pane, CLAIM);
        assert!(shows(&pane, "Basis for"));
        let launch = made_up().into_iter().find(|node| node.title == LAUNCH);
        let launch = launch.unwrap_or_else(|| panic!("no launch decision"));
        let _ = pane.update(PANE, GraphMessage::Open(launch.id));
        assert_eq!(pane.filter.side, Some(Side::Chat));
        assert_eq!(pane.open().map(|node| node.title.as_str()), Some(LAUNCH));
        click(&mut pane, "Back");
        assert_eq!(pane.filter.side, Some(Side::Code));
        assert_eq!(pane.open().map(|node| node.title.as_str()), Some(CLAIM));
    }

    #[test]
    fn a_new_pane_opens_on_the_map_and_a_node_in_it_can_be_pressed() {
        let (mut pane, _unrun) = GraphPane::new(PANE, None);
        let _ = pane.update(PANE, GraphMessage::Loaded(Arc::new(Ok(made_up()))));
        for heading in crate::work::around::HEADINGS {
            assert!(shows(&pane, heading), "{heading}");
        }
        click(&mut pane, LAUNCH);
        assert_eq!(pane.open().map(|node| node.title.as_str()), Some(LAUNCH));
        assert!(!shows(&pane, "Claims and ideas"));
        click(&mut pane, "Close");
        assert!(shows(&pane, "Claims and ideas"));
        click(&mut pane, "List");
        assert!(!shows(&pane, "Claims and ideas"));
        assert!(shows(&pane, "tide-launch"));
    }

    #[test]
    fn too_many_nodes_to_draw_are_listed_and_the_pane_says_so() {
        let mut pane = pane(None);
        pane.map = true;
        let many: Vec<Node> = (0..60)
            .map(|at| Node {
                id: format!("n{at}"),
                ..made_up().remove(0)
            })
            .collect();
        let _ = pane.update(PANE, GraphMessage::Loaded(Arc::new(Ok(many))));
        assert!(shows(
            &pane,
            "60 nodes are too many to draw clearly. Pick a project or a kind to see the map."
        ));
    }

    #[test]
    fn a_drawn_node_opens_when_it_is_pressed() {
        let mut pane = pane(Some(Side::Code));
        click(&mut pane, CLAIM);
        click(&mut pane, "Draw links");
        assert!(pane.drawn);
        assert!(!shows(&pane, "Basis for"));
        click(&mut pane, "It misread 9 of 20 photographed tables.");
        let open = pane.open().map(|node| node.title.as_str());
        assert_eq!(open, Some("It misread 9 of 20 photographed tables."));
        click(&mut pane, "List links");
        assert!(shows(&pane, "Opposes"));
    }

    #[test]
    fn a_proposed_node_shows_the_commands_only_the_owner_runs() {
        let mut pane = pane(Some(Side::Code));
        click(&mut pane, CLAIM);
        let claim = pane.open().cloned().unwrap_or_else(|| panic!("no node"));
        for verb in ["confirm", "reject"] {
            let (id, version) = (&claim.id, claim.version);
            let command = format!("krang node {verb} {id} --version {version}");
            assert!(shows(&pane, &command), "{command}");
        }
    }

    #[test]
    fn an_empty_store_and_a_failed_read_each_say_so() {
        let mut pane = pane(None);
        let empty = GraphMessage::Loaded(Arc::new(Ok(Vec::new())));
        let _ = pane.update(PANE, empty);
        assert!(shows(&pane, pane.nothing()));
        let failed = GraphMessage::Loaded(Arc::new(Err(String::from("no work directory"))));
        let _ = pane.update(PANE, failed);
        assert!(shows(&pane, "Krang did not answer: no work directory"));
        assert!(!shows(&pane, pane.nothing()));
    }

    #[test]
    fn a_reload_keeps_the_open_node_only_while_it_exists() {
        let mut pane = pane(Some(Side::Code));
        click(&mut pane, CLAIM);
        let again = GraphMessage::Loaded(Arc::new(Ok(made_up())));
        let _ = pane.update(PANE, again);
        assert!(pane.open().is_some());
        let without: Vec<Node> = made_up()
            .into_iter()
            .filter(|node| node.title != CLAIM)
            .collect();
        let _ = pane.update(PANE, GraphMessage::Loaded(Arc::new(Ok(without))));
        assert!(pane.open().is_none());
    }

    #[test]
    fn the_window_keeps_the_side_and_never_tells_kd_what_a_node_says() {
        let dir = std::env::temp_dir().join(format!("krang-graph-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let (mut app, _unrun) = App::boot(Options {
            state_dir: Some(dir.clone()),
            fresh: true,
            ..Options::default()
        });
        let _ = app.update(Message::Pinned(Pinned::Graph));
        let id = app.focused_id().unwrap_or_else(|| panic!("no pane"));
        let loaded = GraphMessage::Loaded(Arc::new(Ok(made_up())));
        let _ = app.update(Message::Graph(id, loaded));
        let _ = app.update(Message::Graph(id, GraphMessage::Side(None)));
        for node in made_up() {
            let _ = app.update(Message::Graph(id, GraphMessage::Open(node.id)));
        }
        let told = serde_json::to_string(&app.panes_info()).unwrap_or_default();
        assert!(told.contains("graph"), "{told}");
        for node in made_up() {
            assert!(!told.contains(&node.title), "{told}");
        }
        let kept = app.pane_spec(id).map(|spec| spec.kind);
        let both = PaneKind::Graph {
            view: Some(GraphView::Both),
        };
        assert_eq!(kept, Some(both));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
