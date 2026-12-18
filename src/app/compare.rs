//! The Compare pane: one prompt to two to four agents at once, answers
//! side by side as they stream, and eval sets whose checks are run on each
//! answer. The model is in `crate::compare`; see `docs/compare.md`.

pub(super) mod scene;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use iced::widget::text_editor;
use tokio::sync::mpsc::UnboundedSender;

use crate::chat::Agent;
use crate::chat::billing::{self, Billing};
use crate::chat::event::AgentEvent;
use crate::chat::harness::Endpoints;
use crate::chat::runner::{self, RunEvent, RunOutput};
use crate::chat::transcript::{Item, Status, Transcript};
use crate::compare::launch::{self, Start};
use crate::compare::{
    self as model, Answer, Case, Check, EvalRun, EvalSet, LEAST, MOST, Record, Run, Verdict, check,
    store,
};
use crate::shell::ledger;

use super::Message;

/// Which half of the pane is on show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Prompt,
    Evals,
}

#[derive(Debug, Clone)]
pub enum CompareMessage {
    Draft(text_editor::Action),
    /// Keep the prompt on this Mac, or let it go anywhere.
    Keep(bool),
    Tick(Agent, bool),
    /// The next model in the agent's list, for its next run.
    NextModel(Agent),
    Run,
    Stop,
    /// Pick the answer in this column as the best, or drop the pick.
    Best(usize),
    /// Score the answer in this column, 1 to 5. The same score again
    /// takes it away.
    Score(usize, u8),
    Show(Page),
    /// Open a kept run by its id.
    Reopen(String),
    /// Read the eval sets and the kept runs again.
    Refresh,
    PickSet(String),
    RunSet,
    /// Yes to the commands of the set that asked.
    Allow,
    Cancel,
    /// The verdicts on one case of an eval run, judged away from the window.
    Judged(String, usize, Arc<Vec<Verdict>>),
    SetName(String),
    NewSet,
    CasePrompt(String),
    CaseChecks(text_editor::Action),
    AddCase,
}

/// Where a running agent's answer goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Column(usize),
    Cell { case: usize, agent: usize },
}

/// An agent that runs now.
struct Live {
    run: u64,
    group: i32,
    began: Instant,
    billing: Billing,
    transcript: Transcript,
    target: Target,
}

/// A case whose answers are all in, waiting for its checks.
#[derive(Debug, Clone)]
pub struct Judging {
    pub eval: String,
    pub case: usize,
    pub checks: Case,
    pub answers: Vec<Answer>,
    pub allowed: bool,
}

pub struct ComparePane {
    state_dir: Option<PathBuf>,
    pub(super) page: Page,
    pub(super) prompt: text_editor::Content,
    pub(super) local_only: bool,
    /// The ticked agents, in the order the app lists agents.
    pub(super) picked: Vec<Agent>,
    models: Vec<(Agent, Option<String>)>,
    /// The agents installed on this Mac.
    pub(super) available: Vec<Agent>,
    /// Programs that stand in for agents. Only tests name any.
    pub(super) stand_ins: Vec<(Agent, PathBuf)>,
    /// Where each agent sends its requests, read when the pane opens and
    /// on Refresh, for greying agents out. A run reads them again.
    pub(super) endpoints: Endpoints,
    /// The prompt run on show, running or kept.
    pub(super) run: Option<Run>,
    /// The eval run on show, running or kept.
    pub(super) eval: Option<EvalRun>,
    /// The case of the eval run whose answers are coming.
    eval_case: usize,
    lives: Vec<Live>,
    next_run: u64,
    /// A case whose checks run away from the window.
    judging: Option<Judging>,
    pub(super) sets: Vec<EvalSet>,
    pub(super) set: Option<String>,
    /// The fingerprints of sets whose commands the person allowed.
    allowed: Vec<String>,
    /// The set whose commands wait for a yes.
    pub(super) asking: Option<String>,
    pub(super) past: Vec<Record>,
    /// What the last thing pressed did not do, and why.
    pub(super) notice: Option<String>,
    pub(super) set_name: String,
    pub(super) case_prompt: String,
    pub(super) case_checks: text_editor::Content,
}

