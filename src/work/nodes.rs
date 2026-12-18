//! Krang's nodes: the questions, claims, evidence and decisions of the
//! discourse graph, as this app reads them. The app asks the `krang`
//! command for them as JSON and writes nothing back: confirming a node
//! stays with the owner, in `krang node confirm`.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::shell::prefs::Side;

/// The most nodes asked for at once, the most the tracker gives.
pub const LIMIT: usize = 500;

/// The domain whose nodes are code work. Every other domain, and one this
/// app has never heard of, is on the Chat side, which is the private one.
const CODE_DOMAIN: &str = "engineering";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Question,
    Claim,
    Evidence,
    Source,
    Decision,
    Idea,
    /// A kind a newer tracker has and this app does not know.
    Other,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Question,
        Kind::Claim,
        Kind::Evidence,
        Kind::Source,
        Kind::Decision,
        Kind::Idea,
    ];

    fn of(name: &str) -> Self {
        match name {
            "question" => Kind::Question,
            "claim" => Kind::Claim,
            "evidence" => Kind::Evidence,
            "source" => Kind::Source,
            "decision" => Kind::Decision,
            "idea" => Kind::Idea,
            _ => Kind::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Question => "Question",
            Kind::Claim => "Claim",
            Kind::Evidence => "Evidence",
            Kind::Source => "Source",
            Kind::Decision => "Decision",
            Kind::Idea => "Idea",
            Kind::Other => "Node",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Proposed,
    Confirmed,
    Rejected,
    Superseded,
}

impl Status {
    /// A status this app does not know is only proposed, so a mistyped one
    /// never reads as the owner's word.
    fn of(name: &str) -> Self {
        match name {
            "confirmed" => Status::Confirmed,
            "rejected" => Status::Rejected,
            "superseded" => Status::Superseded,
            _ => Status::Proposed,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Proposed => "proposed",
            Status::Confirmed => "confirmed",
            Status::Rejected => "rejected",
            Status::Superseded => "superseded",
        }
    }

    /// Whether the node still takes part in the argument.
    pub fn stands(self) -> bool {
        matches!(self, Status::Proposed | Status::Confirmed)
    }
}

/// How one node points at another, read from the node that holds the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
    Addresses,
    Because,
    Supports,
    Opposes,
    Supersedes,
}

impl Relation {
    /// The link in words: from its holder, or from the node it points at.
    pub fn words(self, outward: bool) -> &'static str {
        match (self, outward) {
            (Relation::Addresses, true) => "Answers",
            (Relation::Addresses, false) => "Answered by",
            (Relation::Because, true) => "Rests on",
            (Relation::Because, false) => "Basis for",
            (Relation::Supports, true) => "Supports",
            (Relation::Supports, false) => "Supported by",
            (Relation::Opposes, true) => "Opposes",
            (Relation::Opposes, false) => "Opposed by",
            (Relation::Supersedes, true) => "Replaces",
            (Relation::Supersedes, false) => "Replaced by",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub status: Status,
    pub domain: String,
    pub project: Option<String>,
    pub sensitive: bool,
    pub issues: Vec<String>,
    pub prs: Vec<String>,
    pub source: Option<String>,
    pub source_date: Option<String>,
    /// After this day a decision is read as a question again.
    pub review_by: Option<String>,
    /// What `krang node confirm` asks for, so that a node edited since it
    /// was read cannot be confirmed unread.
    pub version: u64,
    pub links: Vec<(Relation, String)>,
}

impl Node {
    pub fn side(&self) -> Side {
        match self.domain == CODE_DOMAIN {
            true => Side::Code,
            false => Side::Chat,
        }
    }

