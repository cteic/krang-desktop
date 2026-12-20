//! Where the tokens went: each agent's tokens, through the models they ran
//! on, to the projects they were spent in. The drawing is in `ribbons`. This
//! file adds the turns up and puts the same flows in words and in a table.

use std::collections::BTreeMap;

use cteic_charts::sankey::{
    SankeyInput, SankeyLayout, SankeyLayoutOptions, SankeyLinkInput, SankeyNodeInput, layout_sankey,
};
use cteic_charts::sankey_marks::{SankeyMark, format_share, read_sankey_mark_with};
use iced::widget::{button, canvas, column, row};
use iced::{Element, Length, Padding};

use crate::chat::billing::KEY_LABEL;
use crate::shell::ledger::Entry;
use crate::shell::spend;
use crate::style::chart::Series;
use crate::style::{self, space};

use super::chart::line;
use super::ribbons::{self, Ribbons};
use super::{
    Message, UsageMessage, count, heading, label, meta, number, number_head, slot_of, thousands,
};

/// The most models, and the most projects, that get a node of their own.
/// One more than this is still drawn, so "other" never stands for one.
const MOST: usize = 7;
const OTHER_MODELS: (&str, &str) = ("model/other", "Other models");
const OTHER_PROJECTS: (&str, &str) = ("project/other", "Other projects");

#[derive(Debug, Clone, PartialEq)]
struct Sum {
    label: String,
    series: Series,
    tokens: u64,
}

type Sums = BTreeMap<String, Sum>;
type Links = BTreeMap<(String, String), u64>;

fn add(sums: &mut Sums, id: &str, label: String, series: Series, tokens: u64) {
    let sum = sums.entry(id.to_owned()).or_insert(Sum {
        label,
        series,
        tokens: 0,
    });
    sum.tokens += tokens;
}

/// Most tokens first. Equal sums stay in name order so a redraw is stable.
fn ranked(sums: Sums) -> Vec<(String, Sum)> {
    let mut ranked: Vec<(String, Sum)> = sums.into_iter().collect();
    ranked.sort_by(|(a_id, a), (b_id, b)| {
        (b.tokens, &a.label, a_id).cmp(&(a.tokens, &b.label, b_id))
    });
    ranked
}

/// The largest sums as they are, and the rest added up under `other`. The
/// map says which id each folded sum now goes by.
fn folded(sums: Sums, other: (&str, &str)) -> (Vec<(String, Sum)>, BTreeMap<String, String>) {
    let mut ranked = ranked(sums);
    let mut renamed = BTreeMap::new();
    if ranked.len() <= MOST + 1 {
        return (ranked, renamed);
    }
    let rest = ranked.split_off(MOST);
    let tokens = rest.iter().map(|(_, sum)| sum.tokens).sum();
    for (id, _) in rest {
        renamed.insert(id, other.0.to_owned());
    }
    let sum = Sum {
        label: other.1.to_owned(),
        series: Series::Plain,
        tokens,
    };
    ranked.push((other.0.to_owned(), sum));
    (ranked, renamed)
}

/// The flows of a set of turns, ready to lay out, and each node's colour.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flows {
    pub input: SankeyInput,
    series: Vec<(String, Series)>,
}

impl Flows {
    /// A node's colour. A ribbon takes the colour of the node it leaves.
    pub fn series(&self, node_id: &str) -> Series {
        let found = self.series.iter().find(|(id, _)| id == node_id);
        found.map_or(Series::Plain, |(_, series)| *series)
    }

    pub fn is_empty(&self) -> bool {
        self.input.links.is_empty()
    }
}

/// Adds up tokens in and out from agent to model, and from model to project.
/// A model belongs to one agent and takes its colour. Turns billed to an API
/// key are kept apart from the same agent's turns on a subscription.
pub fn flows(entries: &[&Entry], projects: &[String]) -> Flows {
    let (mut agents, mut models, mut places) = (Sums::new(), Sums::new(), Sums::new());
    let (mut chosen, mut spent) = (Links::new(), Links::new());
    for entry in entries {
        let usage = &entry.usage;
        let tokens = usage.input_tokens.unwrap_or(0) + usage.output_tokens.unwrap_or(0);
        let Some(slot) = slot_of(entry.agent).filter(|_| tokens > 0) else {
            continue;
        };
        let keyed = !entry.billing.is_login();
        let paid = if keyed {
            format!(", {KEY_LABEL}")
        } else {
            String::new()
        };
        let who = entry.agent.label();
        let series = Series::Agent(slot);
        let agent = format!("agent/{slot}/{keyed}");
        add(&mut agents, &agent, format!("{who}{paid}"), series, tokens);
        let asked = entry.model.as_deref();
        let model = format!("model/{slot}/{keyed}/{}", asked.unwrap_or_default());
        let name = match asked {
            Some(asked) => format!("{asked}{paid}"),
            None => format!("{who} default{paid}"),
        };
        add(&mut models, &model, name, series, tokens);
        let directory = entry.directory.as_deref();
        let place = format!("project/{}", spend::project_folder(directory, projects));
        let name = spend::project_of(directory, projects);
        add(&mut places, &place, name, Series::Plain, tokens);
        *chosen.entry((agent, model.clone())).or_default() += tokens;
        *spent.entry((model, place)).or_default() += tokens;
    }
    let (models, other_models) = folded(models, OTHER_MODELS);
    let (places, other_places) = folded(places, OTHER_PROJECTS);
    let now =
        |id: String, renamed: &BTreeMap<String, String>| renamed.get(&id).cloned().unwrap_or(id);
    let mut links = Links::new();
    for ((agent, model), tokens) in chosen {
        *links.entry((agent, now(model, &other_models))).or_default() += tokens;
    }
    for ((model, place), tokens) in spent {
        let ends = (now(model, &other_models), now(place, &other_places));
        *links.entry(ends).or_default() += tokens;
    }
    let columns = [ranked(agents), models, places];
    let mut flows = Flows::default();
    for (column, sums) in columns.into_iter().enumerate() {
        for (id, sum) in sums {
            let node = SankeyNodeInput::new(id.clone(), sum.label, column as i64);
            flows.input.nodes.push(node);
            flows.series.push((id, sum.series));
        }
    }
    let link = |((from, to), tokens): ((String, String), u64)| {
        SankeyLinkInput::new(from, to, tokens as f64)
    };
    flows.input.links = links.into_iter().map(link).collect();
    flows
}