/// The reply in a transcript: every message after the last prompt.
fn reply_of(transcript: &Transcript) -> (String, Option<String>) {
    let start = transcript
        .items
        .iter()
        .rposition(|item| matches!(item, Item::User { .. }))
        .map_or(0, |at| at + 1);
    let mut said = Vec::new();
    let mut errors = Vec::new();
    for item in &transcript.items[start..] {
        match item {
            Item::Assistant { text, .. } if !text.trim().is_empty() => said.push(text.trim()),
            Item::Error { text } => errors.push(text.trim()),
            _ => {}
        }
    }
    let failed = (transcript.status == Status::Error || !errors.is_empty())
        .then(|| errors.join("\n"))
        .map(|why| match why.is_empty() {
            true => String::from("The agent failed."),
            false => why,
        });
    (said.join("\n\n"), failed)
}

impl ComparePane {
    pub fn new(state_dir: Option<PathBuf>, available: Vec<Agent>) -> Self {
        let mut pane = Self {
            state_dir,
            page: Page::Prompt,
            prompt: text_editor::Content::new(),
            local_only: false,
            picked: Vec::new(),
            models: Vec::new(),
            available,
            stand_ins: Vec::new(),
            endpoints: Endpoints::default(),
            run: None,
            eval: None,
            eval_case: 0,
            lives: Vec::new(),
            next_run: 0,
            judging: None,
            sets: Vec::new(),
            set: None,
            allowed: Vec::new(),
            asking: None,
            past: Vec::new(),
            notice: None,
            set_name: String::new(),
            case_prompt: String::new(),
            case_checks: text_editor::Content::new(),
        };
        pane.reread();
        pane
    }

    /// Reads the settings, the eval sets and the kept runs again.
    fn reread(&mut self) {
        self.endpoints = Endpoints::read();
        if let Some(dir) = &self.state_dir {
            self.sets = store::sets(dir);
            self.allowed = store::allowed(dir);
            self.past = store::list(dir);
        }
    }

    pub fn is_running(&self) -> bool {
        !self.lives.is_empty() || self.judging.is_some()
    }

    /// The process groups of the agents that run, for quitting.
    pub fn groups(&self) -> Vec<i32> {
        self.lives.iter().map(|live| live.group).collect()
    }

    pub(super) fn installed(&self, agent: Agent) -> bool {
        self.available.contains(&agent) || self.stand_ins.iter().any(|(a, _)| *a == agent)
    }

    /// The model the agent will be asked for.
    pub(super) fn model_of(&self, agent: Agent) -> Option<String> {
        let chosen = self
            .models
            .iter()
            .find(|(known, _)| *known == agent)
            .and_then(|(_, model)| model.clone());
        match (chosen, agent) {
            (Some(model), _) => Some(model),
            (None, Agent::Local) => Some(crate::chat::local::configured_model()),
            (None, _) => None,
        }
    }

    pub(super) fn model_choices(&self, agent: Agent) -> Vec<String> {
        let mut choices = match agent {
            Agent::Local => {
                let listed = std::env::var(crate::chat::local::ENV_MODELS).ok();
                crate::chat::models_from(listed.as_deref(), &[])
            }
            _ => agent.models(),
        };
        if self.keeps_here() {
            choices.retain(|tag| !crate::chat::stay::cloud_tag(tag));
        }
        choices
    }

    /// Whether what runs next stays on this Mac: the prompt is marked so,
    /// or the eval set on show is.
    pub(super) fn keeps_here(&self) -> bool {
        let set = self.chosen_set().is_some_and(|set| set.local_only);
        self.local_only || (self.page == Page::Evals && set)
    }

    /// Why the agent is greyed out, or None when it may be ticked.
    pub(super) fn why_not(&self, agent: Agent) -> Option<String> {
        if !self.installed(agent) {
            return Some(String::from("Not installed."));
        }
        let model = self.model_of(agent);
        model::kept_out(agent, model.as_deref(), self.keeps_here(), &self.endpoints)
    }

    pub(super) fn chosen_set(&self) -> Option<&EvalSet> {
        let id = self.set.as_deref()?;
        self.sets.iter().find(|set| set.id == id)
    }

    /// The case of the open eval run whose checks run away from the
    /// window now, for a test to judge as the window's thread would.
    #[cfg(test)]
    pub fn judging(&self) -> Option<&Judging> {
        self.judging.as_ref()
    }

    pub fn status_note(&self) -> String {
        match (self.lives.len(), self.judging.is_some()) {
            (0, true) => String::from("Checking"),
            (0, false) => String::from(match self.page {
                Page::Prompt => "One prompt, side by side",
                Page::Evals => "Eval sets",
            }),
            (1, _) => String::from("1 agent running"),
            (count, _) => format!("{count} agents running"),
        }
    }

