//! The graph drawn: the map of every node listed, and in a node's card what
//! is at most two links away. Each node is a button. Only the lines are
//! drawn on a canvas.

use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke};
use iced::widget::{button, canvas as drawn, column, container, pin, responsive, row, stack, text};
use iced::{Element, Length, Padding, Point, Rectangle, Renderer, Theme, Vector, mouse};

use crate::shell::prefs::Side;
use crate::style::chart::{self, Series};
use crate::style::{self, size, space, tokens::tokens};
use crate::work::around::{self, Around, Spot};
use crate::work::nodes::{Graph, Node, Relation, Status};

use super::{GraphMessage, Message, label, meta, side_name};

const BOX_HEIGHT: f32 = 100.0;
const ROW_GAP: f32 = 16.0;
/// How far apart the lines that share a gap between two boxes are.
const LANE: f32 = 4.0;
const COLUMN_GAP: f32 = 52.0;
/// The line of column headings over a map.
const HEAD: f32 = 24.0;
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
            ROW_GAP + spot.row * (BOX_HEIGHT + ROW_GAP),
        )
    }

    fn across(self, drawing: &Around) -> f32 {
        // One column leaves room at its right for a link within it.
        let gaps = drawing.columns.saturating_sub(1).max(1) as f32;
        drawing.columns.max(1) as f32 * self.width + gaps * COLUMN_GAP
    }
}

fn height(drawing: &Around) -> f32 {
    let rows = drawing.rows.max(1) as f32;
    // A gap above and below leaves room for a line to pass the end boxes.
    rows * BOX_HEIGHT + (rows + 1.0) * ROW_GAP
}

struct Curve {
    from: Point,
    /// The columns passed between the ends, each straight across from the
    /// first point to the second.
    past: Vec<(Point, Point)>,
    to: Point,
    /// How far the line reaches out of `from`, and into `to`.
    reach: (f32, f32),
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
            let out = Vector::new(curve.reach.0, 0.0);
            let into = Vector::new(curve.reach.1, 0.0);
            let path = Path::new(|path| {
                path.move_to(curve.from);
                let mut at = curve.from;
                for (start, end) in &curve.past {
                    path.bezier_curve_to(at + out, *start - into, *start);
                    path.line_to(*end);
                    at = *end;
                }
                path.bezier_curve_to(at + out, curve.to - into, curve.to);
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
                // Halfway along the first bend, which is in a gap.
                let next = curve.past.first().map_or(curve.to, |(start, _)| *start);
                let bulge = (curve.reach.0 - curve.reach.1) * 0.375;
                let middle = Point::new(
                    f32::midpoint(curve.from.x, next.x) + bulge,
                    f32::midpoint(curve.from.y, next.y),
                );
                frame.fill(&Path::circle(middle, DOT), tokens.accent);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// The height nearest to `wanted` at which a line passes every box of a
/// column, and keeps clear of the lines already passing there.
fn lane(wanted: f32, tops: &[f32], taken: &[f32], tall: f32) -> f32 {
    let beside = tops.iter().flat_map(|top| {
        [1.0, 2.0, 3.0]
            .into_iter()
            .flat_map(move |lane| [top - lane * LANE, top + BOX_HEIGHT + lane * LANE])
    });
    let clear = |at: f32| {
        let inside = |top: &f32| at > top - LANE + 0.5 && at < top + BOX_HEIGHT + LANE - 0.5;
        (0.0..=tall).contains(&at) && !tops.iter().any(inside)
    };
    let free = |at: f32| taken.iter().all(|other| (other - at).abs() > LANE - 0.5);
    let mut open: Vec<f32> = std::iter::once(wanted)
        .chain(beside)
        .filter(|at| clear(*at))
        .collect();
    open.sort_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()));
    let first = open.first().copied();
    open.into_iter()
        .find(|at| free(*at))
        .or(first)
        .unwrap_or(wanted)
}

/// The lines, led round every box they do not link. A line that ran behind
/// one would read as two links that nobody made.
fn curves(graph: &Graph, drawing: &Around, sizes: Sizes) -> Vec<Curve> {
    let side = |spot: &Spot| graph.get(&spot.id).map(Node::side);
    let tall = height(drawing);
    let mut tops = vec![Vec::new(); drawing.columns];
    for spot in &drawing.spots {
        tops[spot.column].push(sizes.corner(spot).y);
    }
    let mut taken = vec![Vec::new(); drawing.columns];
    let half = COLUMN_GAP / 2.0;
    let middle = Vector::new(0.0, BOX_HEIGHT / 2.0);
    let wide = Vector::new(sizes.width, 0.0);
    drawing
        .lines
        .iter()
        .map(|line| {
            let (left, right) = (&drawing.spots[line.left], &drawing.spots[line.right]);
            let (from, to) = (sizes.corner(left) + middle, sizes.corner(right) + middle);
            let mut curve = Curve {
                from: from + wide,
                past: Vec::new(),
                to,
                reach: (half, half),
                relation: line.relation,
                crosses: side(left) != side(right),
            };
            if left.column == right.column {
                // Out of one box and back into the other, on the same side.
                if left.column > 0 {
                    curve.from = from;
                    curve.reach = (-half, half);
                } else {
                    curve.to = to + wide;
                    curve.reach = (half, -half);
                }
                return curve;
            }
            let mut at = from.y;
            for column in left.column + 1..right.column {
                let steps = (right.column - column + 1) as f32;
                at = lane(
                    at + (to.y - at) / steps,
                    &tops[column],
                    &taken[column],
                    tall,
                );
                taken[column].push(at);
                let start = Point::new(column as f32 * (sizes.width + COLUMN_GAP), at);
                curve.past.push((start, start + wide));
            }
            curve
        })
        .collect()
}

/// What every box in a drawing needs to know.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub id: u64,
    pub graph: &'a Graph,
    /// The node whose card is open.
    pub open: Option<&'a str>,
    /// The side a box does not name. None names the side of each.
    pub side: Option<Side>,
    pub today: &'a str,
}

