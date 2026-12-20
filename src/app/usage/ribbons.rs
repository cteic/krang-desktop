//! The flow diagram's drawing: nodes in columns, joined by ribbons as thick
//! as their tokens. Where the marks go comes from `cteic_charts`. This file
//! only paints them, and finds the one the pointer is on.
//!
//! Pointing at a node or a ribbon lights every route through it and writes
//! its count over the drawing. A click keeps it lit. A canvas is one
//! picture, so the same flows are a table under it, see `flow`.

use cteic_charts::Step;
use cteic_charts::sankey::{
    SankeyLayout, SankeyLayoutOptions, SankeyLink, SankeyMargin, SankeyNode, layout_sankey,
};
use cteic_charts::sankey_hit::sankey_mark_at;
use cteic_charts::sankey_marks::{
    SankeyLabel, SankeyLabelOptions, SankeyMark, SankeyTrace, fit_sankey_label,
    layout_sankey_labels, read_sankey_mark_with, trace_sankey_path,
};
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::text;
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, alignment, border, mouse};

use crate::style::chart::colour;
use crate::style::tokens::tokens;
use crate::style::{self, size};

use super::flow::{Flows, tokens as whole};
use super::plot::short;

pub const HEIGHT: f32 = 320.0;
/// Room over the drawing for the sentence about the mark pointed at.
const READOUT: f64 = 28.0;
const NARROW_WIDTH: f32 = 520.0;
/// Room at the right for the last column's labels, and how long a label
/// may be, in a wide drawing and in a narrow one.
const WIDE: (f64, usize) = (190.0, 28);
const NARROW: (f64, usize) = (120.0, 14);
/// Average width of one character of a label.
const CHARACTER_WIDTH: f64 = 7.0;
/// Space between a label and its count, and between a count and the next column.
const COUNT_GAP: f64 = 6.0;
const ROUND: f32 = 2.0;
const CHOSEN: f32 = 1.5;
const HINT: &str = "Point at a flow to read it. Click to keep it lit.";

/// How strongly a mark is drawn: with nothing pointed at, on the route
/// through what is pointed at, and off it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Strength {
    idle: f32,
    on: f32,
    off: f32,
}

const RIBBON: Strength = Strength {
    idle: 0.45,
    on: 0.75,
    off: 0.12,
};
const NODE: Strength = Strength {
    idle: 1.0,
    on: 1.0,
    off: 0.3,
};

impl Strength {
    fn of(self, on_route: bool, any_route: bool) -> f32 {
        match (any_route, on_route) {
            (false, _) => self.idle,
            (true, true) => self.on,
            (true, false) => self.off,
        }
    }
}

/// Where everything goes in a drawing `width` wide.
#[derive(Debug, Clone, PartialEq)]
struct Drawing {
    layout: SankeyLayout,
    labels: Vec<SankeyLabel>,
}

fn drawing(flows: &Flows, width: f32) -> Option<Drawing> {
    let (label_space, max_characters) = if width < NARROW_WIDTH { NARROW } else { WIDE };
    let mut options = SankeyLayoutOptions::new(f64::from(width), f64::from(HEIGHT));
    options.margin = SankeyMargin {
        top: READOUT,
        right: label_space,
        bottom: 8.0,
        left: 2.0,
    };
    let layout = layout_sankey(&flows.input, &options);
    if layout.nodes.is_empty() {
        return None;
    }
    let mut fit = SankeyLabelOptions::new(f64::from(HEIGHT));
    fit.max_characters = max_characters;
    let labels = layout_sankey_labels(&layout, &fit);
    let labels = fit_labels(labels, &layout, f64::from(width), max_characters);
    Some(Drawing { layout, labels })
}

/// Shorten each label to the room it has: up to the next column, or to the
/// edge of the drawing for the last one. The count takes its room first, so
/// it is never the part that is cut.
fn fit_labels(
    labels: Vec<SankeyLabel>,
    layout: &SankeyLayout,
    width: f64,
    max_characters: usize,
) -> Vec<SankeyLabel> {
    let fitted = |mut label: SankeyLabel| {
        let Some(node) = layout.nodes.iter().find(|node| node.id == label.node_id) else {
            return label;
        };
        let later = layout.nodes.iter().map(|other| other.x);
        let next = later.filter(|x| *x > node.x).min_by(f64::total_cmp);
        let end = next.map_or(width, |x| x - COUNT_GAP);
        let count = short(label.count).chars().count() as f64 * CHARACTER_WIDTH + COUNT_GAP;
        let budget = ((end - label.x - count) / CHARACTER_WIDTH).floor().max(1.0);
        let most = max_characters.min(budget as usize);
        label.text = fit_sankey_label(&node.label, most);
        label
    };
    labels.into_iter().map(fitted).collect()
}