    pub fn update(
        &mut self,
        id: u64,
        message: CompareMessage,
        sender: &UnboundedSender<RunEvent>,
    ) -> Task<Message> {
        self.notice = None;
        match message {
            CompareMessage::Draft(action) => self.prompt.perform(action),
            CompareMessage::Keep(keep) if !self.is_running() => {
                self.local_only = keep;
                self.endpoints = Endpoints::read();
            }
            CompareMessage::Keep(_) => {
                self.notice = Some(String::from("Wait for the run to end, or stop it."));
            }
            CompareMessage::Tick(agent, true) => self.tick(agent),
            CompareMessage::Tick(agent, false) => self.picked.retain(|known| *known != agent),
            CompareMessage::NextModel(agent) => {
                let next = crate::chat::next_model(
                    self.models
                        .iter()
                        .find(|(known, _)| *known == agent)
                        .and_then(|(_, model)| model.as_deref()),
                    &self.model_choices(agent),
                );
                self.models.retain(|(known, _)| *known != agent);
                self.models.push((agent, next));
            }
            CompareMessage::Run => self.run_prompt(id, sender),
            CompareMessage::Stop => self.stop(),
            CompareMessage::Best(column) => {
                if let Some(run) = &mut self.run {
                    run.best = (run.best != Some(column)).then_some(column);
                }
                self.keep_run();
            }
            CompareMessage::Score(column, score) => {
                let answer = self
                    .run
                    .as_mut()
                    .and_then(|run| run.answers.get_mut(column));
                if let Some(answer) = answer {
                    answer.score = (answer.score != Some(score)).then_some(score);
                }
                self.keep_run();
            }
            CompareMessage::Show(page) => self.page = page,
            CompareMessage::Reopen(id) => self.reopen(&id),
            CompareMessage::Refresh => self.reread(),
            CompareMessage::PickSet(id) => {
                self.set = Some(id);
                self.asking = None;
            }
            CompareMessage::RunSet => return self.run_set(id, sender, false),
            CompareMessage::Allow => return self.run_set(id, sender, true),
            CompareMessage::Cancel => self.asking = None,
            CompareMessage::Judged(eval, case, verdicts) => {
                return self.judged(id, &eval, case, &verdicts, sender);
            }
            CompareMessage::SetName(name) => self.set_name = name,
            CompareMessage::NewSet => self.new_set(),
            CompareMessage::CasePrompt(prompt) => self.case_prompt = prompt,
            CompareMessage::CaseChecks(action) => self.case_checks.perform(action),
            CompareMessage::AddCase => self.add_case(),
        }
        Task::none()
    }

    fn tick(&mut self, agent: Agent) {
        if self.picked.contains(&agent) {
            return;
        }
        if let Some(why) = self.why_not(agent) {
            self.notice = Some(format!("{} cannot be ticked. {why}", agent.label()));
            return;
        }
        if self.picked.len() >= MOST {
            self.notice = Some(format!("At most {MOST} agents at once."));
            return;
        }
        self.picked.push(agent);
        let place = |agent: &Agent| Agent::ALL.iter().position(|known| known == agent);
        self.picked.sort_by_key(place);
    }

    /// Why a run cannot start now, or None when it can.
    pub(super) fn cannot_run(&self) -> Option<String> {
        if self.is_running() {
            return Some(String::from("A run is going. Stop it first."));
        }
        if self.picked.len() < LEAST {
            return Some(format!("Tick at least {LEAST} agents."));
        }
        if self.picked.len() > MOST {
            return Some(format!("Tick at most {MOST} agents."));
        }
        None
    }

    fn start(
        &mut self,
        agent: Agent,
        prompt: &str,
        local_only: bool,
        target: Target,
        id: u64,
        sender: &UnboundedSender<RunEvent>,
    ) -> Result<(), String> {
        self.next_run += 1;
        let run = self.next_run;
        let start = Start {
            agent,
            model: self.model_of(agent),
            local_only,
            folder: launch::folder(self.state_dir.as_deref()),
            stand_in: self
                .stand_ins
                .iter()
                .find(|(known, _)| *known == agent)
                .map(|(_, program)| program.clone()),
        };
        let started = launch::start(start, prompt, id, run, sender)?;
        let mut transcript = Transcript::default();
        transcript.send(String::from(prompt));
        self.lives.push(Live {
            run,
            group: started.group,
            began: Instant::now(),
            billing: started.billing,
            transcript,
            target,
        });
        Ok(())
    }