/// One node as a button: its kind, its side when that is not the side on
/// show, what it lacks, its title and its project.
fn node_box<'a>(
    scene: Scene<'a>,
    node: &'a Node,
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
    if scene.side != Some(node.side()) {
        top = top.push(meta(side_name(node.side())).style(style::accent));
    }
    if let Some(gap) = scene.graph.gaps(node, scene.today).first() {
        let gap = meta(gap.label()).wrapping(text::Wrapping::None);
        top = top.push(gap.style(style::wait));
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
    .style(style::graph_node(scene.open == Some(node.id.as_str())))
    .on_press(Message::Graph(
        scene.id,
        GraphMessage::Open(node.id.clone()),
    ))
    .into()
}

/// The boxes over their lines, under a heading for each column if there
/// are any, and what the lines mean.
fn picture<'a>(
    scene: Scene<'a>,
    drawing: Around,
    headings: Vec<&'static str>,
) -> Element<'a, Message> {
    let graph = scene.graph;
    let tall = height(&drawing);
    let crosses = drawing.lines.iter().any(|line| {
        let side = |at: usize| graph.get(&drawing.spots[at].id).map(Node::side);
        side(line.left) != side(line.right)
    });
    let has = |relation| drawing.lines.iter().any(|line| line.relation == relation);
    let mut key = Vec::new();
    key.extend(has(Relation::Supports).then_some("Green supports."));
    key.extend(has(Relation::Opposes).then_some("Dashed red opposes."));
    key.extend(crosses.then_some("A dot marks a link between Chat and Code."));
    let head = match headings.is_empty() {
        true => 0.0,
        false => HEAD,
    };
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
                let node = node_box(scene, node, &groups, sizes.width);
                layers = layers.push(pin(node).x(at.x).y(at.y));
            }
        }
        let names = headings
            .iter()
            .map(|words| meta(*words).width(sizes.width).style(style::muted).into());
        let mut body = column![];
        if !headings.is_empty() {
            body = body.push(row(names).spacing(COLUMN_GAP).height(HEAD));
        }
        iced::widget::scrollable(body.push(layers))
            .direction(style::scroll_direction_across())
            .style(style::scrollbar)
            .into()
    })
    .height(tall + head + space::L);
    column![picture, meta(key.join(" ")).style(style::muted)]
        .spacing(space::S)
        .into()
}