    /// The heading the node is listed under: its project, or its domain
    /// when it belongs to none.
    pub fn group(&self) -> &str {
        self.project.as_deref().unwrap_or(&self.domain)
    }
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    sensitivity: Option<String>,
    #[serde(default)]
    issues: Vec<String>,
    #[serde(default)]
    prs: Vec<String>,
    #[serde(default)]
    source_ref: Option<String>,
    #[serde(default)]
    source_date: Option<String>,
    #[serde(default)]
    review_by: Option<String>,
    #[serde(default)]
    version: u64,
    #[serde(default)]
    addresses: Vec<String>,
    #[serde(default)]
    supports: Vec<String>,
    #[serde(default)]
    opposes: Vec<String>,
    #[serde(default)]
    because: Vec<String>,
    #[serde(default)]
    supersedes: Option<String>,
}

impl From<Raw> for Node {
    fn from(raw: Raw) -> Self {
        let lists = [
            (Relation::Addresses, raw.addresses),
            (Relation::Because, raw.because),
            (Relation::Supports, raw.supports),
            (Relation::Opposes, raw.opposes),
            (Relation::Supersedes, raw.supersedes.into_iter().collect()),
        ];
        let links = lists
            .into_iter()
            .flat_map(|(relation, ids)| ids.into_iter().map(move |id| (relation, id)))
            .collect();
        Self {
            kind: Kind::of(&raw.kind),
            status: Status::of(&raw.status),
            // No mark reads as sensitive, the tracker's own rule.
            sensitive: raw.sensitivity.as_deref() != Some("normal"),
            id: raw.id,
            title: raw.title,
            text: raw.text,
            domain: raw.domain,
            project: raw.project.filter(|project| !project.is_empty()),
            issues: raw.issues,
            prs: raw.prs,
            source: raw.source_ref.filter(|source| !source.is_empty()),
            source_date: raw.source_date,
            review_by: raw.review_by,
            version: raw.version,
            links,
        }
    }
}

/// Reads what `krang node ls --json` printed.
pub fn parse(output: &str) -> Result<Vec<Node>, String> {
    serde_json::from_str::<Vec<Raw>>(output)
        .map(|nodes| nodes.into_iter().map(Node::from).collect())
        .map_err(|error| format!("krang node ls printed something else: {error}"))
}

/// Asks `krang` for the nodes. It blocks, so call it off the window's
/// thread.
pub fn fetch(program: &Path) -> Result<Vec<Node>, String> {
    let output = Command::new(program)
        .args(["node", "ls", "--json", "--limit", &LIMIT.to_string()])
        .output()
        .map_err(|error| format!("start {}: {error}", program.display()))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(
            match said.lines().map(str::trim).find(|line| !line.is_empty()) {
                // An older tracker has no nodes and prints how it is used.
                Some(line) if line.starts_with("Usage") => {
                    String::from("this krang has no `node` command; update it")
                }
                Some(line) => line.to_string(),
                None => format!("krang node ls failed with {}", output.status),
            },
        );
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

/// What is missing from the argument around a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    /// A question that no standing claim or decision answers.
    Unanswered,
    /// A claim that no standing evidence supports.
    Unsupported,
    /// A claim that standing evidence opposes.
    Contested,
    /// A decision that names no claim it rests on.
    Unreasoned,
    /// A decision past the day it was to be looked at again.
    ReviewDue,
}

impl Gap {
    pub fn label(self) -> &'static str {
        match self {
            Gap::Unanswered => "no answer yet",
            Gap::Unsupported => "no evidence",
            Gap::Contested => "contested",
            Gap::Unreasoned => "no reason given",
            Gap::ReviewDue => "review due",
        }
    }
}

/// One end of a link, seen from the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    pub relation: Relation,
    /// Whether the node looked from holds the link.
    pub outward: bool,
    pub id: String,
}

/// The nodes with their links read both ways.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    nodes: Vec<Node>,
    at: HashMap<String, usize>,
    near: HashMap<String, Vec<Near>>,
}

