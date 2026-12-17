//! Comparing agents: one prompt sent to two to four agents at once, and
//! eval sets whose cases check each agent's answer. Nothing here draws or
//! keeps a window; the pane is `src/app/compare.rs`. See `docs/compare.md`.

pub mod check;
pub mod launch;
pub mod store;

use serde::{Deserialize, Serialize};

use crate::chat::Agent;
use crate::chat::event::Usage;
use crate::chat::harness::Endpoints;

/// The fewest agents a comparison takes.
pub const LEAST: usize = 2;
/// The most agents a comparison takes, so each column stays readable.
pub const MOST: usize = 4;

/// Why `agent` may not be sent a prompt that is kept on this Mac, or None
/// when it may. This is the one guard: the list greys an agent out by it,
/// and a run asks it again just before anything starts.
pub fn kept_out(
    agent: Agent,
    model: Option<&str>,
    local_only: bool,
    endpoints: &Endpoints,
) -> Option<String> {
    if !local_only {
        return None;
    }
    crate::chat::stay::refusal(agent, model, endpoints)
        .map(|why| format!("Kept on this Mac. {why}"))
}

/// One agent's answer to one prompt, as its own output gave it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Answer {
    pub agent: Agent,
    /// The model asked for, or None for the agent's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub text: String,
    /// Wall time from start to exit. None while it runs, or when it never
    /// started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    /// What the agent's own output said the turn used. Empty when it said
    /// nothing: no figure is ever worked out here.
    #[serde(default)]
    pub usage: Usage,
    /// Why the run failed, or why it never started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    /// The person's score, 1 to 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<u8>,
}

impl Answer {
    pub fn new(agent: Agent, model: Option<String>) -> Self {
        Self {
            agent,
            model,
            ..Self::default()
        }
    }

    /// The model's name for a column: the one asked for, or the default.
    pub fn model_words(&self) -> String {
        match &self.model {
            Some(model) => model.clone(),
            None => String::from("default model"),
        }
    }
}

/// Wall time, as `4.2 s` or `1 min 05 s`.
pub fn time_words(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => format!("{}.{} s", seconds, ms % 1000 / 100),
        _ => format!("{} min {:02} s", seconds / 60, seconds % 60),
    }
}

/// The cost the agent reported, or that it reported none.
pub fn cost_words(usage: &Usage) -> String {
    match usage.cost_usd {
        Some(cost) => format!("${cost:.4}"),
        None => String::from("cost not reported"),
    }
}

/// The tokens the agent reported, or that it reported none.
pub fn token_words(usage: &Usage) -> String {
    let part = |count: Option<u64>, side: &str| match count {
        Some(count) => format!("{count} {side}"),
        None => format!("{side} not reported"),
    };
    match (usage.input_tokens, usage.output_tokens) {
        (None, None) => String::from("tokens not reported"),
        (input, output) => format!("{}, {}", part(input, "in"), part(output, "out")),
    }
}

/// One prompt and the answers to it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub created: u64,
    pub prompt: String,
    #[serde(default)]
    pub local_only: bool,
    pub answers: Vec<Answer>,
    /// The answer the person picked as best, by its place in `answers`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best: Option<usize>,
}

/// One thing an answer must do to pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Check {
    /// The answer holds this text, letter for letter.
    Contains { text: String },
    /// The answer matches this regular expression somewhere.
    Pattern { pattern: String },
    /// This shell command exits 0 in a new folder that holds the answer
    /// as `answer.txt`. It runs only once the person has said yes to the
    /// eval set as it is.
    Command { command: String },
}

impl Check {
    /// The check as one line, as it is typed: `contains 42`.
    pub fn line(&self) -> String {
        match self {
            Check::Contains { text } => format!("contains {text}"),
            Check::Pattern { pattern } => format!("pattern {pattern}"),
            Check::Command { command } => format!("command {command}"),
        }
    }

    /// Reads a typed line, such as `pattern ^fn main`. The first word says
    /// which check; the rest of the line is its text.
    pub fn parse(line: &str) -> Result<Check, String> {
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim().to_string();
        if rest.is_empty() {
            return Err(format!(
                "\"{line}\" needs a word and then its text, such as: contains 42"
            ));
        }
        match word {
            "contains" => Ok(Check::Contains { text: rest }),
            "pattern" => match regex::Regex::new(&rest) {
                Ok(_) => Ok(Check::Pattern { pattern: rest }),
                Err(error) => Err(format!("The pattern {rest} is not valid: {error}")),
            },
            "command" => Ok(Check::Command { command: rest }),
            other => Err(format!(
                "\"{other}\" is not a check. Use contains, pattern or command."
            )),
        }
    }
}

/// A prompt and what its answer must do.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Case {
    pub name: String,
    pub prompt: String,
    #[serde(default)]
    pub checks: Vec<Check>,
}

