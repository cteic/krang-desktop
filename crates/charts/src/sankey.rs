//! A flow diagram: nodes in columns, joined by ribbons whose thickness is in
//! proportion to their value.

use std::collections::HashMap;
use std::fmt::Write;

use crate::number::round2;
use crate::path::{Point, Step, to_svg};

/// One box in a flow diagram. Nodes with the same `column` stack in the
/// order given.
#[derive(Debug, Clone, PartialEq)]
pub struct SankeyNodeInput {
    /// Unique within the diagram.
    pub id: String,
    pub label: String,
    /// Columns run left to right in ascending order. Gaps are closed up.
    pub column: i64,
    /// Carried through to the layout untouched, for the drawing to read.
    pub color: Option<String>,
}

impl SankeyNodeInput {
    pub fn new(id: impl Into<String>, label: impl Into<String>, column: i64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            column,
            color: None,
        }
    }
}

/// A flow of `value` from one node to a node in a later column.
#[derive(Debug, Clone, PartialEq)]
pub struct SankeyLinkInput {
    pub source: String,
    pub target: String,
    pub value: f64,
}

impl SankeyLinkInput {
    pub fn new(source: impl Into<String>, target: impl Into<String>, value: f64) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
            value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SankeyInput {
    pub nodes: Vec<SankeyNodeInput>,
    pub links: Vec<SankeyLinkInput>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SankeyMargin {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

pub const DEFAULT_NODE_WIDTH: f64 = 12.0;
pub const DEFAULT_NODE_GAP: f64 = 16.0;
pub const DEFAULT_MARGIN: SankeyMargin = SankeyMargin {
    top: 8.0,
    right: 8.0,
    bottom: 8.0,
    left: 8.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SankeyLayoutOptions {
    pub width: f64,
    pub height: f64,
    /// Width of a node's bar.
    pub node_width: f64,
    /// Vertical space between two nodes in a column.
    pub node_gap: f64,
    pub margin: SankeyMargin,
}

impl SankeyLayoutOptions {
    pub const fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            node_width: DEFAULT_NODE_WIDTH,
            node_gap: DEFAULT_NODE_GAP,
            margin: DEFAULT_MARGIN,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SankeyNode {
    pub id: String,
    pub label: String,
    /// Position of the node's column, counted from zero.
    pub column: usize,
    pub color: Option<String>,
    /// The larger of what flows in and what flows out.
    pub value: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SankeyLink {
    /// `source` and `target` joined, unique within the diagram.
    pub id: String,
    pub source: String,
    pub target: String,
    pub value: f64,
    /// Height of the ribbon, in the same scale as every node.
    pub thickness: f64,
    /// Top edge of the ribbon where it leaves its source.
    pub source_y: f64,
    /// Top edge of the ribbon where it meets its target.
    pub target_y: f64,
    /// The closed outline of the ribbon.
    pub path: Vec<Step>,
}

impl SankeyLink {
    /// The ribbon's outline as SVG path text.
    pub fn path_svg(&self) -> String {
        to_svg(&self.path)
    }
}

/// Nothing to draw is the default: no nodes, no links, a scale of zero.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SankeyLayout {
    pub nodes: Vec<SankeyNode>,
    pub links: Vec<SankeyLink>,
    /// Pixels per unit of value, the same for every node and ribbon.
    pub scale: f64,
    /// What flows out of the first column.
    pub total: f64,
}

/// The most of the height that gaps between nodes may take.
const MOST_HEIGHT_FOR_GAPS: f64 = 0.5;

#[derive(Clone, Copy)]
struct Frame {
    left: f64,
    top: f64,
    inner_width: f64,
    inner_height: f64,
    node_width: f64,
    node_gap: f64,
}

/// Text with every byte but letters, digits and `-_.!~*'()` written as
/// `%XX`, as JavaScript's `encodeURIComponent` writes it.
fn percent_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The id of the link between two nodes. Each node id is percent-encoded,
/// so an id that holds `->` cannot be mistaken for the join: `a->b` to `c`
/// and `a` to `b->c` get different ids. A plain id such as `gas` is
/// unchanged.
pub fn sankey_link_id(source: &str, target: &str) -> String {
    format!("{}->{}", percent_encoded(source), percent_encoded(target))
}

fn create_frame(options: &SankeyLayoutOptions) -> Frame {
    let margin = options.margin;
    Frame {
        left: margin.left,
        top: margin.top,
        inner_width: (options.width - margin.left - margin.right).max(0.0),
        inner_height: (options.height - margin.top - margin.bottom).max(0.0),
        node_width: options.node_width,
        node_gap: options.node_gap,
    }
}

/// Links that can be drawn: a positive, finite value between two known
/// nodes, running from an earlier column to a later one. Two links between
/// the same pair of nodes are added together. The order given is kept.
fn usable_links(input: &SankeyInput) -> Vec<SankeyLinkInput> {
    let columns: HashMap<&str, i64> = input
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.column))
        .collect();
    let mut merged: Vec<SankeyLinkInput> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for link in &input.links {
        let from = columns.get(link.source.as_str());
        let to = columns.get(link.target.as_str());
        let is_forward = matches!((from, to), (Some(from), Some(to)) if from < to);
        if !is_forward || !link.value.is_finite() || link.value <= 0.0 {
            continue;
        }
        let id = sankey_link_id(&link.source, &link.target);
        match place.get(&id) {
            Some(at) => merged[*at].value += link.value,
            None => {
                place.insert(id, merged.len());
                merged.push(link.clone());
            }
        }
    }
    merged
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Source,
    Target,
}

impl End {
    fn of(self, link: &SankeyLinkInput) -> &str {
        match self {
            End::Source => &link.source,
            End::Target => &link.target,
        }
    }

    fn far(self) -> Self {
        match self {
            End::Source => End::Target,
            End::Target => End::Source,
        }
    }
}

fn sum_by(links: &[SankeyLinkInput], end: End) -> HashMap<&str, f64> {
    let mut sums = HashMap::new();
    for link in links {
        *sums.entry(end.of(link)).or_insert(0.0) += link.value;
    }
    sums
}

struct SizedNode<'a> {
    input: &'a SankeyNodeInput,
    column: usize,
    value: f64,
}

/// Nodes that carry flow, grouped by column, with the column numbers closed
/// up to 0, 1, 2.
fn size_nodes<'a>(input: &'a SankeyInput, links: &[SankeyLinkInput]) -> Vec<Vec<SizedNode<'a>>> {
    let flow_out = sum_by(links, End::Source);
    let flow_in = sum_by(links, End::Target);
    let flow = |sums: &HashMap<&str, f64>, id: &str| sums.get(id).copied().unwrap_or(0.0);
    let value_of = |node: &SankeyNodeInput| flow(&flow_out, &node.id).max(flow(&flow_in, &node.id));
    let with_flow: Vec<(&SankeyNodeInput, f64)> = input
        .nodes
        .iter()
        .map(|node| (node, value_of(node)))
        .filter(|(_, value)| *value > 0.0)
        .collect();
    let mut columns: Vec<i64> = with_flow.iter().map(|(node, _)| node.column).collect();
    columns.sort_unstable();
    columns.dedup();
    let mut groups: Vec<Vec<SizedNode<'a>>> = columns.iter().map(|_| Vec::new()).collect();
    for (node, value) in with_flow {
        if let Ok(column) = columns.binary_search(&node.column) {
            groups[column].push(SizedNode {
                input: node,
                column,
                value,
            });
        }
    }
    groups
}