/// What is around the open node, or none when nothing is linked to it.
pub fn around<'a>(scene: Scene<'a>, open: &Node) -> Option<Element<'a, Message>> {
    let drawing = around::around(scene.graph, &open.id);
    if drawing.spots.len() < 2 {
        return None;
    }
    let left_out = drawing.left_out;
    let mut body = column![picture(scene, drawing, Vec::new())].spacing(space::S);
    if left_out > 0 {
        let more = format!("{left_out} more are linked and not drawn. The list has every link.");
        body = body.push(label(more).style(style::wait));
    }
    Some(body.into())
}

/// Every node given, or none when they are too many to read.
pub fn map<'a>(scene: Scene<'a>, nodes: &[&Node]) -> Option<Element<'a, Message>> {
    let map = around::map(scene.graph, nodes)?;
    Some(picture(scene, map.drawing, map.headings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::nodes::parse;

    fn laid(json: &str) -> (Graph, Around) {
        let graph = Graph::new(parse(json).unwrap_or_else(|error| panic!("{error}")));
        let nodes: Vec<&Node> = graph.nodes().iter().collect();
        let map = around::map(&graph, &nodes).unwrap_or_else(|| panic!("too many"));
        let drawing = map.drawing;
        (graph, drawing)
    }

    const PASSING: &str = r#"[
        {"id":"q1","kind":"question","domain":"engineering"},
        {"id":"q2","kind":"question","domain":"engineering"},
        {"id":"c1","kind":"claim","domain":"engineering","addresses":["q1","q2"]},
        {"id":"c2","kind":"claim","domain":"engineering","addresses":["q1"]},
        {"id":"e","kind":"evidence","domain":"engineering","supports":["c1"],"addresses":["q2"]},
        {"id":"d","kind":"decision","domain":"business","because":["c1","c2"]}]"#;

    #[test]
    fn a_line_never_runs_behind_a_box_it_does_not_link() {
        let (graph, drawing) = laid(PASSING);
        let sizes = Sizes::of(&drawing, 1000.0);
        let curves = curves(&graph, &drawing, sizes);
        assert!(curves.iter().any(|curve| curve.past.len() == 2));
        let mut lanes: Vec<(f32, f32)> = Vec::new();
        for (start, _) in curves.iter().flat_map(|curve| &curve.past) {
            assert!((0.0..=height(&drawing)).contains(&start.y));
            for spot in &drawing.spots {
                let corner = sizes.corner(spot);
                let beside = (corner.x - start.x).abs() > 1.0;
                let clear = start.y < corner.y || start.y > corner.y + BOX_HEIGHT;
                assert!(beside || clear, "a line runs behind {}", spot.id);
            }
            for (x, y) in &lanes {
                let apart = (x - start.x).abs() > 1.0 || (y - start.y).abs() > 2.0;
                assert!(apart, "two lines share a lane");
            }
            lanes.push((start.x, start.y));
        }
    }

    #[test]
    fn a_link_within_a_column_goes_round_the_outside() {
        let (graph, drawing) = laid(
            r#"[{"id":"c1","kind":"claim","domain":"x","opposes":["c2"]},
                {"id":"c2","kind":"claim","domain":"x"}]"#,
        );
        let sizes = Sizes::of(&drawing, 1000.0);
        for curve in curves(&graph, &drawing, sizes) {
            assert_eq!([curve.from.x, curve.to.x], [sizes.width, sizes.width]);
            assert!(curve.from.x + curve.reach.0 <= sizes.across(&drawing));
        }
    }
}
