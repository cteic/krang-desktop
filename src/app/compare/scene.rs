//! The self-test's hand on the Compare pane, for pictures. Every answer,
//! figure and set here is made up. `compare` shows three answers side by
//! side, `compare-local` a prompt kept on this Mac with the hosted agents
//! greyed out, and `compare-eval` an eval set's table of results.

use std::time::Duration;

use iced::Task;
use iced::widget::text_editor;

use super::super::selftest::Step;
use super::super::{App, Body, Message, Pinned};
use super::{ComparePane, Page};
use crate::chat::Agent;
use crate::chat::event::Usage;
use crate::chat::harness::Endpoints;
use crate::compare::{Answer, Case, Cell, Check, EvalRun, EvalSet, Record, Run, Verdict};

const PROMPT: &str = "Write a Rust function that reads a tide table row such as \"2026-03-14 04:12 4.6m\" and gives back the time and the height.";

pub fn show(app: &mut App, show: &str, number: u32) -> Task<Message> {
    let found = app
        .panes
        .iter_mut()
        .find_map(|(_, pane)| match &mut pane.body {
            Body::Compare(compare) => Some(compare),
            _ => None,
        });
    let Some(pane) = found else {
        let wait = tokio::time::sleep(Duration::from_millis(200));
        return Task::batch([
            Task::done(Message::Pinned(Pinned::Compare)),
            Task::perform(wait, move |()| Message::SelfTest(Step::Show(number))),
        ]);
    };
    pane.pose(show);
    Task::none()
}

fn answer(agent: Agent, model: Option<&str>, text: &str, ms: u64, usage: Usage) -> Answer {
    Answer {
        agent,
        model: model.map(String::from),
        text: String::from(text),
        elapsed_ms: Some(ms),
        usage,
        failed: None,
        score: None,
    }
}

fn runs() -> Vec<Record> {
    let earlier = [
        (
            "run-b",
            "Explain the difference between a mutex and a channel",
            vec![Agent::Claude, Agent::Codex],
        ),
        (
            "run-c",
            "Name three ways to make a tide chart easier to read",
            vec![Agent::Codex, Agent::Local, Agent::Qwen],
        ),
    ];
    earlier
        .into_iter()
        .map(|(id, prompt, agents)| {
            Record::Prompt(Run {
                id: String::from(id),
                created: 1,
                prompt: String::from(prompt),
                local_only: agents.iter().all(|agent| agent.runs_locally()),
                answers: agents
                    .into_iter()
                    .map(|agent| Answer::new(agent, None))
                    .collect(),
                best: None,
            })
        })
        .collect()
}

fn sets() -> Vec<EvalSet> {
    let case = |name: &str, prompt: &str, checks: &[&str]| Case {
        name: String::from(name),
        prompt: String::from(prompt),
        checks: checks
            .iter()
            .filter_map(|line| Check::parse(line).ok())
            .collect(),
    };
    vec![
        EvalSet {
            id: String::from("set-tides"),
            name: String::from("Tide tables"),
            local_only: false,
            cases: vec![
                case(
                    "High water",
                    "When is high water if low water is at 04:12?",
                    &["contains 10:"],
                ),
                case(
                    "Parse a row",
                    "Parse \"2026-03-14 04:12 4.6m\" into time and height.",
                    &["contains 4.6", "pattern \\b04:12\\b"],
                ),
                case(
                    "Count rows",
                    "How many rows has a day with four tides? Answer with a number.",
                    &["command grep -qx 4 answer.txt"],
                ),
            ],
        },
        EvalSet {
            id: String::from("set-notes"),
            name: String::from("Private notes"),
            local_only: true,
            cases: vec![case(
                "Summary",
                "Sum up the notes in one line.",
                &["pattern ^.{1,120}$"],
            )],
        },
    ]
}

