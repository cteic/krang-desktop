//! Where to draw a node and what is near it. The drawing reads from left
//! to right, the way an argument runs: evidence, the claims it bears on,
//! then the questions they answer and the decisions that rest on them.

use std::collections::{BTreeMap, HashMap};

use super::nodes::{Graph, Kind, Node, Relation};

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

/// The columns of the map, left to right. A link runs rightwards between
/// them: evidence bears on a claim, a decision rests on it, and both
/// answer a question.
pub const HEADINGS: [&str; 4] = ["Evidence", "Claims and ideas", "Decisions", "Questions"];

fn heading(kind: Kind) -> usize {
    match kind {
        Kind::Evidence | Kind::Source => 0,
        Kind::Claim | Kind::Idea | Kind::Other => 1,
        Kind::Decision => 2,
        Kind::Question => 3,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    pub drawing: Around,
    /// The heading of each column drawn.
    pub headings: Vec<&'static str>,
}

/// Lays out the nodes given, each linked group in a band of its own, the
/// largest first. Those with no link to another node given come last. None
/// when they are more than [`MOST`]: such a map could not be read.
pub fn map(graph: &Graph, nodes: &[&Node]) -> Option<Map> {
    if nodes.len() > MOST {
        return None;
    }
    let places: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id.as_str(), at))
        .collect();
    let beside: Vec<Vec<usize>> = nodes
        .iter()
        .map(|node| {
            let near = graph.near(&node.id).iter();
            near.filter_map(|near| places.get(near.id.as_str()).copied())
                .collect()
        })
        .collect();

    let mut bands: Vec<Vec<usize>> = Vec::new();
    let mut alone: Vec<usize> = Vec::new();
    let mut seen = vec![false; nodes.len()];
    for start in 0..nodes.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut band = vec![start];
        let mut next = 0;
        while let Some(at) = band.get(next).copied() {
            next += 1;
            for other in &beside[at] {
                if !seen[*other] {
                    seen[*other] = true;
                    band.push(*other);
                }
            }
        }
        match band.len() {
            1 => alone.extend(band),
            _ => bands.push(band),
        }
    }
    bands.sort_by_key(|band| std::cmp::Reverse(band.len()));
    bands.extend((!alone.is_empty()).then_some(alone));

    let mut used: Vec<usize> = nodes.iter().map(|node| heading(node.kind)).collect();
    let own = used.clone();
    used.sort_unstable();
    used.dedup();

    let mut rows = vec![0.0_f32; nodes.len()];
    let mut top = 0;
    for band in &bands {
        let mut columns: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for at in band {
            columns.entry(own[*at]).or_default().push(*at);
        }
        let tall = columns.values().map(Vec::len).max().unwrap_or(0);
        let settle = |column: &[usize], rows: &mut [f32]| {
            let above = (tall - column.len()) as f32 / 2.0;
            for (row, at) in column.iter().enumerate() {
                rows[*at] = top as f32 + above + row as f32;
            }
        };
        for column in columns.values() {
            settle(column, &mut rows);
        }
        // Each node moves level with what it links to, so lines cross less.
        for _ in 0..4 {
            for column in columns.values_mut() {
                let level = |at: usize| match beside[at].len() {
                    0 => rows[at],
                    links => {
                        beside[at].iter().map(|other| rows[*other]).sum::<f32>() / links as f32
                    }
                };
                let mut order: Vec<(f32, usize)> =
                    column.iter().map(|at| (level(*at), *at)).collect();
                order.sort_by(|a, b| a.0.total_cmp(&b.0));
                *column = order.into_iter().map(|(_, at)| at).collect();
                settle(column, &mut rows);
            }
        }
        top += tall;
    }

    let spots = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| Spot {
            id: node.id.clone(),
            column: used.binary_search(&own[at]).unwrap_or(0),
            row: rows[at],
        })
        .collect();
    let mut lines = Vec::new();
    for (holder, node) in nodes.iter().enumerate() {
        for near in graph.near(&node.id).iter().filter(|near| near.outward) {
            if let Some(target) = places.get(near.id.as_str()).copied() {
                let (left, right) = match own[holder] <= own[target] {
                    true => (holder, target),
                    false => (target, holder),
                };
                lines.push(Line {
                    left,
                    right,
                    relation: near.relation,
                });
            }
        }
    }
    Some(Map {
        drawing: Around {
            spots,
            lines,
            columns: used.len(),
            rows: top,
            left_out: 0,
        },
        headings: used.into_iter().map(|column| HEADINGS[column]).collect(),
    })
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

    fn mapped(graph: &Graph) -> Map {
        let nodes: Vec<&Node> = graph.nodes().iter().collect();
        map(graph, &nodes).unwrap_or_else(|| panic!("too many to map"))
    }

    #[test]
    fn a_map_has_a_column_for_each_kind_and_no_two_nodes_in_one_place() {
        let drawn = mapped(&graph(ARGUMENT));
        assert_eq!(drawn.headings, HEADINGS);
        let spot = |id| column(&drawn.drawing, id);
        assert_eq!([spot("e1"), spot("c")], [Some(0), Some(1)]);
        assert_eq!([spot("d"), spot("q")], [Some(2), Some(3)]);
        let spots = &drawn.drawing.spots;
        for (at, one) in spots.iter().enumerate() {
            for other in &spots[at + 1..] {
                assert!(
                    one.column != other.column || (one.row - other.row).abs() >= 1.0,
                    "{} is drawn over {}",
                    one.id,
                    other.id
                );
            }
        }
    }

    #[test]
    fn a_map_puts_arguments_in_bands_and_lone_nodes_last() {
        let drawn = mapped(&graph(
            r#"[{"id":"lone","kind":"claim","domain":"x"},
                {"id":"c1","kind":"claim","domain":"x"},
                {"id":"e1","kind":"evidence","domain":"x","supports":["c1"]},
                {"id":"c2","kind":"claim","domain":"x"},
                {"id":"e2","kind":"evidence","domain":"x","supports":["c2"]},
                {"id":"e3","kind":"evidence","domain":"x","supports":["c2"]}]"#,
        ));
        let row = |id| {
            let spot = drawn.drawing.spots.iter().find(|spot| spot.id == id);
            spot.map(|spot| spot.row)
        };
        // The larger argument is two rows high, its claim between them.
        assert_eq!([row("c2"), row("c1")], [Some(0.5), Some(2.0)]);
        assert_eq!([row("e1"), row("lone")], [Some(2.0), Some(3.0)]);
        assert_eq!(drawn.headings, ["Evidence", "Claims and ideas"]);
    }

    #[test]
    fn a_map_of_too_many_is_refused() {
        let nodes: Vec<String> = (0..=MOST)
            .map(|at| format!(r#"{{"id":"c{at}","kind":"claim","domain":"x"}}"#))
            .collect();
        let graph = graph(&format!("[{}]", nodes.join(",")));
        let nodes: Vec<&Node> = graph.nodes().iter().collect();
        assert!(map(&graph, &nodes).is_none());
        assert!(map(&graph, &nodes[1..]).is_some());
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