/// A value as a whole number of tokens.
pub fn tokens(value: f64) -> String {
    thousands(value.round() as u64)
}

/// The flows at no size in particular, for reading the numbers from.
fn read(flows: &Flows) -> SankeyLayout {
    layout_sankey(&flows.input, &SankeyLayoutOptions::new(800.0, 400.0))
}

fn label_of<'a>(layout: &'a SankeyLayout, id: &'a str) -> &'a str {
    let node = layout.nodes.iter().rev().find(|node| node.id == id);
    node.map_or(id, |node| node.label.as_str())
}

/// The totals and the largest flow, as a sentence.
fn note(layout: &SankeyLayout) -> String {
    let in_column = |column: usize| {
        layout
            .nodes
            .iter()
            .filter(move |node| node.column == column)
    };
    let agents = count(in_column(0).count() as u64, "agent");
    let models = count(in_column(1).count() as u64, "model");
    let places = count(in_column(2).count() as u64, "project");
    let into_projects = layout.links.iter().filter(|link| {
        let target = layout.nodes.iter().find(|node| node.id == link.target);
        target.is_some_and(|node| node.column == 2)
    });
    let most = into_projects.max_by(|a, b| a.value.total_cmp(&b.value).then(b.id.cmp(&a.id)));
    let most = most.map(|link| {
        format!(
            " The most went from {} to {}: {} tokens.",
            label_of(layout, &link.source),
            label_of(layout, &link.target),
            tokens(link.value)
        )
    });
    format!(
        "{} tokens from {agents}, through {models}, to {places}. \
         A band is as thick as its tokens.{}",
        tokens(layout.total),
        most.unwrap_or_default()
    )
}

/// The flows of the chosen window as a drawing, with a sentence over it and
/// every flow in a table under it.
pub fn view<'a>(id: u64, flows: &'a Flows, shown: bool) -> Element<'a, Message> {
    let layout = read(flows);
    let drawing = canvas(Ribbons { flows });
    let drawing = drawing.width(Length::Fill).height(ribbons::HEIGHT);
    let words = if shown {
        "Hide the flows"
    } else {
        "Show the flows"
    };
    let toggle = button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::quiet)
        .on_press(Message::Usage(id, UsageMessage::Flows(!shown)));
    let mut body = column![
        heading("Where the tokens went", "tokens as each CLI reported"),
        meta(note(&layout)),
        drawing,
        row![toggle],
    ]
    .spacing(space::M);
    if shown {
        let names = vec![
            meta("From"),
            meta("To"),
            number_head("Tokens"),
            number_head("Share of where it came from"),
        ];
        let mut table = column![line(names)].spacing(space::S);
        for link in &layout.links {
            let mark = SankeyMark::Link(link.id.clone());
            let reading = read_sankey_mark_with(&layout, &mark, &tokens);
            let share = reading.and_then(|reading| reading.share);
            table = table.push(line(vec![
                label(label_of(&layout, &link.source).to_owned()).into(),
                label(label_of(&layout, &link.target).to_owned()).into(),
                number(tokens(link.value)),
                number(format_share(share)),
            ]));
        }
        body = body.push(table);
    }
    body.into()
}