impl Graph {
    pub fn new(nodes: Vec<Node>) -> Self {
        let at = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id.clone(), index))
            .collect();
        let mut near: HashMap<String, Vec<Near>> = HashMap::new();
        for node in &nodes {
            for (relation, to) in &node.links {
                let mut end = |from: &str, outward, id: &str| {
                    near.entry(from.to_string()).or_default().push(Near {
                        relation: *relation,
                        outward,
                        id: id.to_string(),
                    });
                };
                end(&node.id, true, to);
                end(to, false, &node.id);
            }
        }
        for ends in near.values_mut() {
            ends.sort_by(|a, b| {
                (a.relation, !a.outward, &a.id).cmp(&(b.relation, !b.outward, &b.id))
            });
        }
        Self { nodes, at, near }
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn get(&self, id: &str) -> Option<&Node> {
        self.at.get(id).map(|index| &self.nodes[*index])
    }

    /// The links of a node, its own first within each relation. One may
    /// lead to a node the list does not hold.
    pub fn near(&self, id: &str) -> &[Near] {
        self.near.get(id).map_or(&[], Vec::as_slice)
    }

    /// Whether a link of this node leads to the other side.
    pub fn crosses(&self, node: &Node) -> bool {
        self.near(&node.id)
            .iter()
            .filter_map(|near| self.get(&near.id))
            .any(|other| other.side() != node.side())
    }

    /// How many standing nodes point at this one with a relation.
    fn count(&self, node: &Node, relation: Relation) -> usize {
        self.near(&node.id)
            .iter()
            .filter(|near| near.relation == relation && !near.outward)
            .filter_map(|near| self.get(&near.id))
            .filter(|other| other.status.stands())
            .count()
    }

    fn has(&self, node: &Node, relation: Relation) -> bool {
        self.count(node, relation) > 0
    }

    /// The evidence for and against a claim. Two counts and never one
    /// score: a score would hide that a claim is contested.
    pub fn weight(&self, node: &Node) -> Option<(usize, usize)> {
        (node.kind == Kind::Claim).then(|| {
            (
                self.count(node, Relation::Supports),
                self.count(node, Relation::Opposes),
            )
        })
    }

    /// What is missing around a node, on a day written `YYYY-MM-DD`. A
    /// rejected or replaced node is out of the argument and misses nothing.
    pub fn gaps(&self, node: &Node, today: &str) -> Vec<Gap> {
        if !node.status.stands() {
            return Vec::new();
        }
        let mut gaps = Vec::new();
        match node.kind {
            Kind::Question if !self.has(node, Relation::Addresses) => gaps.push(Gap::Unanswered),
            Kind::Claim => {
                if !self.has(node, Relation::Supports) {
                    gaps.push(Gap::Unsupported);
                }
                if self.has(node, Relation::Opposes) {
                    gaps.push(Gap::Contested);
                }
            }
            Kind::Decision => {
                let reasoned = node
                    .links
                    .iter()
                    .any(|(relation, _)| *relation == Relation::Because);
                if !reasoned {
                    gaps.push(Gap::Unreasoned);
                }
                if node.review_by.as_deref().is_some_and(|day| day < today) {
                    gaps.push(Gap::ReviewDue);
                }
            }
            _ => {}
        }
        gaps
    }

    /// The nodes to list, by group, and those of the other side that they
    /// link to.
    pub fn listed(&self, filter: &Filter, today: &str) -> Listing<'_> {
        let mut own: Vec<&Node> = self
            .nodes
            .iter()
            .filter(|node| filter.side.is_none_or(|side| side == node.side()))
            .filter(|node| self.passes(node, filter, today))
            .collect();
        own.sort_by(|a, b| (a.group(), a.kind, &a.id).cmp(&(b.group(), b.kind, &b.id)));
        let mut seen: HashSet<&str> = own.iter().map(|node| node.id.as_str()).collect();
        let mut across = Vec::new();
        if let Some(side) = filter.side {
            for node in &own {
                for near in self.near(&node.id) {
                    let Some(other) = self.get(&near.id) else {
                        continue;
                    };
                    if other.side() != side && seen.insert(&other.id) {
                        across.push(other);
                    }
                }
            }
        }
        Listing { own, across }
    }

    fn passes(&self, node: &Node, filter: &Filter, today: &str) -> bool {
        filter.kind.is_none_or(|kind| kind == node.kind)
            && filter
                .group
                .as_deref()
                .is_none_or(|group| group == node.group())
            && match filter.show {
                Show::Standing => node.status.stands(),
                Show::Gaps => !self.gaps(node, today).is_empty(),
                Show::Proposed => node.status == Status::Proposed,
                Show::Confirmed => node.status == Status::Confirmed,
                Show::Crossing => node.status.stands() && self.crosses(node),
                Show::Dropped => !node.status.stands(),
            }
    }

    /// Every group on a side, in order, for the list of projects to pick.
    pub fn groups(&self, side: Option<Side>) -> Vec<String> {
        let mut groups: Vec<String> = self
            .nodes
            .iter()
            .filter(|node| side.is_none_or(|side| side == node.side()))
            .map(|node| node.group().to_string())
            .collect();
        groups.sort();
        groups.dedup();
        groups
    }
}

