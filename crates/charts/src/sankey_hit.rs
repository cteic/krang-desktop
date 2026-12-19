//! Which node or ribbon of a flow diagram a point is on. A drawing with no
//! elements of its own, such as a canvas, uses this to find what the pointer
//! is over.

use crate::path::Point;
use crate::sankey::{SankeyLayout, SankeyLink, SankeyNode};
use crate::sankey_marks::SankeyMark;

/// A ribbon or a node thinner than this is treated as this thick, so the
/// pointer can still land on it.
pub const THINNEST_TARGET: f64 = 4.0;

/// Halvings of the curve when looking for a point's place along it. Each
/// one halves the error, so 30 are far finer than a pixel.
const HALVINGS: usize = 30;

/// A point on a cubic curve through four values, `along` from 0 to 1.
fn cubic(values: [f64; 4], along: f64) -> f64 {
    let rest = 1.0 - along;
    let [start, first, second, end] = values;
    rest * rest * rest * start
        + 3.0 * rest * rest * along * first
        + 3.0 * rest * along * along * second
        + along * along * along * end
}

/// The top of a span at least `THINNEST_TARGET` tall, centred on the real one.
fn widened(top: f64, thickness: f64) -> (f64, f64) {
    let tall = thickness.max(THINNEST_TARGET);
    (top - (tall - thickness) / 2.0, tall)
}

fn on_node(node: &SankeyNode, at: Point) -> bool {
    let (top, tall) = widened(node.y, node.height);
    at.x >= node.x && at.x <= node.x + node.width && at.y >= top && at.y <= top + tall
}

/// The top edge of a ribbon at `x`, between the two nodes it joins. `None`
/// when `x` is not between them.
fn ribbon_top(link: &SankeyLink, from: f64, to: f64, x: f64) -> Option<f64> {
    if !(from < to && x >= from && x <= to) {
        return None;
    }
    // The curve's control points sit at the middle, so x only grows along it.
    let middle = (from + to) / 2.0;
    let xs = [from, middle, middle, to];
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..HALVINGS {
        let half = (low + high) / 2.0;
        if cubic(xs, half) < x {
            low = half;
        } else {
            high = half;
        }
    }
    let along = (low + high) / 2.0;
    let ys = [link.source_y, link.source_y, link.target_y, link.target_y];
    Some(cubic(ys, along))
}

fn on_link(layout: &SankeyLayout, link: &SankeyLink, at: Point) -> bool {
    let node_of = |id: &str| layout.nodes.iter().rev().find(|node| node.id == id);
    let (Some(source), Some(target)) = (node_of(&link.source), node_of(&link.target)) else {
        return false;
    };
    let Some(top) = ribbon_top(link, source.x + source.width, target.x, at.x) else {
        return false;
    };
    let (top, tall) = widened(top, link.thickness);
    at.y >= top && at.y <= top + tall
}

/// The mark at a point. A node wins over a ribbon, and where two ribbons
/// cross, the one drawn last wins, as it is the one on top. `None` over
/// empty space.
pub fn sankey_mark_at(layout: &SankeyLayout, at: Point) -> Option<SankeyMark> {
    if !(at.x.is_finite() && at.y.is_finite()) {
        return None;
    }
    if let Some(node) = layout.nodes.iter().rev().find(|node| on_node(node, at)) {
        return Some(SankeyMark::Node(node.id.clone()));
    }
    let on = |link: &&SankeyLink| on_link(layout, link, at);
    let link = layout.links.iter().rev().find(on)?;
    Some(SankeyMark::Link(link.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sankey::tests::{energy, lay};
    use crate::sankey::{SankeyInput, SankeyLinkInput, SankeyNodeInput, sankey_link_id};

    fn node<'a>(layout: &'a SankeyLayout, id: &str) -> &'a SankeyNode {
        let found = layout.nodes.iter().find(|node| node.id == id);
        found.unwrap_or_else(|| panic!("no node {id}"))
    }

    #[test]
    fn the_middle_of_every_node_is_that_node() {
        let layout = lay(&energy());
        assert!(!layout.nodes.is_empty());
        for node in &layout.nodes {
            let middle = Point::new(node.x + node.width / 2.0, node.y + node.height / 2.0);
            let found = sankey_mark_at(&layout, middle);
            assert_eq!(found, Some(SankeyMark::Node(node.id.clone())));
        }
    }

    #[test]
    fn both_ends_and_the_middle_of_every_ribbon_are_that_ribbon() {
        let layout = lay(&energy());
        assert!(!layout.links.is_empty());
        for link in &layout.links {
            let (source, target) = (node(&layout, &link.source), node(&layout, &link.target));
            let (from, to) = (source.x + source.width, target.x);
            let half = link.thickness / 2.0;
            let leaves = Point::new(from + 0.5, link.source_y + half);
            let arrives = Point::new(to - 0.5, link.target_y + half);
            // Half-way across, the curve is half-way between its two ends.
            let middle = Point::new(
                (from + to) / 2.0,
                (link.source_y + link.target_y) / 2.0 + half,
            );
            for at in [leaves, arrives] {
                let found = sankey_mark_at(&layout, at);
                assert_eq!(found, Some(SankeyMark::Link(link.id.clone())), "{at:?}");
            }
            // Ribbons may cross in the middle, where the one on top wins.
            assert!(on_link(&layout, link, middle), "{}", link.id);
            let just_over = Point::new(middle.x, middle.y - half - 3.0);
            let thin = link.thickness < THINNEST_TARGET;
            assert!(thin || !on_link(&layout, link, just_over), "{}", link.id);
        }
    }

    #[test]
    fn empty_space_is_no_mark() {
        let layout = lay(&energy());
        let lowest = layout.nodes.iter().map(|node| node.y + node.height);
        let below = lowest.fold(0.0, f64::max) + 20.0;
        let first = &layout.nodes[0];
        assert_eq!(sankey_mark_at(&layout, Point::new(first.x, below)), None);
        assert_eq!(sankey_mark_at(&layout, Point::new(-5.0, first.y)), None);
        assert_eq!(sankey_mark_at(&layout, Point::new(f64::NAN, 10.0)), None);
        let nothing = SankeyLayout::default();
        assert_eq!(sankey_mark_at(&nothing, Point::new(10.0, 10.0)), None);
    }

    #[test]
    fn a_hairline_ribbon_can_still_be_pointed_at() {
        let nodes = ["a", "b", "c"]
            .iter()
            .enumerate()
            .map(|(index, id)| SankeyNodeInput::new(*id, *id, index.min(1) as i64))
            .collect();
        let links = vec![
            SankeyLinkInput::new("a", "b", 10_000.0),
            SankeyLinkInput::new("a", "c", 1.0),
        ];
        let layout = lay(&SankeyInput { nodes, links });
        let thin = layout.links.iter().find(|link| link.target == "c");
        let thin = thin.expect("the thin ribbon");
        assert!(thin.thickness < 0.1);
        let source = node(&layout, "a");
        // A pixel and a half above the hairline, just after it leaves.
        let near = Point::new(source.x + source.width + 0.5, thin.source_y - 1.5);
        let found = sankey_mark_at(&layout, near);
        assert_eq!(found, Some(SankeyMark::Link(sankey_link_id("a", "c"))));
        let far = Point::new(near.x, thin.source_y + 6.0);
        assert_eq!(sankey_mark_at(&layout, far), None);
    }

    #[test]
    fn the_same_point_gives_the_same_mark() {
        let layout = lay(&energy());
        let at = Point::new(300.0, 120.0);
        assert_eq!(sankey_mark_at(&layout, at), sankey_mark_at(&layout, at));
    }
}
