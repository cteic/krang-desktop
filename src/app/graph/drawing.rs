//! The drawing in a node's card: the node, what is at most two links away,
//! and the links between them. Each node is a button. Only the lines are
//! drawn on a canvas.

use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke};
use iced::widget::{button, canvas as drawn, column, container, pin, responsive, row, stack, text};
use iced::{Element, Length, Padding, Point, Rectangle, Renderer, Theme, Vector, mouse};

use crate::style::chart::{self, Series};
use crate::style::{self, size, space, tokens::tokens};
use crate::work::around::{self, Around, Spot};
use crate::work::nodes::{Graph, Node, Relation, Status};

use super::{GraphMessage, Message, label, meta, side_name};

const BOX_HEIGHT: f32 = 100.0;
const ROW_GAP: f32 = 12.0;
const COLUMN_GAP: f32 = 52.0;
const NARROWEST: f32 = 136.0;
const WIDEST: f32 = 240.0;
/// The bar at a box's left edge, in its project's colour.
const BAR: f32 = 3.0;
const LINE: f32 = 1.5;
const DASH: [f32; 2] = [5.0, 4.0];
/// The dot on a link that crosses sides.
const DOT: f32 = 4.0;
/// How many characters of a title fit in a box, by its width.
const CHARS_PER_POINT: f32 = 0.38;

/// Where the boxes are, for a pane this wide.
#[derive(Clone, Copy)]
struct Sizes {
    width: f32,
}

impl Sizes {
    fn of(drawing: &Around, room: f32) -> Self {
        let columns = drawing.columns.max(1) as f32;
        let width = (room - (columns - 1.0) * COLUMN_GAP) / columns;
        Self {
            width: width.clamp(NARROWEST, WIDEST),
        }
    }

    fn corner(self, spot: &Spot) -> Point {
        Point::new(
            spot.column as f32 * (self.width + COLUMN_GAP),
            spot.row * (BOX_HEIGHT + ROW_GAP),
        )
    }

    fn across(self, drawing: &Around) -> f32 {
        let columns = drawing.columns.max(1) as f32;
        columns * self.width + (columns - 1.0) * COLUMN_GAP
    }
}

fn height(drawing: &Around) -> f32 {
    let rows = drawing.rows.max(1) as f32;
    rows * BOX_HEIGHT + (rows - 1.0) * ROW_GAP
}

struct Curve {
    from: Point,
    to: Point,
    relation: Relation,
    crosses: bool,
}

struct Lines(Vec<Curve>);

impl canvas::Program<Message> for Lines {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let tokens = tokens(theme);
        let mut frame = Frame::new(renderer, bounds.size());
        for curve in &self.0 {
            let color = match curve.relation {
                Relation::Supports => tokens.ok,
                Relation::Opposes => tokens.bad,
                _ => tokens.muted,
            };
            let reach = Vector::new(COLUMN_GAP / 2.0, 0.0);
            let path = Path::new(|path| {
                path.move_to(curve.from);
                path.bezier_curve_to(curve.from + reach, curve.to - reach, curve.to);
            });
            // Dashed as well as red, so it does not rest on colour alone.
            let segments: &[f32] = match curve.relation {
                Relation::Opposes => &DASH,
                _ => &[],
            };
            let stroke = Stroke {
                line_dash: LineDash {
                    segments,
                    offset: 0,
                },
                ..Stroke::default().with_color(color).with_width(LINE)
            };
            frame.stroke(&path, stroke);
            if curve.crosses {
                let middle = Point::new(
                    f32::midpoint(curve.from.x, curve.to.x),
                    f32::midpoint(curve.from.y, curve.to.y),
                );
                frame.fill(&Path::circle(middle, DOT), tokens.accent);
            }
        }
        vec![frame.into_geometry()]
    }
}