/// Which nodes to list, beside their side, kind and project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    /// Proposed and confirmed.
    #[default]
    Standing,
    Gaps,
    Proposed,
    Confirmed,
    /// Linked to a node of the other side.
    Crossing,
    /// Rejected and replaced.
    Dropped,
}

impl Show {
    pub const ALL: [Show; 6] = [
        Show::Standing,
        Show::Gaps,
        Show::Proposed,
        Show::Confirmed,
        Show::Crossing,
        Show::Dropped,
    ];
}

impl fmt::Display for Show {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Show::Standing => "Current",
            Show::Gaps => "Needs work",
            Show::Proposed => "To confirm",
            Show::Confirmed => "Confirmed",
            Show::Crossing => "Crosses sides",
            Show::Dropped => "Rejected or replaced",
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    /// None is both sides.
    pub side: Option<Side>,
    pub group: Option<String>,
    pub kind: Option<Kind>,
    pub show: Show,
}

#[derive(Debug, Default)]
pub struct Listing<'a> {
    pub own: Vec<&'a Node>,
    pub across: Vec<&'a Node>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-03-02";

    const LISTING: &str = r#"[
      {"id":"q1","kind":"question","title":"Which model reads tide tables best?","status":"confirmed",
       "domain":"engineering","project":"tide-times","sensitivity":"normal","version":2},
      {"id":"c1","kind":"claim","title":"The small model is good enough.","status":"proposed",
       "domain":"engineering","project":"tide-times","sensitivity":"normal","addresses":["q1"],"version":1},
      {"id":"e1","kind":"evidence","title":"It read 48 of 50 tables.","status":"proposed",
       "domain":"engineering","project":"demo-api","sensitivity":"normal","supports":["c1"],
       "source_ref":"https://example.org/run/1","source_date":"2026-03-01","version":1},
      {"id":"e2","kind":"evidence","title":"It failed on scanned tables.","status":"rejected",
       "domain":"engineering","project":"demo-api","opposes":["c1"],"version":1},
      {"id":"d1","kind":"decision","title":"Launch the tide app in spring.","status":"confirmed",
       "domain":"business","because":["c1"],"review_by":"2026-03-01","version":3},
      {"id":"c2","kind":"claim","title":"People check tides at breakfast.","status":"proposed",
       "domain":"sailing","project":null,"version":1},
      {"id":"x1","kind":"hunch","title":"Something newer.","status":"certain","domain":"business",
       "addresses":["gone"]}
    ]"#;

    fn graph() -> Graph {
        Graph::new(parse(LISTING).unwrap_or_else(|error| panic!("{error}")))
    }

    fn node<'a>(graph: &'a Graph, id: &str) -> &'a Node {
        graph.get(id).unwrap_or_else(|| panic!("no node {id}"))
    }

    fn ids(nodes: &[&Node]) -> Vec<String> {
        nodes.iter().map(|node| node.id.clone()).collect()
    }

    #[test]
    fn a_domain_picks_the_side_and_an_unknown_one_is_private() {
        let graph = graph();
        assert_eq!(node(&graph, "q1").side(), Side::Code);
        assert_eq!(node(&graph, "d1").side(), Side::Chat);
        assert_eq!(node(&graph, "c2").side(), Side::Chat);
    }

    #[test]
    fn unknown_words_never_make_a_node_the_owners_or_shareable() {
        let graph = graph();
        let odd = node(&graph, "x1");
        assert_eq!((odd.kind, odd.status), (Kind::Other, Status::Proposed));
        assert!(odd.sensitive);
        assert!(!node(&graph, "q1").sensitive);
    }

    #[test]
    fn links_are_read_from_both_ends_and_may_lead_nowhere() {
        let graph = graph();
        let seen: Vec<(&str, &str)> = graph
            .near("c1")
            .iter()
            .map(|near| (near.relation.words(near.outward), near.id.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("Answers", "q1"),
                ("Basis for", "d1"),
                ("Supported by", "e1"),
                ("Opposed by", "e2"),
            ]
        );
        assert_eq!(graph.near("x1").len(), 1);
        assert!(graph.get("gone").is_none());
    }

    #[test]
    fn gaps_count_only_links_from_nodes_that_stand() {
        let graph = graph();
        let gaps = |id| graph.gaps(node(&graph, id), TODAY);
        assert_eq!(gaps("q1"), []);
        // Its only opposing evidence was rejected.
        assert_eq!(gaps("c1"), []);
        assert_eq!(graph.weight(node(&graph, "c1")), Some((1, 0)));
        assert_eq!(graph.weight(node(&graph, "q1")), None);
        assert_eq!(gaps("c2"), [Gap::Unsupported]);
        assert_eq!(gaps("d1"), [Gap::ReviewDue]);
        assert_eq!(gaps("e2"), []);
        let on_the_day = graph.gaps(node(&graph, "d1"), "2026-03-01");
        assert_eq!(on_the_day, []);
    }

    #[test]
    fn a_side_lists_its_own_nodes_and_what_they_link_to_across() {
        let graph = graph();
        let code = graph.listed(
            &Filter {
                side: Some(Side::Code),
                ..Filter::default()
            },
            TODAY,
        );
        assert_eq!(ids(&code.own), ["e1", "q1", "c1"]);
        assert_eq!(ids(&code.across), ["d1"]);
        let chat = graph.listed(
            &Filter {
                side: Some(Side::Chat),
                ..Filter::default()
            },
            TODAY,
        );
        assert_eq!(ids(&chat.own), ["d1", "x1", "c2"]);
        assert_eq!(ids(&chat.across), ["c1"]);
        let both = graph.listed(&Filter::default(), TODAY);
        assert_eq!((both.own.len(), both.across.len()), (6, 0));
    }

    #[test]
    fn each_filter_keeps_what_it_names() {
        let graph = graph();
        let show = |show| {
            let filter = Filter {
                show,
                ..Filter::default()
            };
            ids(&graph.listed(&filter, TODAY).own)
        };
        assert_eq!(show(Show::Gaps), ["d1", "c2"]);
        assert_eq!(show(Show::Crossing), ["d1", "c1"]);
        assert_eq!(show(Show::Dropped), ["e2"]);
        assert_eq!(show(Show::Confirmed), ["d1", "q1"]);
        let filter = Filter {
            group: Some(String::from("tide-times")),
            kind: Some(Kind::Claim),
            ..Filter::default()
        };
        assert_eq!(ids(&graph.listed(&filter, TODAY).own), ["c1"]);
        assert_eq!(graph.groups(Some(Side::Code)), ["demo-api", "tide-times"]);
    }

    #[test]
    fn a_plain_line_is_an_error_and_an_empty_list_is_not() {
        assert!(parse("No nodes.").is_err());
        assert_eq!(parse("[]"), Ok(Vec::new()));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_command_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("krang-nodes-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let program = dir.join("krang");
        let answer = |script: &str| {
            let _ = std::fs::write(&program, script);
            let _ = std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755));
            fetch(&program)
        };
        let missing = answer("#!/bin/sh\necho 'not_found: no work directory' >&2\nexit 1\n");
        assert_eq!(missing, Err(String::from("not_found: no work directory")));
        let old = answer("#!/bin/sh\necho 'Usage: krang <command>' >&2\nexit 1\n");
        assert!(old.is_err_and(|why| why.contains("update it")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