fn mark_at(drawing: &Drawing, at: Point) -> Option<SankeyMark> {
    let at = cteic_charts::Point::new(f64::from(at.x), f64::from(at.y));
    sankey_mark_at(&drawing.layout, at)
}

/// The sentence for a mark, such as "opus to demo-api: 400 of 500 (80.0%)".
fn reading(layout: &SankeyLayout, mark: &SankeyMark) -> Option<String> {
    read_sankey_mark_with(layout, mark, &whole).map(|reading| reading.text)
}

fn outline(steps: &[Step]) -> Path {
    let at = |point: &cteic_charts::Point| Point::new(point.x as f32, point.y as f32);
    Path::new(|path| {
        for step in steps {
            match step {
                Step::MoveTo(to) => path.move_to(at(to)),
                Step::LineTo(to) => path.line_to(at(to)),
                Step::CubicTo { first, second, to } => {
                    path.bezier_curve_to(at(first), at(second), at(to));
                }
                Step::Close => path.close(),
            }
        }
    })
}

/// The flow diagram of a set of turns.
pub struct Ribbons<'a> {
    pub flows: &'a Flows,
}

struct Paint<'a> {
    frame: Frame,
    flows: &'a Flows,
    theme: &'a Theme,
    trace: SankeyTrace,
    chosen: Option<&'a SankeyMark>,
}

impl Paint<'_> {
    fn fill_of(&self, node_id: &str, strength: f32) -> Color {
        Color {
            a: strength,
            ..colour(self.theme, self.flows.series(node_id))
        }
    }

    fn any_route(&self) -> bool {
        !(self.trace.node_ids.is_empty() && self.trace.link_ids.is_empty())
    }

    fn ribbon(&mut self, link: &SankeyLink) {
        let on_route = self.trace.link_ids.contains(&link.id);
        let fill = self.fill_of(&link.source, RIBBON.of(on_route, self.any_route()));
        let shape = outline(&link.path);
        self.frame.fill(&shape, fill);
        let is_chosen = self.chosen == Some(&SankeyMark::Link(link.id.clone()));
        let edge = if is_chosen {
            Stroke::default()
                .with_color(tokens(self.theme).ink)
                .with_width(CHOSEN)
        } else {
            // A hairline keeps a ribbon thinner than a pixel on the screen.
            Stroke::default().with_color(fill).with_width(0.5)
        };
        self.frame.stroke(&shape, edge);
    }

    fn node(&mut self, node: &SankeyNode) {
        let on_route = self.trace.node_ids.contains(&node.id);
        let fill = self.fill_of(&node.id, NODE.of(on_route, self.any_route()));
        let size = Size::new(node.width as f32, (node.height as f32).max(1.0));
        let corner = Point::new(node.x as f32, node.y as f32);
        let radius = ROUND.min(size.height / 2.0);
        let shape = Path::rounded_rectangle(corner, size, border::radius(radius));
        self.frame.fill(&shape, fill);
        if self.chosen == Some(&SankeyMark::Node(node.id.clone())) {
            let edge = Stroke::default()
                .with_color(tokens(self.theme).ink)
                .with_width(CHOSEN);
            self.frame.stroke(&shape, edge);
        }
    }

    fn words(&mut self, content: String, position: Point, color: Color) {
        self.frame.fill_text(Text {
            content,
            position,
            color,
            size: size::META.into(),
            font: style::ui(),
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            ..Text::default()
        });
    }
}

/// The mark that stays lit after a click.
#[derive(Debug, Default)]
pub struct Kept {
    over: Option<SankeyMark>,
    chosen: Option<SankeyMark>,
}