#[cfg(test)]
pub(super) mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::chat::Agent;
    use crate::chat::billing::Billing;
    use crate::shell::spend::tests::turn;

    fn spent(agent: Agent, model: Option<&str>, project: &str, tokens: u64) -> Entry {
        let mut entry = turn(1_797_336_000, agent, tokens, 0, None);
        entry.model = model.map(str::to_owned);
        entry.directory = Some(format!("/Users/demo/src/{project}"));
        entry
    }

    /// Two agents, three models and two projects: 1,000 tokens in all.
    pub fn turns() -> Vec<Entry> {
        vec![
            spent(Agent::Claude, Some("opus"), "demo-api", 400),
            spent(Agent::Claude, Some("opus"), "tide-times", 100),
            spent(Agent::Claude, None, "demo-api", 200),
            spent(Agent::Codex, Some("gpt"), "tide-times", 250),
            spent(Agent::Codex, Some("gpt"), "tide-times", 50),
        ]
    }

    pub fn made(entries: &[Entry]) -> Flows {
        flows(&entries.iter().collect::<Vec<&Entry>>(), &[])
    }

    fn link(flows: &Flows, from: &str, to: &str) -> Option<f64> {
        let found = |link: &&SankeyLinkInput| link.source == from && link.target == to;
        flows.input.links.iter().find(found).map(|link| link.value)
    }

    #[test]
    fn turns_add_up_from_agent_to_model_to_project() {
        let flows = made(&turns());
        let labels: Vec<(&str, i64)> = flows
            .input
            .nodes
            .iter()
            .map(|node| (node.label.as_str(), node.column))
            .collect();
        // Each column has its largest first.
        let want = [
            ("Claude Code", 0),
            ("Codex", 0),
            ("opus", 1),
            ("gpt", 1),
            ("Claude Code default", 1),
            ("demo-api", 2),
            ("tide-times", 2),
        ];
        assert_eq!(labels, want);
        assert_eq!(
            link(&flows, "agent/0/false", "model/0/false/opus"),
            Some(500.0)
        );
        assert_eq!(link(&flows, "agent/0/false", "model/0/false/"), Some(200.0));
        assert_eq!(
            link(&flows, "agent/1/false", "model/1/false/gpt"),
            Some(300.0)
        );
        let place = "project//Users/demo/src/tide-times";
        assert_eq!(link(&flows, "model/1/false/gpt", place), Some(300.0));
        assert_eq!(link(&flows, "model/0/false/opus", place), Some(100.0));
        assert_eq!(flows.input.links.len(), 7);
        // A model has its agent's colour, and a project has none.
        assert_eq!(flows.series("model/1/false/gpt"), Series::Agent(1));
        assert_eq!(flows.series(place), Series::Plain);
        assert_eq!(read(&flows).total, 1000.0);
        assert_eq!(made(&turns()), flows);
    }

    #[test]
    fn a_turn_on_an_api_key_and_a_turn_with_no_tokens_are_kept_apart() {
        let mut entries = turns();
        entries[2].billing = Billing::Key;
        entries.push(spent(Agent::Claude, Some("opus"), "demo-api", 0));
        let flows = made(&entries);
        let keyed = format!("Claude Code, {KEY_LABEL}");
        assert!(flows.input.nodes.iter().any(|node| node.label == keyed));
        assert_eq!(link(&flows, "agent/0/true", "model/0/true/"), Some(200.0));
        assert_eq!(
            link(&flows, "agent/0/false", "model/0/false/opus"),
            Some(500.0)
        );
        assert!(made(&[]).is_empty());
        assert!(made(&entries[5..]).is_empty());
    }

    #[test]
    fn projects_past_the_eighth_are_added_up_as_other() {
        let project = |index: u64| spent(Agent::Claude, None, &format!("p{index}"), 100 - index);
        let eight: Vec<Entry> = (0..8).map(project).collect();
        let labels = |flows: &Flows| -> Vec<String> {
            let last = flows.input.nodes.iter().filter(|node| node.column == 2);
            last.map(|node| node.label.clone()).collect()
        };
        assert_eq!(labels(&made(&eight)).len(), 8);
        assert!(!labels(&made(&eight)).contains(&String::from("Other projects")));

        let ten: Vec<Entry> = (0..10).map(project).collect();
        let flows = made(&ten);
        let names = labels(&flows);
        assert_eq!(names.len(), 8);
        assert_eq!(names[..2], ["p0", "p1"]);
        assert_eq!(names[7], "Other projects");
        // p7, p8 and p9: 93, 92 and 91 tokens.
        assert_eq!(link(&flows, "model/0/false/", "project/other"), Some(276.0));
        assert_eq!(read(&flows).total, 955.0);
    }

    #[test]
    fn the_flows_are_said_in_words_and_in_a_table() {
        let flows = made(&turns());
        let mut ui = simulator(view(7, &flows, true));
        let note = "1,000 tokens from 2 agents, through 3 models, to 2 projects. \
                    A band is as thick as its tokens. \
                    The most went from opus to demo-api: 400 tokens.";
        assert!(ui.find(note).is_ok(), "the note is not shown");
        // Codex's 300 all went to tide-times, and 400 of opus's 500 to demo-api.
        for words in ["Share of where it came from", "300", "100.0%", "80.0%"] {
            assert!(ui.find(words).is_ok(), "{words} is not in the table");
        }
        assert!(ui.click("Hide the flows").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent[..],
            [Message::Usage(7, UsageMessage::Flows(false))]
        ));
        let mut hidden = simulator(view(7, &flows, false));
        assert!(hidden.find(note).is_ok());
        assert!(hidden.find("80.0%").is_err(), "the table is shown");
        assert!(hidden.find("Show the flows").is_ok());
    }
}
