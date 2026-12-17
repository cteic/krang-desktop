//! Where to draw a node and what is near it. The drawing reads from left
//! to right, the way an argument runs: evidence, the claims it bears on,
//! then the questions they answer and the decisions that rest on them.

use std::collections::HashMap;

use super::nodes::{Graph, Relation};

/// How many links away from the open node the drawing goes.
pub const STEPS: usize = 2;
/// The most nodes drawn. People stop being able to follow lines at about
/// this many, so a drawing past it would only look like an answer.
pub const MOST: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub id: String,
    /// Counted from the leftmost column drawn.
    pub column: usize,
    /// From the top, in rows. A short column is centred, so it may be half.
    pub row: f32,
}

/// A link between two spots, by their places in the list of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub left: usize,
    pub right: usize,
    pub relation: Relation,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Around {
    /// The open node is the first.
    pub spots: Vec<Spot>,
    pub lines: Vec<Line>,
    pub columns: usize,
    pub rows: usize,
    /// Nodes near enough to draw that did not fit.
    pub left_out: usize,
}

/// Whether the node that holds a link is drawn to the left of its target.
/// A decision points at the claim it rests on, and comes after it.
fn holder_first(relation: Relation) -> bool {
    relation != Relation::Because
}

/// Lays out the node and what is at most [`STEPS`] links from it. Rejected
/// and replaced nodes are left out, but for the open one.
pub fn around(graph: &Graph, id: &str) -> Around {
    if graph.get(id).is_none() {
        return Around::default();
    }
    let mut places: HashMap<&str, usize> = HashMap::from([(id, 0)]);
    let mut found: Vec<(&str, i32)> = vec![(id, 0)];
    let mut left_out: Vec<&str> = Vec::new();
    let mut next = 0;
    for _ in 0..STEPS {
        let end = found.len();
        for at in next..end {
            let (from, column) = found[at];
            for near in graph.near(from) {
                let Some(other) = graph.get(&near.id) else {
                    continue;
                };
                let other_id = other.id.as_str();
                if !other.status.stands() || places.contains_key(other_id) {
                    continue;
                }
                if found.len() >= MOST {
                    if !left_out.contains(&other_id) {
                        left_out.push(other_id);
                    }
                    continue;
                }
                let right = holder_first(near.relation) == near.outward;
                places.insert(other_id, found.len());
                found.push((other_id, if right { column + 1 } else { column - 1 }));
            }
        }
        next = end;
    }

    let first = found.iter().map(|(_, column)| *column).min().unwrap_or(0);
    let mut heights: Vec<usize> = Vec::new();
    let mut spots: Vec<Spot> = Vec::new();
    for (id, column) in &found {
        let column = usize::try_from(column - first).unwrap_or(0);
        if heights.len() <= column {
            heights.resize(column + 1, 0);
        }
        spots.push(Spot {
            id: (*id).to_string(),
            column,
            row: heights[column] as f32,
        });
        heights[column] += 1;
    }
    let rows = heights.iter().copied().max().unwrap_or(0);
    for spot in &mut spots {
        spot.row += (rows - heights[spot.column]) as f32 / 2.0;
    }

    let mut lines = Vec::new();
    for (holder, (id, _)) in found.iter().enumerate() {
        for near in graph.near(id).iter().filter(|near| near.outward) {
            let Some(target) = places.get(near.id.as_str()) else {
                continue;
            };
            let (left, right) = match holder_first(near.relation) {
                true => (holder, *target),
                false => (*target, holder),
            };
            lines.push(Line {
                left,
                right,
                relation: near.relation,
            });
        }
    }
    Around {
        columns: heights.len(),
        rows,
        spots,
        lines,
        left_out: left_out.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::nodes::parse;

    fn graph(json: &str) -> Graph {
        Graph::new(parse(json).unwrap_or_else(|error| panic!("{error}")))
    }

    fn column(around: &Around, id: &str) -> Option<usize> {
        let spot = around.spots.iter().find(|spot| spot.id == id)?;
        Some(spot.column)
    }

    const ARGUMENT: &str = r#"[
      {"id":"q","kind":"question","domain":"engineering"},
      {"id":"c","kind":"claim","domain":"engineering","addresses":["q"]},
      {"id":"e1","kind":"evidence","domain":"engineering","supports":["c"]},
      {"id":"e2","kind":"evidence","domain":"engineering","opposes":["c"]},
      {"id":"no","kind":"evidence","domain":"engineering","opposes":["c"],"status":"rejected"},
      {"id":"d","kind":"decision","domain":"business","because":["c"]},
      {"id":"far","kind":"claim","domain":"business","addresses":["q"]},
      {"id":"further","kind":"evidence","domain":"business","supports":["far"]}
    ]"#;

    #[test]
    fn an_argument_reads_from_evidence_to_decision() {
        let drawn = around(&graph(ARGUMENT), "c");
        assert_eq!(column(&drawn, "e1"), Some(0));
        assert_eq!(column(&drawn, "e2"), Some(0));
        assert_eq!(column(&drawn, "c"), Some(1));
        assert_eq!(column(&drawn, "q"), Some(2));
        assert_eq!(column(&drawn, "d"), Some(2));
        assert_eq!(column(&drawn, "no"), None);
        assert_eq!((drawn.columns, drawn.rows), (3, 2));
        assert_eq!(drawn.spots[0].id, "c");
        for line in &drawn.lines {
            assert!(drawn.spots[line.left].column < drawn.spots[line.right].column);
        }
    }

    #[test]
    fn a_short_column_is_centred_beside_a_tall_one() {
        let drawn = around(&graph(ARGUMENT), "e1");
        let claim = drawn.spots.iter().find(|spot| spot.id == "c");
        assert_eq!(claim.map(|spot| spot.row), Some(0.5));
    }

    #[test]
    fn the_drawing_stops_two_links_away() {
        let drawn = around(&graph(ARGUMENT), "c");
        assert_eq!(column(&drawn, "far"), Some(1));
        assert_eq!(column(&drawn, "further"), None);
        assert_eq!(drawn.left_out, 0);
    }

    #[test]
    fn nodes_that_point_at_each_other_are_drawn_once() {
        let drawn = around(
            &graph(
                r#"[{"id":"a","domain":"x","addresses":["b"]},{"id":"b","domain":"x","addresses":["a"]}]"#,
            ),
            "a",
        );
        assert_eq!((drawn.spots.len(), drawn.lines.len()), (2, 2));
        assert_eq!(around(&Graph::default(), "gone"), Around::default());
    }

    #[test]
    fn a_crowd_is_cut_and_counted() {
        let mut nodes = vec![String::from(r#"{"id":"c","kind":"claim","domain":"x"}"#)];
        nodes.extend((0..60).map(|at| {
            format!(r#"{{"id":"e{at:02}","kind":"evidence","domain":"x","supports":["c"]}}"#)
        }));
        let drawn = around(&graph(&format!("[{}]", nodes.join(","))), "c");
        assert_eq!(drawn.spots.len(), MOST);
        assert_eq!(drawn.left_out, 11);
    }
}