impl<Message> canvas::Program<Message> for Ribbons<'_> {
    type State = Kept;

    fn update(
        &self,
        kept: &mut Kept,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        let drawing = drawing(self.flows, bounds.width)?;
        let over = cursor
            .position_in(bounds)
            .and_then(|at| mark_at(&drawing, at));
        let pressed = matches!(event, mouse::Event::ButtonPressed(mouse::Button::Left));
        if pressed && cursor.is_over(bounds) {
            // A click on the chosen mark, or on nothing, lets it go.
            kept.chosen = over
                .clone()
                .filter(|mark| kept.chosen.as_ref() != Some(mark));
            kept.over = over;
            return Some(canvas::Action::request_redraw().and_capture());
        }
        if over == kept.over {
            return None;
        }
        kept.over = over;
        Some(canvas::Action::request_redraw())
    }

    fn draw(
        &self,
        kept: &Kept,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let frame = Frame::new(renderer, bounds.size());
        let Some(drawing) = drawing(self.flows, bounds.width) else {
            return vec![frame.into_geometry()];
        };
        let layout = &drawing.layout;
        let over = cursor
            .position_in(bounds)
            .and_then(|at| mark_at(&drawing, at));
        let shown = over.as_ref().or(kept.chosen.as_ref());
        let mut paint = Paint {
            frame,
            flows: self.flows,
            theme,
            trace: trace_sankey_path(layout, shown),
            chosen: kept.chosen.as_ref(),
        };
        for link in &layout.links {
            paint.ribbon(link);
        }
        for node in &layout.nodes {
            paint.node(node);
        }
        let tokens = tokens(theme);
        for label in &drawing.labels {
            let words = format!("{} {}", label.text, short(label.count));
            let at = Point::new(label.x as f32, label.y as f32);
            paint.words(words, at, tokens.ink);
        }
        let said = shown.and_then(|mark| reading(layout, mark));
        let said = said.unwrap_or_else(|| String::from(HINT));
        let at = Point::new(2.0, READOUT as f32 / 2.0 - 2.0);
        paint.words(said, at, tokens.muted);
        vec![paint.frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _kept: &Kept,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let over = cursor.position_in(bounds).and_then(|at| {
            let drawing = drawing(self.flows, bounds.width)?;
            mark_at(&drawing, at)
        });
        if over.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::flow::tests::{made, turns};
    use super::*;

    fn node<'a>(drawing: &'a Drawing, label: &str) -> &'a SankeyNode {
        let found = drawing.layout.nodes.iter().find(|node| node.label == label);
        found.unwrap_or_else(|| panic!("no node {label}"))
    }

    fn middle(node: &SankeyNode) -> Point {
        let (x, y) = (node.x + node.width / 2.0, node.y + node.height / 2.0);
        Point::new(x as f32, y as f32)
    }

    #[test]
    fn the_drawing_leaves_room_for_the_sentence_and_the_labels() {
        let flows = made(&turns());
        let wide = drawing(&flows, 900.0).expect("flows to draw");
        assert_eq!(wide.layout.nodes.len(), 7);
        assert_eq!(wide.labels.len(), 7);
        for node in &wide.layout.nodes {
            assert!(node.y >= READOUT, "{} is under the sentence", node.label);
            assert!(node.y + node.height <= f64::from(HEIGHT));
            assert!(node.x + node.width <= 900.0 - WIDE.0 + 0.01);
        }
        // The agents are at the left edge and the projects where the labels start.
        assert_eq!(node(&wide, "Claude Code").x, 2.0);
        let narrow = drawing(&flows, 400.0).expect("flows to draw");
        assert!(node(&narrow, "demo-api").x + 12.0 <= 400.0 - NARROW.0 + 0.01);
        let long = narrow.labels.iter().map(|label| label.text.chars().count());
        assert!(long.max() <= Some(NARROW.1));
        assert_eq!(drawing(&flows, 900.0), Some(wide));
        assert!(drawing(&Flows::default(), 900.0).is_none());
    }

    #[test]
    fn a_label_ends_before_the_next_column_and_keeps_its_count() {
        let flows = made(&turns());
        for width in [900.0, 520.0, 400.0, 260.0] {
            let drawing = drawing(&flows, width).expect("flows to draw");
            for label in &drawing.labels {
                let node = &drawing.layout.nodes[..];
                let own = node.iter().find(|node| node.id == label.node_id);
                let own = own.expect("a label has a node");
                let later = node.iter().map(|node| node.x).filter(|x| *x > own.x);
                let end = later.min_by(f64::total_cmp).unwrap_or(f64::from(width));
                let count = short(label.count).chars().count() as f64 * CHARACTER_WIDTH;
                let long = label.text.chars().count();
                let ends = label.x + long as f64 * CHARACTER_WIDTH + COUNT_GAP + count;
                // One character is always kept, however little room there is.
                assert!(ends <= end || long == 1, "{} at {width}", label.text);
                assert!(!label.text.is_empty());
            }
        }
        // With room to spare a label is whole.
        let wide = drawing(&flows, 1600.0).expect("flows to draw");
        let whole = |name: &str| wide.labels.iter().any(|label| label.text == name);
        assert!(whole("Claude Code") && whole("demo-api"));
    }

    #[test]
    fn the_pointer_finds_a_node_a_ribbon_and_nothing() {
        let flows = made(&turns());
        let drawing = drawing(&flows, 900.0).expect("flows to draw");
        let codex = node(&drawing, "Codex");
        let found = mark_at(&drawing, middle(codex));
        assert_eq!(found, Some(SankeyMark::Node(codex.id.clone())));
        assert_eq!(
            reading(&drawing.layout, &found.expect("a mark")).as_deref(),
            Some("Codex: 300 of 1,000 (30.0%)")
        );
        // Just right of the node, on the one ribbon that leaves it.
        let leaving = Point::new((codex.x + codex.width + 1.0) as f32, middle(codex).y);
        let ribbon = mark_at(&drawing, leaving).expect("a ribbon");
        assert!(matches!(ribbon, SankeyMark::Link(_)));
        assert_eq!(
            reading(&drawing.layout, &ribbon).as_deref(),
            Some("Codex to gpt: 300 of 300 (100.0%)")
        );
        assert_eq!(mark_at(&drawing, Point::new(450.0, 5.0)), None);
        assert_eq!(mark_at(&drawing, Point::new(880.0, 160.0)), None);
    }

    const BOUNDS: Rectangle = Rectangle {
        x: 40.0,
        y: 100.0,
        width: 900.0,
        height: HEIGHT,
    };

    /// Sends one mouse event with the pointer at `at`, a place in the
    /// drawing. Says whether the canvas asked to be drawn again.
    fn send(flows: &Flows, kept: &mut Kept, event: mouse::Event, at: Point) -> bool {
        let cursor = mouse::Cursor::Available(Point::new(at.x + BOUNDS.x, at.y + BOUNDS.y));
        let program = Ribbons { flows };
        let event = Event::Mouse(event);
        let action: Option<canvas::Action<()>> =
            canvas::Program::update(&program, kept, &event, BOUNDS, cursor);
        action.is_some()
    }

    #[test]
    fn moving_the_pointer_and_clicking_keep_and_let_go_of_a_mark() {
        let flows = made(&turns());
        let drawing = drawing(&flows, BOUNDS.width).expect("flows to draw");
        let codex = node(&drawing, "Codex");
        let (on, off) = (middle(codex), Point::new(450.0, 5.0));
        let mark = Some(SankeyMark::Node(codex.id.clone()));
        let moved = mouse::Event::CursorMoved { position: on };
        let pressed = mouse::Event::ButtonPressed(mouse::Button::Left);
        let mut kept = Kept::default();

        // Moving onto a node redraws once, and moving within it does not.
        assert!(send(&flows, &mut kept, moved, on));
        assert_eq!((&kept.over, &kept.chosen), (&mark, &None));
        assert!(!send(&flows, &mut kept, moved, on));
        // A click keeps it, and it stays kept when the pointer leaves.
        assert!(send(&flows, &mut kept, pressed, on));
        assert_eq!(kept.chosen, mark);
        assert!(send(&flows, &mut kept, moved, off));
        assert_eq!((&kept.over, &kept.chosen), (&None, &mark));
        // A second click on it lets it go, and so does a click on nothing.
        assert!(send(&flows, &mut kept, pressed, on));
        assert_eq!(kept.chosen, None);
        assert!(send(&flows, &mut kept, pressed, on));
        assert!(send(&flows, &mut kept, pressed, off));
        assert_eq!(kept.chosen, None);

        // A click outside the canvas changes nothing.
        assert!(send(&flows, &mut kept, pressed, on));
        let outside = Point::new(-20.0, -50.0);
        assert!(send(&flows, &mut kept, pressed, outside));
        assert_eq!(kept.chosen, mark);
        // The pointer is a hand over a mark and an arrow elsewhere.
        let program = Ribbons { flows: &flows };
        let hand = |at: Point| {
            let cursor = mouse::Cursor::Available(Point::new(at.x + BOUNDS.x, at.y + BOUNDS.y));
            canvas::Program::<()>::mouse_interaction(&program, &kept, BOUNDS, cursor)
        };
        assert_eq!(hand(on), mouse::Interaction::Pointer);
        assert_eq!(hand(off), mouse::Interaction::default());
    }

    #[test]
    fn pointing_at_an_agent_lights_only_its_own_routes() {
        let flows = made(&turns());
        let drawing = drawing(&flows, 900.0).expect("flows to draw");
        let codex = SankeyMark::Node(node(&drawing, "Codex").id.clone());
        let trace = trace_sankey_path(&drawing.layout, Some(&codex));
        let lit = |label: &str| trace.node_ids.contains(&node(&drawing, label).id);
        assert!(lit("Codex") && lit("gpt") && lit("tide-times"));
        assert!(!lit("Claude Code") && !lit("opus") && !lit("demo-api"));
        assert_eq!(trace.link_ids.len(), 2);

        assert_eq!(RIBBON.of(false, false), 0.45);
        assert_eq!(RIBBON.of(true, true), 0.75);
        assert_eq!(RIBBON.of(false, true), 0.12);
        assert_eq!(NODE.of(false, true), 0.3);
    }
}
