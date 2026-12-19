//! What a node or a ribbon in a flow diagram stands for: the route through
//! it, its count as a sentence, and where the labels go.

use std::collections::BTreeSet;

use crate::sankey::{SankeyLayout, SankeyLink, SankeyNode};
use crate::words::{format_count, to_fixed};

/// A node or a ribbon the reader has pointed at or chosen, by its id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SankeyMark {
    Node(String),
    Link(String),
}

/// Every node and ribbon on the routes through one mark.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SankeyTrace {
    pub node_ids: BTreeSet<String>,
    pub link_ids: BTreeSet<String>,
}

/// What one mark stands for, as numbers and as a sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct SankeyReading {
    pub label: String,
    pub count: f64,
    /// What `count` is a share of.
    pub denominator: f64,
    /// `count` over `denominator`. `None` when the denominator is zero. From
    /// 0 to 1 when flow is balanced. A node that passes on more than the
    /// first column sends out reads above 1.
    pub share: Option<f64>,
    /// For example "Screened: 79 of 727 (10.9%)".
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SankeyLabel {
    pub node_id: String,
    /// The label, shortened when it is long.
    pub text: String,
    /// The node's value. Never shortened.
    pub count: f64,
    pub x: f64,
    /// Vertical centre of the text.
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SankeyLabelOptions {
    /// Height one label needs, so that two never overlap.
    pub line_height: f64,
    /// Space between a node and its label.
    pub offset: f64,
    /// Labels longer than this are cut and end in an ellipsis.
    pub max_characters: usize,
    /// The drawing's height. Labels are kept inside it.
    pub height: f64,
}

impl SankeyLabelOptions {
    pub const fn new(height: f64) -> Self {
        Self {
            line_height: 16.0,
            offset: 8.0,
            max_characters: 28,
            height,
        }
    }
}

/// Shown where a share cannot be worked out.
pub const NO_SHARE: &str = "–";
const ELLIPSIS: char = '…';

#[derive(Clone, Copy)]
enum Towards {
    Source,
    Target,
}

/// Follow ribbons from a node in one direction, as far as they go.
fn walk(links: &[SankeyLink], start: &str, towards: Towards, trace: &mut SankeyTrace) {
    let ends = |link: &SankeyLink| -> (String, String) {
        match towards {
            Towards::Target => (link.source.clone(), link.target.clone()),
            Towards::Source => (link.target.clone(), link.source.clone()),
        }
    };
    let mut queue = vec![start.to_owned()];
    while let Some(node_id) = queue.pop() {
        for link in links {
            let (from, to) = ends(link);
            if from == node_id && trace.link_ids.insert(link.id.clone()) {
                queue.push(to);
            }
        }
        trace.node_ids.insert(node_id);
    }
}

/// The whole route through a mark: everything that flows into it and
/// everything it flows on to. For a ribbon, that is what feeds its source
/// and what its target feeds. Empty when there is no mark, or it is not in
/// the layout.
pub fn trace_sankey_path(layout: &SankeyLayout, mark: Option<&SankeyMark>) -> SankeyTrace {
    let mut trace = SankeyTrace::default();
    match mark {
        None => {}
        Some(SankeyMark::Node(id)) => {
            if layout.nodes.iter().any(|node| node.id == *id) {
                walk(&layout.links, id, Towards::Source, &mut trace);
                walk(&layout.links, id, Towards::Target, &mut trace);
            }
        }
        Some(SankeyMark::Link(id)) => {
            if let Some(link) = layout.links.iter().find(|link| link.id == *id) {
                trace.link_ids.insert(link.id.clone());
                walk(&layout.links, &link.source, Towards::Source, &mut trace);
                walk(&layout.links, &link.target, Towards::Target, &mut trace);
            }
        }
    }
    trace
}

/// A share as a percentage with one decimal place, or a dash when there is
/// none.
pub fn format_share(share: Option<f64>) -> String {
    match share {
        None => String::from(NO_SHARE),
        Some(share) => format!("{}%", to_fixed(share * 100.0, 1)),
    }
}

fn to_reading(
    label: String,
    count: f64,
    denominator: f64,
    format: &dyn Fn(f64) -> String,
) -> SankeyReading {
    let share = (denominator > 0.0).then(|| count / denominator);
    let text = format!(
        "{label}: {} of {} ({})",
        format(count),
        format(denominator),
        format_share(share)
    );
    SankeyReading {
        label,
        count,
        denominator,
        share,
        text,
    }
}

/// The count behind a mark and what it is a share of, with numbers written
/// by `format`. A node is read against the diagram's total. A ribbon is read
/// against the node it leaves. `None` when the mark is not in the layout.
pub fn read_sankey_mark_with(
    layout: &SankeyLayout,
    mark: &SankeyMark,
    format: &dyn Fn(f64) -> String,
) -> Option<SankeyReading> {
    // The last node with an id is the one read, as in the layout.
    let node_of = |id: &str| layout.nodes.iter().rev().find(|node| node.id == id);
    match mark {
        SankeyMark::Node(id) => {
            let node = node_of(id)?;
            Some(to_reading(
                node.label.clone(),
                node.value,
                layout.total,
                format,
            ))
        }
        SankeyMark::Link(id) => {
            let link = layout.links.iter().find(|link| link.id == *id)?;
            let (source, target) = (node_of(&link.source)?, node_of(&link.target)?);
            let label = format!("{} to {}", source.label, target.label);
            Some(to_reading(label, link.value, source.value, format))
        }
    }
}

/// [`read_sankey_mark_with`], with commas between thousands.
pub fn read_sankey_mark(layout: &SankeyLayout, mark: &SankeyMark) -> Option<SankeyReading> {
    read_sankey_mark_with(layout, mark, &format_count)
}

/// Cut a long label to `max_characters`, ellipsis included. A short one is
/// returned as it is. A budget of one gives the ellipsis alone, and zero
/// gives nothing. Length is counted in characters, so a letter is never cut
/// in half. An accent or emoji made of several characters can be.
pub fn fit_sankey_label(label: &str, max_characters: usize) -> String {
    if max_characters == 0 {
        return String::new();
    }
    if label.chars().count() <= max_characters {
        return label.to_owned();
    }
    let kept: String = label.chars().take(max_characters - 1).collect();
    format!("{}{ELLIPSIS}", kept.trim_end())
}

/// Move labels apart so none overlaps, then pull them back inside the
/// height. More labels than the height has room for close up evenly and
/// overlap, so none leaves the drawing.
fn spread(centres: &[f64], line_height: f64, height: f64) -> Vec<f64> {
    let step = line_height.min(height / centres.len().max(1) as f64);
    let mut placed = Vec::with_capacity(centres.len());
    let mut floor = step / 2.0;
    for centre in centres {
        let y = centre.max(floor);
        placed.push(y);
        floor = y + step;
    }
    let mut ceiling = height - step / 2.0;
    for y in placed.iter_mut().rev() {
        *y = y.min(ceiling);
        ceiling = *y - step;
    }
    placed
}

fn label_column(nodes: &[&SankeyNode], options: &SankeyLabelOptions) -> Vec<SankeyLabel> {
    let centres: Vec<f64> = nodes
        .iter()
        .map(|node| node.y + node.height / 2.0)
        .collect();
    let ys = spread(&centres, options.line_height, options.height);
    let label = |(node, y): (&&SankeyNode, f64)| SankeyLabel {
        node_id: node.id.clone(),
        text: fit_sankey_label(&node.label, options.max_characters),
        count: node.value,
        x: node.x + node.width + options.offset,
        y,
    };
    nodes.iter().zip(ys).map(label).collect()
}

/// Where each node's label goes: to the right of its node, centred on it.
/// Leave room for the last column's labels with the layout's right margin.
/// Labels in a column that would overlap are moved apart. A long label is
/// shortened. Its count is not.
pub fn layout_sankey_labels(
    layout: &SankeyLayout,
    options: &SankeyLabelOptions,
) -> Vec<SankeyLabel> {
    let columns = layout.nodes.iter().map(|node| node.column + 1).max();
    let mut labels = Vec::with_capacity(layout.nodes.len());
    for column in 0..columns.unwrap_or(0) {
        let in_column = layout.nodes.iter().filter(|node| node.column == column);
        let nodes: Vec<&SankeyNode> = in_column.collect();
        labels.extend(label_column(&nodes, options));
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sankey::tests::{energy, lay};
    use crate::sankey::{
        SankeyInput, SankeyLayoutOptions, SankeyLinkInput, SankeyNodeInput, layout_sankey,
    };

    fn node(id: &str) -> SankeyMark {
        SankeyMark::Node(id.to_owned())
    }

    fn link(id: &str) -> SankeyMark {
        SankeyMark::Link(id.to_owned())
    }

    fn ids(set: &BTreeSet<String>) -> Vec<&str> {
        set.iter().map(String::as_str).collect()
    }

    #[test]
    fn a_ribbon_is_followed_back_to_its_sources_and_on_to_its_ends() {
        let trace = trace_sankey_path(&lay(&energy()), Some(&link("heat->homes")));
        assert_eq!(ids(&trace.node_ids), ["gas", "heat", "homes"]);
        assert_eq!(ids(&trace.link_ids), ["gas->heat", "heat->homes"]);
    }

    #[test]
    fn a_node_is_followed_in_both_directions() {
        let trace = trace_sankey_path(&lay(&energy()), Some(&node("heat")));
        assert_eq!(ids(&trace.node_ids), ["gas", "heat", "homes", "losses"]);
        assert_eq!(
            ids(&trace.link_ids),
            ["gas->heat", "heat->homes", "heat->losses"]
        );
    }

    #[test]
    fn no_mark_or_a_mark_not_in_the_diagram_has_no_route() {
        let layout = lay(&energy());
        assert_eq!(trace_sankey_path(&layout, None), SankeyTrace::default());
        assert_eq!(
            trace_sankey_path(&layout, Some(&node("coal"))),
            SankeyTrace::default()
        );
        let missing = link("coal->power");
        assert_eq!(
            trace_sankey_path(&layout, Some(&missing)),
            SankeyTrace::default()
        );
    }

    #[test]
    fn a_ribbon_reads_as_a_share_of_the_node_it_leaves() {
        let reading = read_sankey_mark(&lay(&energy()), &link("gas->heat")).expect("a reading");
        assert_eq!((reading.count, reading.denominator), (20.0, 45.0));
        assert_eq!(reading.text, "Gas to Heat: 20 of 45 (44.4%)");
    }

    #[test]
    fn a_node_reads_as_a_share_of_the_total() {
        let reading = read_sankey_mark(&lay(&energy()), &node("power")).expect("a reading");
        assert_eq!(reading.text, "Electricity: 80 of 100 (80.0%)");
        let whole = |value: f64| format!("{value:.0} GWh");
        let reading = read_sankey_mark_with(&lay(&energy()), &node("power"), &whole);
        let text = reading.map(|reading| reading.text);
        assert_eq!(
            text.as_deref(),
            Some("Electricity: 80 GWh of 100 GWh (80.0%)")
        );
    }

    #[test]
    fn a_mark_not_in_the_diagram_has_no_reading() {
        assert_eq!(read_sankey_mark(&lay(&energy()), &node("coal")), None);
        assert_eq!(
            read_sankey_mark(&lay(&energy()), &link("coal->power")),
            None
        );
    }

    #[test]
    fn no_share_is_a_dash() {
        assert_eq!(format_share(None), "–");
        assert_eq!(format_share(Some(0.085)), "8.5%");
        assert_eq!(format_share(Some(1.0)), "100.0%");
    }

    #[test]
    fn a_long_label_is_shortened_and_its_count_left_whole() {
        let long = "District heating from recovered industrial waste heat";
        let input = SankeyInput {
            nodes: vec![
                SankeyNodeInput::new("a", long, 0),
                SankeyNodeInput::new("b", "B", 1),
            ],
            links: vec![SankeyLinkInput::new("a", "b", 1_234_567.0)],
        };
        let mut options = SankeyLabelOptions::new(400.0);
        options.max_characters = 20;
        let labels = layout_sankey_labels(&lay(&input), &options);
        assert_eq!(labels[0].text, "District heating fr…");
        assert_eq!(labels[0].count, 1_234_567.0);
        assert_eq!(labels.len(), 2);
    }

    #[test]
    fn labels_of_small_nodes_are_moved_apart_and_kept_inside_the_drawing() {
        let ends: Vec<String> = (0..12).map(|index| format!("end-{index}")).collect();
        let mut nodes = vec![SankeyNodeInput::new("start", "Start", 0)];
        nodes.extend(ends.iter().map(|id| SankeyNodeInput::new(id, id, 1)));
        let value = |index: usize| if index == 0 { 1000.0 } else { 1.0 };
        let numbered = ends.iter().enumerate();
        let links = numbered
            .map(|(index, id)| SankeyLinkInput::new("start", id, value(index)))
            .collect();
        let mut options = SankeyLayoutOptions::new(600.0, 300.0);
        options.node_gap = 2.0;
        let layout = layout_sankey(&SankeyInput { nodes, links }, &options);

        let labels = layout_sankey_labels(&layout, &SankeyLabelOptions::new(300.0));
        let ys: Vec<f64> = labels
            .iter()
            .filter(|label| label.node_id != "start")
            .map(|label| label.y)
            .collect();
        assert_eq!(ys.len(), 12);
        for pair in ys.windows(2) {
            assert!(pair[1] - pair[0] >= 16.0);
        }
        assert!(ys.iter().all(|y| (8.0..=292.0).contains(y)));
    }

    #[test]
    fn a_short_label_is_kept_and_a_cut_never_splits_a_letter() {
        assert_eq!(fit_sankey_label("Wind", 10), "Wind");
        assert_eq!(fit_sankey_label("Wind", 4), "Wind");
        assert_eq!(fit_sankey_label("Éire agus Albain", 6), "Éire…");
        assert_eq!(fit_sankey_label("Wind", 0), "");
        assert_eq!(fit_sankey_label("Wind", 1), "…");
        assert_eq!(fit_sankey_label("Wind", 2), "W…");
    }
}