    fn run_prompt(&mut self, id: u64, sender: &UnboundedSender<RunEvent>) {
        let prompt = self.prompt.text().trim().to_string();
        if prompt.is_empty() {
            self.notice = Some(String::from("Type a prompt first."));
            return;
        }
        if let Some(why) = self.cannot_run() {
            self.notice = Some(why);
            return;
        }
        let local_only = self.local_only;
        let agents = self.picked.clone();
        self.run = Some(Run {
            id: store::new_id("run"),
            created: store::now_seconds(),
            prompt: prompt.clone(),
            local_only,
            answers: agents
                .iter()
                .map(|agent| Answer::new(*agent, self.model_of(*agent)))
                .collect(),
            best: None,
        });
        for (column, agent) in agents.into_iter().enumerate() {
            let target = Target::Column(column);
            if let Err(why) = self.start(agent, &prompt, local_only, target, id, sender)
                && let Some(answer) = self.answer_mut(target)
            {
                answer.failed = Some(why);
            }
        }
        if self.lives.is_empty() {
            self.keep_run();
        }
    }

    fn answer_mut(&mut self, target: Target) -> Option<&mut Answer> {
        match target {
            Target::Column(column) => self.run.as_mut()?.answers.get_mut(column),
            Target::Cell { case, agent } => self
                .eval
                .as_mut()?
                .cells
                .get_mut(case)?
                .get_mut(agent)
                .map(|cell| &mut cell.answer),
        }
    }

    /// Takes output from a run of this pane. Gives back work for the
    /// window when a case's checks must run away from it.
    pub fn receive(
        &mut self,
        id: u64,
        event: RunEvent,
        sender: &UnboundedSender<RunEvent>,
    ) -> Task<Message> {
        let Some(at) = self.lives.iter().position(|live| live.run == event.run) else {
            return Task::none();
        };
        let agent = self.answer_agent(self.lives[at].target);
        let model = agent.and_then(|agent| self.model_of(agent));
        let live = &mut self.lives[at];
        let mut ended = false;
        match event.output {
            RunOutput::Line(line) => {
                // As in a chat: a key in a run set to the login stops it
                // before the prompt reaches the model.
                if agent == Some(Agent::Claude)
                    && let Some(source) = billing::key_source(&line)
                    && let billing::Verdict::Stop(why) = billing::judge(live.billing, &source)
                {
                    runner::stop_group(live.group);
                    live.transcript.start_failed(why);
                    ended = true;
                } else if let Some(agent) = agent {
                    for agent_event in agent.parse_line(&line) {
                        if let AgentEvent::Done(usage) = &agent_event {
                            let seconds = live.began.elapsed().as_secs();
                            if let Some(dir) = &self.state_dir
                                && !usage.is_empty()
                            {
                                let entry = ledger::Entry::now(agent, model.clone(), None, *usage)
                                    .lasting(Some(seconds))
                                    .billed(live.billing);
                                let _ = ledger::append(dir, &entry);
                            }
                        }
                        live.transcript.apply(agent_event);
                    }
                }
            }
            RunOutput::Exit { code, stderr } => {
                live.transcript.exit(code, &stderr);
                ended = true;
            }
        }
        let (text, failed) = reply_of(&live.transcript);
        let usage = live.transcript.total;
        let elapsed = live.began.elapsed().as_millis();
        let target = live.target;
        if ended {
            self.lives.remove(at);
        }
        if let Some(answer) = self.answer_mut(target) {
            answer.text = text;
            answer.usage = usage;
            if ended {
                answer.failed = failed;
                answer.elapsed_ms = Some(u64::try_from(elapsed).unwrap_or(u64::MAX));
            }
        }
        if !ended {
            return Task::none();
        }
        match target {
            Target::Column(_) if self.lives.is_empty() => {
                self.keep_run();
                Task::none()
            }
            Target::Column(_) => Task::none(),
            Target::Cell { case, .. } => self.case_ended(id, case, sender),
        }
    }

    fn answer_agent(&self, target: Target) -> Option<Agent> {
        match target {
            Target::Column(column) => Some(self.run.as_ref()?.answers.get(column)?.agent),
            Target::Cell { agent, .. } => self.eval.as_ref()?.agents.get(agent).copied(),
        }
    }