/// A saved list of cases, run on each ticked agent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EvalSet {
    pub id: String,
    pub name: String,
    /// Its prompts go only to agents whose model runs on this Mac.
    #[serde(default)]
    pub local_only: bool,
    #[serde(default)]
    pub cases: Vec<Case>,
}

impl EvalSet {
    /// Every command the set would run, in order.
    pub fn commands(&self) -> Vec<&str> {
        self.cases
            .iter()
            .flat_map(|case| &case.checks)
            .filter_map(|check| match check {
                Check::Command { command } => Some(command.as_str()),
                _ => None,
            })
            .collect()
    }

    /// A short name for the set exactly as it is: any change to a case, a
    /// check or the local-only mark gives another. FNV-1a over its JSON,
    /// which stays the same from one build to the next.
    pub fn fingerprint(&self) -> String {
        let json =
            serde_json::to_vec(&(&self.name, self.local_only, &self.cases)).unwrap_or_default();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in json {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    /// Whether the person must say yes before the set runs: it has a
    /// command, and this version of it was never confirmed.
    pub fn needs_yes(&self, confirmed: &[String]) -> bool {
        !self.commands().is_empty() && !confirmed.contains(&self.fingerprint())
    }
}

/// How one answer did against its case.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "verdict", content = "why", rename_all = "kebab-case")]
pub enum Verdict {
    /// Not judged yet: the answer is still coming, or its checks run.
    #[default]
    Waiting,
    Pass,
    Fail(String),
    /// A check could not be made, such as a command that was not allowed.
    NotRun(String),
}

impl Verdict {
    pub fn word(&self) -> &'static str {
        match self {
            Verdict::Waiting => "…",
            Verdict::Pass => "pass",
            Verdict::Fail(_) => "fail",
            Verdict::NotRun(_) => "not run",
        }
    }
}

/// One case on one agent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Cell {
    pub answer: Answer,
    #[serde(default)]
    pub verdict: Verdict,
}

/// An eval set run on some agents. `cells[case][agent]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EvalRun {
    pub id: String,
    pub created: u64,
    pub set_id: String,
    pub set_name: String,
    #[serde(default)]
    pub local_only: bool,
    pub agents: Vec<Agent>,
    pub cases: Vec<Case>,
    pub cells: Vec<Vec<Cell>>,
}

impl EvalRun {
    /// A run with every cell waiting.
    pub fn new(set: &EvalSet, agents: &[(Agent, Option<String>)]) -> Self {
        let row = || {
            agents
                .iter()
                .map(|(agent, model)| Cell {
                    answer: Answer::new(*agent, model.clone()),
                    verdict: Verdict::Waiting,
                })
                .collect()
        };
        Self {
            id: String::new(),
            created: 0,
            set_id: set.id.clone(),
            set_name: set.name.clone(),
            local_only: set.local_only,
            agents: agents.iter().map(|(agent, _)| *agent).collect(),
            cases: set.cases.clone(),
            cells: set.cases.iter().map(|_| row()).collect(),
        }
    }

    /// How many cases the agent in this place passed.
    pub fn passed(&self, agent: usize) -> usize {
        self.cells
            .iter()
            .filter(|row| {
                row.get(agent)
                    .is_some_and(|cell| cell.verdict == Verdict::Pass)
            })
            .count()
    }

    /// The middle wall time of the agent's answers, of those that ran.
    pub fn median_ms(&self, agent: usize) -> Option<u64> {
        let mut times: Vec<u64> = self
            .cells
            .iter()
            .filter_map(|row| row.get(agent)?.answer.elapsed_ms)
            .collect();
        median(&mut times)
    }

    /// Whether every cell has a verdict.
    pub fn finished(&self) -> bool {
        self.cells
            .iter()
            .flatten()
            .all(|cell| cell.verdict != Verdict::Waiting)
    }
}

/// The middle value, or the mean of the two middle ones.
pub fn median(values: &mut [u64]) -> Option<u64> {
    values.sort_unstable();
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[middle]),
        _ => Some((values[middle - 1] + values[middle]) / 2),
    }
}

/// What is kept of a comparison: a prompt run or an eval run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Record {
    Prompt(Run),
    Eval(EvalRun),
}

impl Record {
    pub fn id(&self) -> &str {
        match self {
            Record::Prompt(run) => &run.id,
            Record::Eval(run) => &run.id,
        }
    }

    pub fn created(&self) -> u64 {
        match self {
            Record::Prompt(run) => run.created,
            Record::Eval(run) => run.created,
        }
    }

    /// One line for the list of past runs.
    pub fn title(&self) -> String {
        match self {
            Record::Prompt(run) => {
                let first = run.prompt.lines().next().unwrap_or_default();
                crate::chat::event::one_line(first)
            }
            Record::Eval(run) => format!("Eval set: {}", run.set_name),
        }
    }