/// The frame with a gap that fits. A column with many nodes would spend the
/// whole height on gaps, so the gap shrinks until gaps take half the height
/// at most.
fn fit_gap(groups: &[Vec<SizedNode<'_>>], frame: Frame) -> Frame {
    let most = groups.iter().map(Vec::len).max().unwrap_or(0);
    if most < 2 {
        return frame;
    }
    let room = frame.inner_height * MOST_HEIGHT_FOR_GAPS / (most - 1) as f64;
    Frame {
        node_gap: frame.node_gap.min(room),
        ..frame
    }
}

/// The largest scale at which the fullest column still fits the height.
fn fit_scale(groups: &[Vec<SizedNode<'_>>], frame: &Frame) -> f64 {
    let scale_of = |group: &Vec<SizedNode<'_>>| {
        let gaps = group.len().saturating_sub(1) as f64;
        let room = frame.inner_height - frame.node_gap * gaps;
        let value: f64 = group.iter().map(|node| node.value).sum();
        room.max(0.0) / value
    };
    groups.iter().map(scale_of).fold(f64::INFINITY, f64::min)
}

fn place_nodes(groups: &[Vec<SizedNode<'_>>], frame: &Frame, scale: f64) -> Vec<SankeyNode> {
    let room = (frame.inner_width - frame.node_width).max(0.0);
    let step = if groups.len() > 1 {
        room / (groups.len() - 1) as f64
    } else {
        0.0
    };
    let mut placed = Vec::new();
    for group in groups {
        let mut y = frame.top;
        for node in group {
            let height = node.value * scale;
            placed.push(SankeyNode {
                id: node.input.id.clone(),
                label: node.input.label.clone(),
                column: node.column,
                color: node.input.color.clone(),
                value: node.value,
                x: round2(frame.left + node.column as f64 * step),
                y: round2(y),
                width: frame.node_width,
                height: round2(height),
            });
            y += height + frame.node_gap;
        }
    }
    placed
}

struct RibbonEnds {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    thickness: f64,
}

/// A closed band between two vertical edges, curved so it leaves and
/// arrives level.
fn ribbon_path(ends: &RibbonEnds) -> Vec<Step> {
    let RibbonEnds { x0, x1, .. } = *ends;
    let middle = round2((x0 + x1) / 2.0);
    let (top0, top1) = (round2(ends.y0), round2(ends.y1));
    let bottom0 = round2(ends.y0 + ends.thickness);
    let bottom1 = round2(ends.y1 + ends.thickness);
    vec![
        Step::MoveTo(Point::new(x0, top0)),
        Step::CubicTo {
            first: Point::new(middle, top0),
            second: Point::new(middle, top1),
            to: Point::new(x1, top1),
        },
        Step::LineTo(Point::new(x1, bottom1)),
        Step::CubicTo {
            first: Point::new(middle, bottom1),
            second: Point::new(middle, bottom0),
            to: Point::new(x0, bottom0),
        },
        Step::Close,
    ]
}

/// Where each ribbon sits on its node, by link id. Ribbons leave and arrive
/// in the order of the node at their far end, so two ribbons from one node
/// never cross.
fn stack_offsets(
    links: &[SankeyLinkInput],
    order: &HashMap<&str, usize>,
    end: End,
) -> HashMap<String, f64> {
    let far = end.far();
    let mut sorted: Vec<&SankeyLinkInput> = links.iter().collect();
    // A stable sort: links to the same far node keep the order given.
    sorted.sort_by_key(|link| order.get(far.of(link)).copied().unwrap_or(0));
    let mut used: HashMap<&str, f64> = HashMap::new();
    let mut offsets = HashMap::new();
    for link in sorted {
        let taken = used.entry(end.of(link)).or_insert(0.0);
        offsets.insert(sankey_link_id(&link.source, &link.target), *taken);
        *taken += link.value;
    }
    offsets
}

fn place_links(links: &[SankeyLinkInput], nodes: &[SankeyNode], scale: f64) -> Vec<SankeyLink> {
    let numbered = nodes.iter().enumerate();
    let order: HashMap<&str, usize> = numbered.map(|(at, node)| (node.id.as_str(), at)).collect();
    let leaving = stack_offsets(links, &order, End::Source);
    let arriving = stack_offsets(links, &order, End::Target);
    let node_of = |id: &str| order.get(id).and_then(|at| nodes.get(*at));
    let offset = |offsets: &HashMap<String, f64>, id: &str| offsets.get(id).copied().unwrap_or(0.0);
    let mut placed = Vec::with_capacity(links.len());
    for link in links {
        let (Some(source), Some(target)) = (node_of(&link.source), node_of(&link.target)) else {
            continue;
        };
        let id = sankey_link_id(&link.source, &link.target);
        let source_y = source.y + offset(&leaving, &id) * scale;
        let target_y = target.y + offset(&arriving, &id) * scale;
        let thickness = link.value * scale;
        placed.push(SankeyLink {
            source: link.source.clone(),
            target: link.target.clone(),
            value: link.value,
            thickness: round2(thickness),
            source_y: round2(source_y),
            target_y: round2(target_y),
            path: ribbon_path(&RibbonEnds {
                x0: round2(source.x + source.width),
                x1: target.x,
                y0: source_y,
                y1: target_y,
                thickness,
            }),
            id,
        });
    }
    placed
}

/// Lay out a flow diagram: nodes in columns, joined by ribbons whose
/// thickness is proportional to their value. Every node and ribbon shares
/// one scale, so a ribbon twice as thick carries twice as much. The same
/// input always gives the same output.
///
/// Links with a value that is zero, negative or not a number are left out,
/// as are links to a node that does not exist or that run backwards. A node
/// with no flow is left out too. Values too large to add up give an empty
/// layout.
///
/// A column with too many nodes for `node_gap` gets a smaller gap, so every
/// ribbon keeps a thickness. A drawing too narrow for its columns stacks
/// them at the left edge and never places a later column before an earlier
/// one.
pub fn layout_sankey(input: &SankeyInput, options: &SankeyLayoutOptions) -> SankeyLayout {
    let links = usable_links(input);
    let groups = size_nodes(input, &links);
    let Some(first) = groups.first() else {
        return SankeyLayout::default();
    };
    let total: f64 = first.iter().map(|node| node.value).sum();
    let sized = groups.iter().flatten();
    if !(total.is_finite() && sized.into_iter().all(|node| node.value.is_finite())) {
        return SankeyLayout::default();
    }
    let frame = fit_gap(&groups, create_frame(options));
    let scale = fit_scale(&groups, &frame);
    let nodes = place_nodes(&groups, &frame, scale);
    SankeyLayout {
        links: place_links(&links, &nodes, scale),
        nodes,
        scale,
        total,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn input(nodes: &[(&str, &str, i64)], links: &[(&str, &str, f64)]) -> SankeyInput {
        let node =
            |(id, label, column): &(&str, &str, i64)| SankeyNodeInput::new(*id, *label, *column);
        let link = |(source, target, value): &(&str, &str, f64)| {
            SankeyLinkInput::new(*source, *target, *value)
        };
        SankeyInput {
            nodes: nodes.iter().map(node).collect(),
            links: links.iter().map(link).collect(),
        }
    }

    const SMALL_NODES: [(&str, &str, i64); 3] = [("a", "A", 0), ("b", "B", 1), ("c", "C", 1)];
    const SMALL_LINKS: [(&str, &str, f64); 2] = [("a", "b", 30.0), ("a", "c", 10.0)];

    /// Energy from three sources, through two carriers, to three uses.
    pub(crate) fn energy() -> SankeyInput {
        input(
            &[
                ("wind", "Wind", 0),
                ("gas", "Gas", 0),
                ("solar", "Solar", 0),
                ("power", "Electricity", 1),
                ("heat", "Heat", 1),
                ("homes", "Homes", 2),
                ("industry", "Industry", 2),
                ("losses", "Losses", 2),
            ],
            &[
                ("wind", "power", 40.0),
                ("gas", "power", 25.0),
                ("gas", "heat", 20.0),
                ("solar", "power", 15.0),
                ("power", "homes", 35.0),
                ("power", "industry", 30.0),
                ("power", "losses", 15.0),
                ("heat", "homes", 18.0),
                ("heat", "losses", 2.0),
            ],
        )
    }

    #[test]
    fn a_link_id_cannot_be_mistaken_for_another() {
        assert_eq!(sankey_link_id("gas", "heat"), "gas->heat");
        assert_eq!(sankey_link_id("a->b", "c"), "a-%3Eb->c");
        assert_eq!(sankey_link_id("a", "b->c"), "a->b-%3Ec");
        assert_eq!(sankey_link_id("é x/y?", "(ok)"), "%C3%A9%20x%2Fy%3F->(ok)");
    }

    #[test]
    fn a_crowded_column_keeps_a_thickness_and_huge_values_draw_nothing() {
        let ends: Vec<String> = (0..30).map(|index| format!("end-{index}")).collect();
        let mut nodes = vec![("start", "Start", 0)];
        nodes.extend(ends.iter().map(|id| (id.as_str(), id.as_str(), 1)));
        let links: Vec<(&str, &str, f64)> =
            ends.iter().map(|id| ("start", id.as_str(), 1.0)).collect();
        let crowded = input(&nodes, &links);
        let layout = layout_sankey(&crowded, &SankeyLayoutOptions::new(600.0, 200.0));
        // 29 gaps of 16 would not fit in 184. They take half of it.
        assert!(layout.scale > 3.0);
        assert!(layout.links.iter().all(|link| link.thickness > 3.0));

        // Narrower than a node: every column at the left edge, none before it.
        let narrow = layout_sankey(&energy(), &SankeyLayoutOptions::new(20.0, 200.0));
        assert!(narrow.nodes.iter().all(|node| node.x == 8.0));

        let huge = input(&SMALL_NODES, &[("a", "b", f64::MAX), ("a", "c", f64::MAX)]);
        assert_eq!(lay(&huge), SankeyLayout::default());
    }

    pub(crate) fn lay(input: &SankeyInput) -> SankeyLayout {
        layout_sankey(input, &SankeyLayoutOptions::new(800.0, 400.0))
    }

    fn node_of<'a>(layout: &'a SankeyLayout, id: &str) -> &'a SankeyNode {
        let found = layout.nodes.iter().find(|node| node.id == id);
        found.unwrap_or_else(|| panic!("no node {id}"))
    }

    fn close(left: f64, right: f64, within: f64) -> bool {
        (left - right).abs() <= within
    }

    #[test]
    fn a_small_diagram_is_placed_at_coordinates_worked_out_by_hand() {
        let small = input(&SMALL_NODES, &SMALL_LINKS);
        let layout = layout_sankey(&small, &SankeyLayoutOptions::new(212.0, 116.0));

        assert!(close(layout.scale, 2.1, 1e-9));
        let boxes: Vec<(&str, f64, f64, f64)> = layout
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), node.x, node.y, node.height))
            .collect();
        let expected = [
            ("a", 8.0, 8.0, 84.0),
            ("b", 192.0, 8.0, 63.0),
            ("c", 192.0, 87.0, 21.0),
        ];
        assert_eq!(boxes, expected);
        let paths: Vec<(&str, String)> = layout
            .links
            .iter()
            .map(|link| (link.id.as_str(), link.path_svg()))
            .collect();
        let expected = [
            (
                "a->b",
                "M20,8C106,8,106,8,192,8L192,71C106,71,106,71,20,71Z",
            ),
            (
                "a->c",
                "M20,71C106,71,106,87,192,87L192,108C106,108,106,92,20,92Z",
            ),
        ];
        for ((id, path), (expected_id, expected_path)) in paths.iter().zip(expected) {
            assert_eq!((*id, path.as_str()), (expected_id, expected_path));
        }
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn there_is_one_node_for_each_node_with_flow_and_one_ribbon_for_each_link() {
        let energy = energy();
        let layout = lay(&energy);
        assert_eq!(layout.nodes.len(), energy.nodes.len());
        assert_eq!(layout.links.len(), energy.links.len());
    }

    #[test]
    fn every_ribbon_is_as_thick_as_its_value_at_the_one_scale() {
        let layout = lay(&energy());
        for link in &layout.links {
            assert!(close(link.thickness / link.value, layout.scale, 0.05));
        }
    }

    #[test]
    fn the_ribbons_into_and_out_of_a_node_add_up_to_its_height() {
        let layout = lay(&energy());
        let power = node_of(&layout, "power");
        let links = layout.links.iter();
        let arriving: f64 = links
            .clone()
            .filter(|link| link.target == "power")
            .map(|link| link.thickness)
            .sum();
        let leaving: f64 = links
            .filter(|link| link.source == "power")
            .map(|link| link.thickness)
            .sum();
        assert!(close(arriving, power.height, 0.05));
        assert!(close(leaving, power.height, 0.05));
    }

    #[test]
    fn the_same_input_gives_the_same_layout() {
        assert_eq!(lay(&energy()), lay(&energy()));
    }

    #[test]
    fn nodes_in_a_column_keep_the_order_given_and_share_an_x() {
        let layout = lay(&energy());
        let first: Vec<&str> = layout
            .nodes
            .iter()
            .filter(|node| node.column == 0)
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(first, ["wind", "gas", "solar"]);
        assert!(node_of(&layout, "wind").y < node_of(&layout, "gas").y);
        assert_eq!(node_of(&layout, "homes").x, node_of(&layout, "losses").x);
        assert_eq!(node_of(&layout, "power").x, node_of(&layout, "heat").x);
    }

    #[test]
    fn ribbons_from_one_node_stack_in_the_order_of_the_nodes_they_reach() {
        let layout = lay(&energy());
        let from_gas = |target: &str| {
            let found = layout
                .links
                .iter()
                .find(|link| link.source == "gas" && link.target == target);
            found.expect("a ribbon from gas").source_y
        };
        assert!(from_gas("power") < from_gas("heat"));
    }

    #[test]
    fn every_node_is_inside_the_drawing() {
        let layout = lay(&energy());
        for node in &layout.nodes {
            assert!(node.y >= 8.0);
            assert!(node.y + node.height <= 392.01);
        }
    }

    #[test]
    fn links_it_cannot_draw_are_left_out() {
        let mut links = SMALL_LINKS.to_vec();
        links.extend([
            ("a", "b", 0.0),
            ("a", "c", -4.0),
            ("a", "c", f64::NAN),
            ("a", "c", f64::INFINITY),
            ("a", "missing", 5.0),
            ("b", "a", 5.0),
            ("b", "c", 5.0),
        ]);
        let layout = lay(&input(&SMALL_NODES, &links));
        let ids: Vec<&str> = layout.links.iter().map(|link| link.id.as_str()).collect();
        assert_eq!(ids, ["a->b", "a->c"]);
        assert_eq!(layout.total, 40.0);
    }

    #[test]
    fn two_links_between_the_same_pair_of_nodes_are_added_together() {
        let mut links = SMALL_LINKS.to_vec();
        links.push(("a", "b", 5.0));
        let layout = lay(&input(&SMALL_NODES, &links));
        assert_eq!(layout.links.len(), 2);
        assert_eq!(layout.links[0].value, 35.0);
    }

    #[test]
    fn gaps_in_the_column_numbers_are_closed_up() {
        let layout = lay(&input(&[("a", "A", 2), ("b", "B", 9)], &[("a", "b", 1.0)]));
        let columns: Vec<usize> = layout.nodes.iter().map(|node| node.column).collect();
        assert_eq!(columns, [0, 1]);
    }

    #[test]
    fn there_is_nothing_to_draw_when_no_link_has_a_value() {
        let layout = lay(&input(&SMALL_NODES, &[]));
        assert_eq!(layout, SankeyLayout::default());
        assert_eq!((layout.scale, layout.total), (0.0, 0.0));
    }

    #[test]
    fn a_single_flow_is_drawn_at_the_full_height() {
        let layout = lay(&input(&SMALL_NODES, &[("a", "b", 7.0)]));
        let heights: Vec<f64> = layout.nodes.iter().map(|node| node.height).collect();
        assert_eq!(heights, [384.0, 384.0]);
    }
}