    /// Stops every agent that runs. What each said so far is kept.
    pub fn stop(&mut self) {
        let lives = std::mem::take(&mut self.lives);
        for live in lives {
            runner::stop_group(live.group);
            let elapsed = u64::try_from(live.began.elapsed().as_millis()).unwrap_or(u64::MAX);
            if let Some(answer) = self.answer_mut(live.target) {
                answer.failed = Some(String::from("Stopped."));
                answer.elapsed_ms = Some(elapsed);
            }
        }
        self.judging = None;
        if let Some(eval) = &mut self.eval {
            for cell in eval.cells.iter_mut().flatten() {
                if cell.verdict == Verdict::Waiting {
                    cell.verdict = Verdict::NotRun(String::from("Stopped."));
                }
            }
        }
        self.keep_run();
        self.keep_eval();
    }

    /// Keeps the prompt run on show, once it has ended.
    fn keep_run(&mut self) {
        let Some(run) = self.run.as_ref().filter(|_| self.lives.is_empty()) else {
            return;
        };
        self.keep(Record::Prompt(run.clone()));
    }

    fn keep_eval(&mut self) {
        let Some(eval) = self.eval.as_ref().filter(|eval| eval.finished()) else {
            return;
        };
        self.keep(Record::Eval(eval.clone()));
    }

    fn keep(&mut self, record: Record) {
        let Some(dir) = &self.state_dir else {
            return;
        };
        match store::save(dir, &record) {
            Ok(()) => self.past = store::list(dir),
            Err(error) => self.notice = Some(format!("The run was not kept: {error}")),
        }
    }

    fn reopen(&mut self, id: &str) {
        if self.is_running() {
            self.notice = Some(String::from("Wait for the run to end, or stop it."));
            return;
        }
        let record = self
            .state_dir
            .as_deref()
            .and_then(|dir| store::load(dir, id));
        match record {
            Some(Record::Prompt(run)) => {
                self.prompt = text_editor::Content::with_text(&run.prompt);
                self.local_only = run.local_only;
                self.run = Some(run);
                self.page = Page::Prompt;
            }
            Some(Record::Eval(eval)) => {
                self.set = Some(eval.set_id.clone());
                self.eval = Some(eval);
                self.page = Page::Evals;
            }
            None => self.notice = Some(String::from("That run could not be read.")),
        }
    }

    fn run_set(&mut self, id: u64, sender: &UnboundedSender<RunEvent>, yes: bool) -> Task<Message> {
        let Some(set) = self.chosen_set().cloned() else {
            self.notice = Some(String::from("Choose an eval set first."));
            return Task::none();
        };
        if set.cases.is_empty() {
            self.notice = Some(String::from("This set has no cases yet."));
            return Task::none();
        }
        if let Some(why) = self.cannot_run() {
            self.notice = Some(why);
            return Task::none();
        }
        if yes && self.asking.as_deref() == Some(set.id.as_str()) {
            let fingerprint = set.fingerprint();
            if let Some(dir) = &self.state_dir
                && let Err(error) = store::allow(dir, &fingerprint)
            {
                self.notice = Some(format!("The yes was not kept: {error}"));
                return Task::none();
            }
            self.allowed.push(fingerprint);
        }
        self.asking = None;
        if set.needs_yes(&self.allowed) {
            self.asking = Some(set.id.clone());
            return Task::none();
        }
        let agents: Vec<(Agent, Option<String>)> = self
            .picked
            .iter()
            .map(|agent| (*agent, self.model_of(*agent)))
            .collect();
        let mut eval = EvalRun::new(&set, &agents);
        eval.id = store::new_id("eval");
        eval.created = store::now_seconds();
        self.eval = Some(eval);
        self.eval_case = 0;
        self.start_case(id, 0, sender)
    }

    /// Starts one case on every agent of the eval run. Agents that cannot
    /// start fail that case at once.
    fn start_case(
        &mut self,
        id: u64,
        case: usize,
        sender: &UnboundedSender<RunEvent>,
    ) -> Task<Message> {
        let Some(eval) = &self.eval else {
            return Task::none();
        };
        let Some(prompt) = eval.cases.get(case).map(|case| case.prompt.clone()) else {
            return Task::none();
        };
        let (agents, local_only) = (eval.agents.clone(), eval.local_only || self.local_only);
        self.eval_case = case;
        for (place, agent) in agents.into_iter().enumerate() {
            let target = Target::Cell { case, agent: place };
            if let Err(why) = self.start(agent, &prompt, local_only, target, id, sender)
                && let Some(answer) = self.answer_mut(target)
            {
                answer.failed = Some(why);
            }
        }
        if self.lives.is_empty() {
            return self.case_ended(id, case, sender);
        }
        Task::none()
    }