    pub fn agents(&self) -> Vec<Agent> {
        match self {
            Record::Prompt(run) => run.answers.iter().map(|answer| answer.agent).collect(),
            Record::Eval(run) => run.agents.clone(),
        }
    }

    pub fn local_only(&self) -> bool {
        match self {
            Record::Prompt(run) => run.local_only,
            Record::Eval(run) => run.local_only,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(checks: Vec<Check>) -> EvalSet {
        EvalSet {
            id: String::from("set-1"),
            name: String::from("Tide tables"),
            local_only: false,
            cases: vec![Case {
                name: String::from("high water"),
                prompt: String::from("When is high water?"),
                checks,
            }],
        }
    }

    #[test]
    fn a_prompt_kept_here_goes_only_to_an_agent_whose_model_is_here() {
        let endpoints = Endpoints::default();
        for agent in Agent::ALL {
            // Anything may go anywhere while the prompt is not kept here.
            assert_eq!(kept_out(agent, None, false, &endpoints), None);
            let here = crate::chat::harness::runs_here(agent, &endpoints);
            let out = kept_out(agent, None, true, &endpoints);
            assert_eq!(out.is_none(), here, "{agent:?}");
            if !agent.runs_locally() && agent != Agent::OpenCode {
                assert!(out.is_some_and(|why| why.starts_with("Kept on this Mac.")));
            }
        }
        // A model Ollama sends elsewhere is out even on a local agent.
        let cloud = kept_out(Agent::Local, Some("gpt-oss:120b-cloud"), true, &endpoints);
        assert!(cloud.is_some_and(|why| why.contains("cloud")));
    }

    #[test]
    fn figures_are_shown_only_as_the_agent_reported_them() {
        let none = Usage::default();
        assert_eq!(cost_words(&none), "cost not reported");
        assert_eq!(token_words(&none), "tokens not reported");
        let some = Usage {
            cost_usd: Some(0.012),
            input_tokens: Some(120),
            output_tokens: None,
        };
        assert_eq!(cost_words(&some), "$0.0120");
        assert_eq!(token_words(&some), "120 in, out not reported");
        assert_eq!(time_words(4_250), "4.2 s");
        assert_eq!(time_words(65_000), "1 min 05 s");
    }

    #[test]
    fn a_typed_check_reads_back_as_it_was_typed() {
        for line in [
            "contains 42",
            "pattern ^fn main",
            "command grep -q 42 answer.txt",
        ] {
            let check = Check::parse(line);
            assert_eq!(check.map(|check| check.line()).as_deref(), Ok(line));
        }
        assert!(Check::parse("contains").is_err());
        assert!(Check::parse("smells nice").is_err());
        assert!(Check::parse("pattern (").is_err_and(|why| why.contains("not valid")));
    }

    #[test]
    fn any_change_to_a_set_asks_again_before_a_command_runs() {
        let plain = set(vec![Check::Contains {
            text: String::from("noon"),
        }]);
        assert!(!plain.needs_yes(&[]), "no command, so nothing to ask");
        let mut commands = set(vec![Check::Command {
            command: String::from("grep -q noon answer.txt"),
        }]);
        assert!(commands.needs_yes(&[]));
        let yes = vec![commands.fingerprint()];
        assert!(!commands.needs_yes(&yes));
        // The same set again gives the same name.
        assert_eq!(commands.fingerprint(), commands.clone().fingerprint());
        commands.cases[0].prompt.push('!');
        assert!(commands.needs_yes(&yes), "a changed prompt asks again");
        let mut marked = set(vec![Check::Command {
            command: String::from("grep -q noon answer.txt"),
        }]);
        marked.local_only = true;
        assert!(marked.needs_yes(&yes), "a changed mark asks again");
    }

    #[test]
    fn totals_and_the_middle_time_count_each_agent_apart() {
        let mut run = EvalRun::new(
            &set(Vec::new()),
            &[(Agent::Claude, None), (Agent::Codex, None)],
        );
        run.cases.push(Case::default());
        run.cells.push(run.cells[0].clone());
        run.cells[0][0].verdict = Verdict::Pass;
        run.cells[1][0].verdict = Verdict::Pass;
        run.cells[0][1].verdict = Verdict::Fail(String::from("no"));
        assert!(!run.finished());
        run.cells[1][1].verdict = Verdict::NotRun(String::from("asked"));
        assert!(run.finished());
        assert_eq!((run.passed(0), run.passed(1)), (2, 0));
        run.cells[0][0].answer.elapsed_ms = Some(1000);
        run.cells[1][0].answer.elapsed_ms = Some(3000);
        assert_eq!(run.median_ms(0), Some(2000));
        assert_eq!(run.median_ms(1), None);
        assert_eq!(median(&mut [5, 1, 9]), Some(5));
    }
}