fn curves(graph: &Graph, drawing: &Around, sizes: Sizes) -> Vec<Curve> {
    let side = |spot: &Spot| graph.get(&spot.id).map(Node::side);
    drawing
        .lines
        .iter()
        .map(|line| {
            let (left, right) = (&drawing.spots[line.left], &drawing.spots[line.right]);
            let middle = Vector::new(0.0, BOX_HEIGHT / 2.0);
            Curve {
                from: sizes.corner(left) + middle + Vector::new(sizes.width, 0.0),
                to: sizes.corner(right) + middle,
                relation: line.relation,
                crosses: side(left) != side(right),
            }
        })
        .collect()
}

/// One node as a button: its kind, its side when that is not the open
/// node's, its title and its project.
fn node_box<'a>(
    id: u64,
    node: &'a Node,
    open: &Node,
    groups: &[&str],
    width: f32,
) -> Element<'a, Message> {
    let slot = groups.iter().position(|group| *group == node.group());
    let series = slot.map_or(Series::Plain, Series::Group);
    let ink = match node.status {
        Status::Confirmed => style::ink,
        _ => style::muted,
    };
    let mut top = row![meta(node.kind.label()).style(style::muted)].spacing(space::S);
    if node.side() != open.side() {
        top = top.push(meta(side_name(node.side())).style(style::accent));
    }
    let fits = (width * CHARS_PER_POINT) as usize;
    let words = column![
        top,
        label(style::clip_end(&node.title, fits)).style(ink),
        text(node.group())
            .size(size::TAG)
            .wrapping(text::Wrapping::None)
            .style(style::muted),
    ]
    .spacing(space::XXS);
    button(
        row![
            chart::mark(series, BAR, Length::Fill, chart::End::All),
            container(words)
                .padding(Padding::from([space::S, space::M]))
                .clip(true)
        ]
        .height(Length::Fill),
    )
    .padding(space::NONE)
    .width(width)
    .height(BOX_HEIGHT)
    .style(style::graph_node(node.id == open.id))
    .on_press(Message::Graph(id, GraphMessage::Open(node.id.clone())))
    .into()
}

/// The drawing, or none when nothing is linked to the node.
pub fn view<'a>(id: u64, graph: &'a Graph, open: &'a Node) -> Option<Element<'a, Message>> {
    let drawing = around::around(graph, &open.id);
    if drawing.spots.len() < 2 {
        return None;
    }
    let tall = height(&drawing);
    let left_out = drawing.left_out;
    let crosses = drawing.lines.iter().any(|line| {
        let side = |at: usize| graph.get(&drawing.spots[at].id).map(Node::side);
        side(line.left) != side(line.right)
    });
    let opposes = drawing
        .lines
        .iter()
        .any(|line| line.relation == Relation::Opposes);
    let picture = responsive(move |room| {
        let sizes = Sizes::of(&drawing, room.width);
        let mut groups: Vec<&str> = drawing
            .spots
            .iter()
            .filter_map(|spot| graph.get(&spot.id))
            .map(Node::group)
            .collect();
        groups.sort_unstable();
        groups.dedup();
        let across = sizes.across(&drawing);
        let lines = drawn(Lines(curves(graph, &drawing, sizes)))
            .width(across)
            .height(tall);
        let mut layers = stack![lines].width(across).height(tall);
        for spot in &drawing.spots {
            if let Some(node) = graph.get(&spot.id) {
                let at = sizes.corner(spot);
                let node = node_box(id, node, open, &groups, sizes.width);
                layers = layers.push(pin(node).x(at.x).y(at.y));
            }
        }
        iced::widget::scrollable(layers)
            .direction(style::scroll_direction_across())
            .style(style::scrollbar)
            .into()
    })
    .height(tall + space::L);
    let mut key = vec!["Green supports."];
    key.extend(opposes.then_some("Dashed red opposes."));
    key.extend(crosses.then_some("A dot marks a link between Chat and Code."));
    let mut body = column![picture, meta(key.join(" ")).style(style::muted)].spacing(space::S);
    if left_out > 0 {
        let more = format!("{left_out} more are linked and not drawn. The list has every link.");
        body = body.push(label(more).style(style::wait));
    }
    Some(body.into())
}