    /// All of a case's answers are in: judge them, then go on.
    fn case_ended(
        &mut self,
        id: u64,
        case: usize,
        sender: &UnboundedSender<RunEvent>,
    ) -> Task<Message> {
        if !self.lives.is_empty() {
            return Task::none();
        }
        let Some(eval) = &self.eval else {
            return Task::none();
        };
        let Some(checks) = eval.cases.get(case).cloned() else {
            return Task::none();
        };
        let answers: Vec<Answer> = eval.cells[case].iter().map(|c| c.answer.clone()).collect();
        let allowed = self
            .sets
            .iter()
            .find(|set| set.id == eval.set_id)
            .is_some_and(|set| !set.needs_yes(&self.allowed));
        let judging = Judging {
            eval: eval.id.clone(),
            case,
            checks,
            answers,
            allowed,
        };
        if !check::runs_commands(&judging.checks) {
            let verdicts = verdicts(&judging);
            let eval = judging.eval.clone();
            return self.judged(id, &eval, case, &verdicts, sender);
        }
        self.judging = Some(judging.clone());
        Task::perform(
            async move {
                let (eval, case) = (judging.eval.clone(), judging.case);
                let said = tokio::task::spawn_blocking(move || verdicts(&judging)).await;
                let said = said.unwrap_or_default();
                (eval, case, said)
            },
            move |(eval, case, said)| {
                Message::Compare(id, CompareMessage::Judged(eval, case, Arc::new(said)))
            },
        )
    }

    fn judged(
        &mut self,
        id: u64,
        eval_id: &str,
        case: usize,
        verdicts: &[Verdict],
        sender: &UnboundedSender<RunEvent>,
    ) -> Task<Message> {
        let Some(eval) = self.eval.as_mut().filter(|eval| eval.id == eval_id) else {
            return Task::none();
        };
        self.judging = None;
        if let Some(row) = eval.cells.get_mut(case) {
            for (cell, verdict) in row.iter_mut().zip(verdicts) {
                cell.verdict = verdict.clone();
            }
            for cell in row.iter_mut().filter(|c| c.verdict == Verdict::Waiting) {
                cell.verdict = Verdict::NotRun(String::from("The checks did not finish."));
            }
        }
        if case + 1 < eval.cases.len() {
            return self.start_case(id, case + 1, sender);
        }
        self.keep_eval();
        Task::none()
    }

    fn new_set(&mut self) {
        let name = self.set_name.trim().to_string();
        if name.is_empty() {
            self.notice = Some(String::from("Name the set first."));
            return;
        }
        let set = EvalSet {
            id: store::new_id("set"),
            name,
            local_only: self.local_only,
            cases: Vec::new(),
        };
        self.save_set(set);
        self.set_name.clear();
    }

    fn add_case(&mut self) {
        let Some(mut set) = self.chosen_set().cloned() else {
            self.notice = Some(String::from("Choose an eval set first."));
            return;
        };
        let prompt = self.case_prompt.trim().to_string();
        if prompt.is_empty() {
            self.notice = Some(String::from("Type the case's prompt first."));
            return;
        }
        let checks: Result<Vec<Check>, String> = self
            .case_checks
            .text()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(Check::parse)
            .collect();
        let checks = match checks {
            Ok(checks) => checks,
            Err(why) => {
                self.notice = Some(why);
                return;
            }
        };
        set.cases.push(Case {
            name: format!("Case {}", set.cases.len() + 1),
            prompt,
            checks,
        });
        self.save_set(set);
        self.case_prompt.clear();
        self.case_checks = text_editor::Content::new();
    }

    fn save_set(&mut self, set: EvalSet) {
        let Some(dir) = &self.state_dir else {
            return;
        };
        let id = set.id.clone();
        match store::save_set(dir, &set) {
            Ok(()) => {
                self.sets = store::sets(dir);
                self.set = Some(id);
            }
            Err(error) => self.notice = Some(format!("The set was not kept: {error}")),
        }
    }
}

/// The verdicts on one case, in the order of its answers.
pub fn verdicts(judging: &Judging) -> Vec<Verdict> {
    judging
        .answers
        .iter()
        .map(|answer| check::judge(&judging.checks, answer, judging.allowed))
        .collect()
}