fn eval() -> EvalRun {
    let set = &sets()[0];
    let agents = [
        (Agent::Claude, Some(String::from("sonnet"))),
        (Agent::Codex, None),
        (Agent::Local, Some(String::from("qwen3:8b"))),
    ];
    let mut eval = EvalRun::new(set, &agents);
    eval.id = String::from("eval-a");
    let verdicts = [
        [
            Verdict::Pass,
            Verdict::Pass,
            Verdict::Fail(String::from("It does not contain \"10:\".")),
        ],
        [Verdict::Pass, Verdict::Pass, Verdict::Pass],
        [
            Verdict::Pass,
            Verdict::Fail(String::from("`grep -qx 4 answer.txt` exited with code 1.")),
            Verdict::Pass,
        ],
    ];
    let times = [
        [6_200, 9_800, 14_100],
        [7_900, 8_300, 21_600],
        [5_100, 6_700, 12_400],
    ];
    for (case, row) in eval.cells.iter_mut().enumerate() {
        for (agent, cell) in row.iter_mut().enumerate() {
            *cell = Cell {
                answer: Answer {
                    elapsed_ms: Some(times[case][agent]),
                    ..cell.answer.clone()
                },
                verdict: verdicts[case][agent].clone(),
            };
        }
    }
    eval
}

impl ComparePane {
    /// Puts the pane in a made-up state for a picture.
    fn pose(&mut self, show: &str) {
        self.available = vec![
            Agent::Claude,
            Agent::Codex,
            Agent::Qwen,
            Agent::OpenCode,
            Agent::Local,
        ];
        self.endpoints = Endpoints::default();
        self.models = vec![
            (Agent::Claude, Some(String::from("sonnet"))),
            (Agent::Local, Some(String::from("qwen3:8b"))),
        ];
        self.prompt = text_editor::Content::with_text(PROMPT);
        self.past = runs();
        self.sets = sets();
        match show {
            "compare-local" => {
                self.local_only = true;
                self.picked = vec![Agent::Qwen, Agent::Local];
                self.run = None;
                self.past.clear();
            }
            "compare-eval" => {
                self.page = Page::Evals;
                self.picked = vec![Agent::Claude, Agent::Codex, Agent::Local];
                self.set = Some(String::from("set-tides"));
                self.eval = Some(eval());
                self.past.insert(0, Record::Eval(eval()));
            }
            _ => {
                self.picked = vec![Agent::Claude, Agent::Codex, Agent::Local];
                let claude = Usage {
                    cost_usd: Some(0.0213),
                    input_tokens: Some(1840),
                    output_tokens: Some(312),
                };
                let codex = Usage {
                    cost_usd: None,
                    input_tokens: Some(2210),
                    output_tokens: Some(402),
                };
                let mut answers = vec![
                    answer(
                        Agent::Claude,
                        Some("sonnet"),
                        "Split the row on spaces, parse the date and time together with chrono, and strip the trailing m before parsing the height as f32. Return None for a row with fewer than three parts.",
                        8_420,
                        claude,
                    ),
                    answer(
                        Agent::Codex,
                        None,
                        "Use split_whitespace, then NaiveDateTime::parse_from_str on the first two parts with \"%Y-%m-%d %H:%M\". The height is the third part without its unit.",
                        11_050,
                        codex,
                    ),
                    answer(
                        Agent::Local,
                        Some("qwen3:8b"),
                        "Read the three fields, join the first two as the time, and parse the last as a number after removing the m.",
                        23_700,
                        Usage::default(),
                    ),
                ];
                answers[0].score = Some(4);
                answers[1].score = Some(3);
                answers[2].score = Some(2);
                let run = Run {
                    id: String::from("run-a"),
                    created: 2,
                    prompt: String::from(PROMPT),
                    local_only: false,
                    answers,
                    best: Some(0),
                };
                self.past.insert(0, Record::Prompt(run.clone()));
                self.run = Some(run);
            }
        }
    }
}
