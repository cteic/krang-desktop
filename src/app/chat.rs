//! The chat pane: a transcript over a command-line agent.

use std::path::{Path, PathBuf};

use iced::widget::{button, column, container, markdown, row, text, text_editor};
use iced::{Element, Length, Padding};

use crate::chat::attach::{self, Attachment};
use crate::chat::event::{AgentEvent, Outcome, Usage};
use crate::chat::guard;
use crate::chat::local::Installed;
use crate::chat::permit::{self, Queue};
use crate::chat::runner::{self, RunEvent, RunOutput};
use crate::chat::state::{self, State};
use crate::chat::stay;
use crate::chat::transcript::{Item, Status, Transcript};
use crate::chat::{Agent, KdLink, Mode, RunRequest};
use crate::shell::layout::expand_home;
use crate::shell::ledger;
use crate::style::{self, Step, measure, size, space};

use super::sessions::Timing;
use super::tool::ToolCall;
use super::{Message, scroll};

mod asking;
mod choosing;
mod finding;
mod noting;
mod own_copy;
mod walling;

pub use finding::FindMessage;
pub use own_copy::CopyMessage;

#[derive(Debug, Clone)]
pub enum ChatMessage {
    Draft(text_editor::Action),
    Send,
    Stop,
    ToggleMode,
    Trust,
    /// Switch an empty chat to the next agent.
    NextAgent,
    /// Ask the agent for the next model in its list from the next message on.
    NextModel,
    /// Ask Ollama which models it has installed.
    RefreshModels,
    /// Ollama's installed tags, or why there is no list.
    ModelsFound(Result<Vec<Installed>, String>),
    Link(String),
    /// Put a reply, or one block of code from it, on the clipboard.
    Copy(String),
    /// Send the last message again, after a failed or stopped turn.
    Retry,
    /// Start a new chat on another agent from a brief of this one.
    HandOff(Agent),
    /// Start a new chat from a short summary of this imported one.
    Continue,
    /// Open or shut the list of agents.
    Agents,
    /// An agent was picked in the list.
    Pick(Agent),
    /// A CLI was asked for its allowance; read what is kept again.
    Allowance,
    /// The person's answer to the permission request on show. The number
    /// is the request the buttons were drawn for.
    Permit {
        number: u64,
        allow: bool,
    },
    /// Send on a note's card: pass the note numbered so to this agent.
    NoteSend(u64),
    /// Dismiss on a note's card: drop it, and the agent never sees it.
    NoteDismiss(u64),
    /// The find bar over the transcript.
    Find(FindMessage),
    /// Where the chat works: its folder, or a worktree of its own.
    OwnCopy(CopyMessage),
}

struct Run {
    id: u64,
    group: i32,
}

pub struct ChatPane {
    pub agent: Agent,
    /// The agents installed on this machine, which the agent button
    /// cycles through.
    pub(super) available: Vec<Agent>,
    /// The chat was opened on a sensitive issue, so it stays on a model
    /// that runs on this machine.
    pub(super) local_only: bool,
    /// What an agent that is not on this Mac may never read. The window
    /// sets it before each send.
    pub(super) private: Vec<PathBuf>,
    /// Whether the list of agents is open.
    pub(super) choosing: bool,
    /// What is kept of each agent's allowance, read when the list opens
    /// and when a turn ends.
    pub(super) standing: Vec<(Agent, crate::shell::spend::standing::Standing)>,
    /// When the turn now running, or the one that just ended, began.
    pub(super) turn_began: Option<std::time::Instant>,
    /// When the last turn ended in this run of the app. Not saved.
    pub(super) ended: Option<std::time::Instant>,
    /// A turn ended, or a note came, while the person looked elsewhere.
    /// Not saved: after a restart no chat is unread.
    pub(super) unread: bool,
    /// The model to ask for. None leaves the agent on its own default.
    pub(super) model: Option<String>,
    local_default: String,
    local_choices: Vec<String>,
    /// The tags Ollama said it passes on to another machine.
    remote_tags: Vec<String>,
    /// Why each agent that may run here is not offered, in a chat that
    /// stays on this Mac.
    kept_out: Vec<(Agent, String)>,
    /// What the last model check found that the owner should know.
    local_note: Option<String>,
    refreshing: bool,
    pub directory: Option<String>,
    pub mode: Mode,
    pub trusted: bool,
    pub transcript: Transcript,
    pub draft: text_editor::Content,
    run: Option<Run>,
    /// Parsed Markdown for each transcript item that is a message, kept in
    /// step with the transcript so a frame never parses anything.
    rendered: Vec<Option<(usize, markdown::Content)>>,
    /// What the agent has asked to do and the person has not answered.
    /// Never saved: a request does not outlive its turn.
    permits: Queue<ToolCall>,
    /// Notes from other chats that wait for the person. Never saved, and
    /// never sent to the agent until the person presses Send on one.
    notes: Vec<crate::chat::note::Note>,
    note_numbers: u64,
    /// The person set this chat to take no notes. Not saved.
    pub(super) refuses_notes: bool,
    /// Who pays for the turn now running, or the last one. Not saved.
    billed: crate::chat::billing::Billing,
    /// What the find bar looks for, while it is open. Not saved.
    finding: Option<finding::Finding>,
    /// The git checkout the folder is in, read when the chat opens, moves
    /// or ends a turn. None in a folder that is in no repository.
    pub(super) checkout: Option<crate::shell::worktree::Checkout>,
    /// The worktree of its own the person chose for this chat, until made.
    copy: Box<own_copy::OwnCopy>,
}

pub fn usage_line(usage: &Usage) -> String {
    let mut parts = Vec::new();
    if let Some(cost) = usage.cost_usd {
        parts.push(format!("${cost:.4}"));
    }
    if let Some(input) = usage.input_tokens {
        parts.push(format!("{input} in"));
    }
    if let Some(output) = usage.output_tokens {
        parts.push(format!("{output} out"));
    }
    parts.join(" · ")
}

impl ChatPane {
    pub fn new(
        agent: Agent,
        directory: Option<String>,
        mode: Mode,
        trusted: bool,
        transcript: Transcript,
    ) -> Self {
        let local_default = crate::chat::local::configured_model();
        let configured = std::env::var(crate::chat::local::ENV_MODELS).ok();
        let mut local_choices = Vec::new();
        for tag in crate::chat::models_from(configured.as_deref(), &[]) {
            if tag != local_default && !local_choices.contains(&tag) {
                local_choices.push(tag);
            }
        }
        let mut pane = Self {
            agent,
            available: Agent::ALL.to_vec(),
            local_only: false,
            private: Vec::new(),
            choosing: false,
            standing: Vec::new(),
            turn_began: None,
            ended: None,
            unread: false,
            model: None,
            local_default,
            local_choices,
            remote_tags: Vec::new(),
            kept_out: Vec::new(),
            local_note: None,
            refreshing: false,
            directory,
            mode,
            trusted,
            transcript: transcript.restored(),
            draft: text_editor::Content::new(),
            run: None,
            rendered: Vec::new(),
            permits: Queue::default(),
            notes: Vec::new(),
            note_numbers: 0,
            refuses_notes: false,
            billed: crate::chat::billing::Billing::Login,
            finding: None,
            checkout: None,
            copy: Box::default(),
        };
        pane.look_at_checkout();
        pane.refresh();
        pane
    }

    pub fn input_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("chat-input-{id}"))
    }

    pub fn transcript_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("chat-transcript-{id}"))
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// Whether the agent can still change. A session belongs to one agent,
    /// so only a chat with nothing in it can switch.
    pub fn can_switch_agent(&self) -> bool {
        !self.is_running() && self.transcript.items.is_empty()
    }

    /// Keeps the chat on agents whose model runs on this machine, going
    /// by where each agent's settings send its requests now.
    pub fn keep_local(&mut self) {
        let endpoints = crate::chat::harness::Endpoints::read();
        self.kept_out = Agent::ALL
            .into_iter()
            .filter_map(|agent| Some((agent, stay::not_offered(agent, &endpoints)?)))
            .collect();
        let out: Vec<Agent> = self.kept_out.iter().map(|(agent, _)| *agent).collect();
        self.keep_where(|agent| !out.contains(&agent));
    }

    /// As [`Self::keep_local`], and a chat with nothing in it moves to an
    /// agent it may use: one with tools when there is one.
    pub fn stay_local(&mut self) {
        self.keep_local();
        if self.available.contains(&self.agent) || !self.can_switch_agent() {
            return;
        }
        let mut agents = self.available.iter().copied();
        self.agent = agents
            .find(|agent| agent.has_tools())
            .or(self.available.first().copied())
            .unwrap_or(Agent::Local);
        self.model = None;
        self.transcript.session_id = None;
    }

    fn keep_where(&mut self, here: impl Fn(Agent) -> bool) {
        self.local_only = true;
        self.available.retain(|agent| here(*agent));
    }

    pub fn next_agent(&mut self) {
        if self.can_switch_agent() {
            self.agent = crate::chat::harness::next(self.agent, &self.available);
            self.model = None;
            self.transcript.session_id = None;
        }
    }

    /// Whether the model can change: the agent offers a list and no reply
    /// is streaming. A session keeps going on the new model.
    pub fn can_switch_model(&self) -> bool {
        !self.is_running() && !self.model_choices().is_empty()
    }

    fn model_choices(&self) -> Vec<String> {
        let mut choices = match self.agent {
            Agent::Local => self.local_choices.clone(),
            _ => self.agent.models(),
        };
        if self.local_only {
            choices.retain(|tag| !self.hosted_tag(tag));
        }
        choices
    }

    /// Whether a tag is known to be a model on another machine.
    fn hosted_tag(&self, tag: &str) -> bool {
        stay::cloud_tag(tag) || self.remote_tags.iter().any(|known| known == tag)
    }

    pub fn next_model(&mut self) {
        if self.can_switch_model() {
            self.model = crate::chat::next_model(self.selected_model(), &self.model_choices());
        }
    }

    fn selected_model(&self) -> Option<&str> {
        let model = self.model.as_deref()?.trim();
        if self.agent == Agent::Local {
            return self
                .local_choices
                .iter()
                .any(|tag| tag == model)
                .then_some(model);
        }
        self.agent.models_env()?;
        (!model.is_empty()).then_some(model)
    }

    /// Puts back the model a saved layout chose. A Local tag that is not in
    /// the list stays chosen and is named, so a reopened chat never changes
    /// model without saying so.
    pub fn restore_model(&mut self, model: Option<String>) {
        self.model = model;
        if self.agent != Agent::Local {
            return;
        }
        let Some(tag) = self.model.as_deref().map(str::trim) else {
            return;
        };
        if tag.is_empty()
            || tag == self.local_default
            || self.local_choices.iter().any(|c| c == tag)
        {
            return;
        }
        let tag = tag.to_string();
        self.local_note = Some(format!(
            "{tag} is not in KRANG_LOCAL_MODELS. Refresh to check Ollama."
        ));
        self.local_choices.insert(0, tag);
    }

    pub fn can_refresh_models(&self) -> bool {
        self.agent == Agent::Local && !self.refreshing
    }

    /// Marks a model check as started. False when one is already running or
    /// the agent has no list to check.
    pub fn begin_refresh(&mut self) -> bool {
        if !self.can_refresh_models() {
            return false;
        }
        self.refreshing = true;
        true
    }

    /// Takes the result of a model check. The chosen model never changes
    /// here: a tag Ollama no longer has stays chosen and is named.
    pub fn models_found(&mut self, found: Result<Vec<Installed>, String>) {
        self.refreshing = false;
        let installed = match found {
            Ok(installed) => installed,
            Err(error) => {
                self.local_note = Some(error);
                return;
            }
        };
        let hosted = installed.iter().filter(|known| known.remote.is_some());
        self.remote_tags = hosted.map(|known| known.tag.clone()).collect();
        let tags: Vec<String> = installed.into_iter().map(|known| known.tag).collect();
        let chosen = self.selected_model().map(String::from);
        let mut choices: Vec<String> = tags
            .iter()
            .filter(|tag| **tag != self.local_default)
            .cloned()
            .collect();
        let mut notes = Vec::new();
        if tags.is_empty() {
            notes.push(String::from(
                "Ollama has no models installed. Pull or import one, then refresh.",
            ));
        } else if !tags.contains(&self.local_default) {
            notes.push(format!(
                "The default {} is not installed on Ollama.",
                self.local_default
            ));
        }
        if let Some(tag) = chosen.filter(|tag| !tags.contains(tag)) {
            notes.push(format!(
                "{tag} is no longer installed on Ollama. It stays chosen until you pick another."
            ));
            choices.insert(0, tag);
        }
        self.local_choices = choices;
        let mut hosted = tags;
        hosted.retain(|tag| self.local_only && self.hosted_tag(tag));
        if !hosted.is_empty() {
            notes.push(format!(
                "Not offered, because this chat stays on this Mac and Ollama runs them elsewhere: {}.",
                hosted.join(", ")
            ));
        }
        self.local_note = (!notes.is_empty()).then(|| notes.join(" "));
    }

    fn runtime_model(&self) -> Option<&str> {
        self.selected_model()
            .or((self.agent == Agent::Local).then_some(self.local_default.as_str()))
    }

    /// The model button's text.
    fn model_label(&self) -> Option<&str> {
        self.runtime_model()
            .or_else(|| (!self.model_choices().is_empty()).then_some("Default model"))
    }

    fn run_request(&self, kd: Option<KdLink>) -> RunRequest {
        RunRequest {
            mode: self.mode,
            directory: self.directory.clone(),
            session_id: self.transcript.session_id.clone(),
            trusted: self.trusted,
            kd,
            model: self.runtime_model().map(String::from),
        }
    }

    fn ledger_entry(&self, usage: Usage) -> ledger::Entry {
        let model = self.runtime_model().map(String::from);
        let seconds = self.turn_began.map(|began| began.elapsed().as_secs());
        ledger::Entry::now(self.agent, model, self.directory.clone(), usage)
            .lasting(seconds)
            .billed(self.billed)
    }

    /// Reads which key Claude Code says it uses, from its first line. A key
    /// in a chat set to the login stops the run before the prompt is sent
    /// to the model. True when the run was stopped.
    fn watch_key_source(&mut self, line: &str) -> bool {
        use crate::chat::billing::{self, Verdict};
        if self.agent != Agent::Claude {
            return false;
        }
        let Some(source) = billing::key_source(line) else {
            return false;
        };
        match billing::judge(self.billed, &source) {
            Verdict::Fine => false,
            Verdict::Note(note) => {
                eprintln!("krang-desktop: {note}");
                self.transcript.apply(AgentEvent::Note(note));
                false
            }
            Verdict::Stop(why) => {
                self.stop();
                self.transcript.start_failed(why);
                true
            }
        }
    }

    fn refresh(&mut self) {
        self.rendered
            .resize_with(self.transcript.items.len(), || None);
        for (item, slot) in self.transcript.items.iter().zip(&mut self.rendered) {
            let Item::Assistant { text, .. } = item else {
                *slot = None;
                continue;
            };
            if slot
                .as_ref()
                .is_none_or(|(length, _)| *length != text.len())
            {
                *slot = Some((text.len(), markdown::Content::parse(text)));
            }
        }
        self.refind();
    }

    /// Keeps the limits Claude Code prints after a reply, as printed.
    fn keep_allowance(&self, line: &str) {
        if self.agent != Agent::Claude || !line.contains("rate_limit_event") {
            return;
        }
        let quota = crate::chat::quota::parse_claude_rate_limit(line);
        if let (Some(quota), Some(dir)) = (quota, crate::shell::store::state_dir()) {
            let now = ledger::now_seconds();
            let _ = crate::shell::spend::history::record(&dir, Agent::Claude, &quota, now);
        }
    }

    /// The files a message names with @, read for what each is. A file
    /// that cannot go, such as one that is too big, stops the message with
    /// a line that says why.
    fn attachments(&self, prompt: &str, folder: Option<&Path>) -> Result<Vec<Attachment>, String> {
        let Some(folder) = folder else {
            return Ok(Vec::new());
        };
        let mut files = attach::mentions(prompt, folder);
        if let Some(state_dir) = crate::shell::store::state_dir() {
            files.extend(attach::kept(prompt, &state_dir));
        }
        files
            .iter()
            .map(|path| Attachment::from_path(path))
            .collect()
    }

    /// What is in the message box, or nothing when that is only space.
    pub(super) fn typed(&self) -> String {
        let text = self.draft.text();
        match text.trim().is_empty() {
            true => String::new(),
            false => String::from(text.trim_end_matches('\n')),
        }
    }

    pub fn send(
        &mut self,
        pane: u64,
        run: u64,
        kd: Option<(crate::chat::KdLink, Vec<(String, String)>)>,
        sender: &tokio::sync::mpsc::UnboundedSender<RunEvent>,
    ) {
        let prompt = self.draft.text().trim().to_string();
        if prompt.is_empty() || self.run.is_some() {
            return;
        }
        self.draft = text_editor::Content::new();
        self.send_prompt(prompt, pane, run, kd, sender);
    }

    /// Starts a turn on `prompt`. The message box is left as it is.
    fn send_prompt(
        &mut self,
        prompt: String,
        pane: u64,
        run: u64,
        kd: Option<(crate::chat::KdLink, Vec<(String, String)>)>,
        sender: &tokio::sync::mpsc::UnboundedSender<RunEvent>,
    ) {
        // An imported chat is read-only: it carries on in a new chat.
        if self.transcript.origin.is_some() {
            return;
        }
        self.transcript.send(prompt.clone());
        let request = self.run_request(kd.as_ref().map(|(link, _)| link.clone()));
        // Said before anything starts when the settings or the model's name
        // are enough to know. The check the agent starts through, in
        // `chat::stay`, asks Ollama itself.
        let refusal = self.local_only.then(|| {
            let endpoints = crate::chat::harness::Endpoints::read();
            let hosted = request.model.as_ref().filter(|tag| self.hosted_tag(tag));
            hosted
                .map(|tag| format!("Ollama runs {tag} on another machine."))
                .or_else(|| stay::refusal(self.agent, request.model.as_deref(), &endpoints))
        });
        if let Some(why) = refusal.flatten() {
            let told = format!("This chat is local only. {why} Nothing was sent.");
            self.transcript.start_failed(told);
            self.refresh();
            return;
        }
        let pay = match crate::chat::billing::pay_now(self.agent, self.local_only) {
            Ok(pay) => pay,
            Err(error) => {
                self.transcript.start_failed(error);
                self.refresh();
                return;
            }
        };
        let directory: Option<PathBuf> = self.directory.as_deref().map(expand_home);
        let args = self.agent.args(&request);
        // Files named with @ go to the agent the way it takes them. A chat
        // held to local models sends nothing to a hosted one, with or
        // without a file.
        let folder = directory
            .as_deref()
            .and_then(|folder| std::fs::canonicalize(folder).ok());
        let here = match self.local_only {
            true => crate::chat::harness::runs_on_this_machine(self.agent),
            false => self.agent.runs_locally(),
        };
        let endpoints = crate::chat::harness::Endpoints::read();
        let wall = match self.wall(request.model.as_deref(), folder.as_deref(), &endpoints) {
            Ok(wall) => wall,
            Err(error) => {
                self.transcript.start_failed(error);
                self.refresh();
                return;
            }
        };
        let mut given: Vec<PathBuf> = Vec::new();
        let attached = self
            .attachments(&prompt, folder.as_deref())
            .and_then(|files| {
                given.extend(files.iter().map(|file| file.path.clone()));
                let folder = folder.as_deref();
                attach::apply(
                    self.agent,
                    &files,
                    &prompt,
                    args,
                    folder,
                    here,
                    self.local_only,
                )
            });
        let (prompt, mut args) = match attached {
            Ok(ready) => ready,
            Err(error) => {
                self.transcript.start_failed(error);
                self.refresh();
                return;
            }
        };
        if self.mode == Mode::ReadOnly {
            args = guard::confine(self.agent, args, &self.place(folder, given));
        }
        // Codex takes the wall as a rule of its own. The profile is macOS's,
        // so on another system the other agents have none.
        let wall = match wall {
            Some(wall) if self.agent == Agent::Codex => {
                let home = dirs::home_dir().unwrap_or_default();
                args = guard::wall_codex(args, &wall, &home);
                None
            }
            Some(wall) if cfg!(target_os = "macos") => Some(wall.profile()),
            _ => None,
        };
        // An agent that takes the prompt as an argument gets nothing typed
        // on standard input.
        let typed = match self.agent.prompt_arg(&prompt) {
            Some(arg) => {
                args.push(arg);
                String::new()
            }
            None => prompt,
        };
        match runner::start(
            self.agent,
            runner::Launch {
                args,
                env: kd
                    .map(|(_, env)| env)
                    .unwrap_or_default()
                    .into_iter()
                    .chain(self.agent.env(&request))
                    .collect(),
                stay: self.local_only.then(|| request.model.clone()),
                pay: pay.clone(),
                program: None,
                wall,
            },
            directory.as_deref(),
            typed,
            pane,
            run,
            sender.clone(),
        ) {
            Ok(started) => {
                self.run = Some(Run {
                    id: run,
                    group: started.group,
                });
                self.turn_began = Some(std::time::Instant::now());
                self.billed = pay.billing;
                if let Some(note) = pay.note().filter(|_| !self.local_only) {
                    self.transcript.apply(AgentEvent::Note(note));
                }
            }
            Err(error) => self.transcript.start_failed(error),
        }
        self.refresh();
    }

    /// What a read-only turn may read.
    fn place(&self, folder: Option<PathBuf>, attached: Vec<PathBuf>) -> guard::Place {
        let home = dirs::home_dir().unwrap_or_default();
        let inherited = std::env::var("PATH").ok();
        let path = runner::agent_path(Some(&home), inherited.as_deref());
        guard::Place {
            program: runner::find_agent(self.agent, &path),
            home: std::fs::canonicalize(&home).unwrap_or(home),
            folder,
            attached,
            trusted: self.trusted,
        }
    }

    /// The process group of the agent now running.
    pub(super) fn group(&self) -> Option<i32> {
        self.run.as_ref().map(|run| run.group)
    }

    pub fn stop(&mut self) {
        self.refuse_waiting(permit::STOPPED);
        if let Some(run) = self.run.take() {
            runner::stop_group(run.group);
            self.transcript.stop();
            self.ended = Some(std::time::Instant::now());
            self.refresh();
        }
    }

    /// Takes output from a run. Output from a run that was stopped is dropped.
    /// Returns true when the run ended.
    pub fn receive(&mut self, event: RunEvent) -> bool {
        if self.run.as_ref().is_none_or(|run| run.id != event.run) {
            return false;
        }
        let ended = match event.output {
            RunOutput::Line(line) => {
                if self.watch_key_source(&line) {
                    self.refresh();
                    return true;
                }
                self.keep_allowance(&line);
                for agent_event in self.agent.parse_line(&line) {
                    if let AgentEvent::Done(usage) = &agent_event {
                        self.record(*usage);
                    }
                    self.transcript.apply(agent_event);
                }
                false
            }
            RunOutput::Exit { code, stderr } => {
                // Codex says a patch was refused only on standard error.
                if self.agent == Agent::Codex {
                    for refusal in crate::chat::codex::refusals(&stderr) {
                        self.transcript.apply(refusal);
                    }
                }
                self.refuse_waiting(permit::ENDED);
                self.transcript.exit(code, &stderr);
                self.run = None;
                self.ended = Some(std::time::Instant::now());
                self.look_at_checkout();
                true
            }
        };
        self.refresh();
        ended
    }

    /// Writes a finished turn to the token ledger. A ledger that cannot be
    /// written never stops the chat.
    fn record(&self, usage: Usage) {
        let Some(dir) = crate::shell::store::state_dir() else {
            return;
        };
        // The usage page leaves this session out of what other apps used.
        if let Some(session) = &self.transcript.session_id {
            let _ = crate::shell::spend::outside::note(&dir, session);
        }
        if usage.is_empty() {
            return;
        }
        let entry = self.ledger_entry(usage);
        if let Err(error) = ledger::append(&dir, &entry) {
            eprintln!("krang-desktop: could not write the token ledger: {error}");
        }
    }

    /// The chat's one state, from `chat::state::of`. A question counts
    /// only when its turn ended in this run of the app, so a chat that
    /// was restored does not ask for the person again.
    pub fn state(&self) -> State {
        state::of(state::Facts {
            permit_waiting: self.needs_person(),
            running: self.run.is_some(),
            failed: self.transcript.status == Status::Error,
            asked: self.ended.is_some() && state::asked(&self.transcript),
            unread: self.unread,
        })
    }

    /// How long the turn has run, or how long ago the last one ended.
    pub fn timing(&self) -> Timing {
        match (self.run.is_some(), self.turn_began, self.ended) {
            (true, Some(began), _) => Timing::Running(began.elapsed().as_secs()),
            (false, _, Some(ended)) => Timing::Ended(ended.elapsed().as_secs()),
            _ => Timing::Never,
        }
    }

    /// Runs a shell command as this chat's agent, in a group of its own.
    #[cfg(test)]
    pub(super) fn run_for_test(&mut self, command: &str) {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", command])
            .process_group(0)
            .spawn()
            .expect("start sh");
        let group = i32::try_from(child.id()).expect("a process id");
        self.run = Some(Run { id: 0, group });
        std::thread::spawn(move || child.wait());
        // Long enough for the shell to read its command.
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    /// For a picture of the sessions list: puts the chat in a state that
    /// began `seconds` ago, with no agent behind it. A running chat gets a
    /// sleeping process of its own, so Stop and closing have a group to end.
    pub(super) fn pose(&mut self, state: State, seconds: u64) {
        use std::os::unix::process::CommandExt;
        let ago = std::time::Duration::from_secs(seconds);
        let then = std::time::Instant::now().checked_sub(ago);
        match state {
            State::Running => {
                let sleeper = std::process::Command::new("/bin/sleep")
                    .arg("90")
                    .process_group(0)
                    .spawn();
                let group = sleeper
                    .ok()
                    .and_then(|child| i32::try_from(child.id()).ok());
                if let Some(group) = group {
                    self.transcript.status = Status::Running;
                    self.run = Some(Run {
                        id: u64::MAX,
                        group,
                    });
                    self.turn_began = then;
                }
            }
            State::Blocked => {
                let limit = "You have reached your usage limit. It resets at 14:00.";
                self.transcript.start_failed(String::from(limit));
                self.ended = then;
            }
            State::NeedsInput | State::Ready => {
                self.ended = then;
                self.unread = state == State::Ready;
            }
            State::Idle => {}
        }
        self.refresh();
    }

    /// The marker for the chat's state, for the rail. None when there is
    /// nothing to report.
    pub fn activity(&self) -> Option<Step> {
        marker(self.state())
    }

    /// The note at the right of the pane's status line: what the agent is
    /// doing, and what the chat has cost.
    pub fn status_note(&self) -> String {
        let state = self.state().label();
        match self.transcript.total.cost_usd {
            Some(cost) => format!("{state}, ${cost:.2}"),
            None => String::from(state),
        }
    }

    /// What an empty chat shows: which agent it is on, where, and what
    /// the agent may do.
    fn welcome(&self) -> Element<'_, ChatMessage> {
        let place = self.workplace(false);
        let may = match (self.agent.has_tools(), self.mode) {
            // Antigravity has no read-only mode. Its plan mode is the
            // nearest, and it writes its plan to a file of its own.
            (true, Mode::ReadOnly) if self.agent == Agent::Antigravity => {
                "It plans before it acts and asks before changing this folder. It may write a plan file of its own."
            }
            (false, _) => "It answers in text and cannot touch your files.",
            (true, Mode::ReadOnly) if matches!(self.agent, Agent::Claude | Agent::Codex) => {
                "It can read this folder and no other. It cannot change anything yet."
            }
            (true, Mode::ReadOnly) => "It can read this folder. It cannot change anything yet.",
            (true, Mode::Edit) => "It can read and edit files in this folder.",
        };
        column![
            text(self.agent.label())
                .size(size::TITLE)
                .font(style::ui_strong()),
            text(place)
                .size(size::BODY)
                .font(style::mono())
                .style(style::muted),
            text(may).size(size::BODY).style(style::muted),
        ]
        .spacing(space::M)
        .width(Length::Fill)
        .into()
    }

    fn item_view<'a>(
        &'a self,
        index: usize,
        item: &'a Item,
        settings: markdown::Settings,
        focused: bool,
    ) -> Element<'a, ChatMessage> {
        match item {
            // As wide as what was said, up to most of the reading column.
            Item::User { text: said } => container(
                container(
                    text(said.as_str())
                        .size(size::PROSE)
                        .line_height(style::leading::PROSE),
                )
                .padding(Padding::from([space::L, space::XXL]))
                .max_width(measure::SAID)
                .style(style::bubble(focused)),
            )
            .align_right(Length::Fill)
            .into(),
            Item::Assistant {
                text: said,
                streaming,
                stopped,
                ..
            } => {
                let mut body = column![].spacing(space::M);
                if let Some((_, content)) = self.rendered.get(index).and_then(Option::as_ref) {
                    body = body.push(markdown::view_with(content.items(), settings, &ProseViewer));
                }
                if *stopped {
                    body = body.push(step(
                        Step::Quiet,
                        text("Stopped").size(size::BODY).style(style::muted),
                    ));
                }
                if !*streaming && !said.trim().is_empty() {
                    body = body.push(
                        button(text("Copy").size(size::META).style(style::inherit))
                            .padding(Padding::from([space::XXS, space::M]))
                            .style(style::quiet)
                            .on_press(ChatMessage::Copy(said.clone())),
                    );
                }
                body.into()
            }
            Item::Tool { name, summary, .. } => step(
                Step::Done,
                row![
                    text(name.as_str())
                        .size(size::LABEL)
                        .font(style::ui_strong())
                        .wrapping(text::Wrapping::None),
                    text(style::short_paths(
                        summary,
                        self.directory.as_deref().map(expand_home).as_deref()
                    ))
                    .size(size::MONO)
                    .font(style::mono())
                    .style(style::muted),
                ]
                .spacing(space::L)
                .align_y(iced::Alignment::Center),
            ),
            Item::Note { text: note } => text(note.as_str())
                .size(size::LABEL)
                .style(style::muted)
                .into(),
            Item::Error { text: error } => step(
                Step::Failed,
                column![
                    text("Failed")
                        .size(size::BODY)
                        .font(style::ui_strong())
                        .style(style::bad),
                    container(text(error.as_str()).size(size::MONO).font(style::mono()))
                        .padding(Padding::from([space::L, space::XL]))
                        .width(Length::Fill)
                        .style(style::well_bad),
                ]
                .spacing(space::M),
            ),
            Item::Permission {
                tool,
                target,
                outcome,
                ..
            } => step(
                match outcome {
                    Outcome::Denied => Step::Failed,
                    Outcome::Allowed => Step::Done,
                },
                row![
                    text(match outcome {
                        Outcome::Denied => "Not allowed",
                        Outcome::Allowed => "Allowed",
                    })
                    .size(size::LABEL)
                    .font(style::ui_strong())
                    .style(|theme| match outcome {
                        Outcome::Denied => style::bad(theme),
                        Outcome::Allowed => text::Style::default(),
                    })
                    .wrapping(text::Wrapping::None),
                    text(format!("{tool} {target}"))
                        .size(size::MONO)
                        .font(style::mono())
                        .style(style::muted),
                ]
                .spacing(space::L)
                .align_y(iced::Alignment::Center),
            ),
            Item::Usage { usage } => text(usage_line(usage))
                .size(size::META)
                .style(style::muted)
                .into(),
        }
    }

    /// The last thing the person said, when its turn failed or was
    /// stopped and nothing is running: what Retry sends again.
    pub fn retryable(&self) -> Option<&str> {
        if self.is_running() {
            return None;
        }
        let items = &self.transcript.items;
        let failed = items.iter().rev().find_map(|item| match item {
            Item::Error { .. } | Item::Assistant { stopped: true, .. } => Some(true),
            Item::Assistant { .. } | Item::User { .. } => Some(false),
            _ => None,
        });
        if failed != Some(true) {
            return None;
        }
        items.iter().rev().find_map(|item| match item {
            Item::User { text } => Some(text.as_str()),
            _ => None,
        })
    }

    /// Sends the last message again. What is typed in the box stays there.
    pub fn retry(
        &mut self,
        pane: u64,
        run: u64,
        kd: Option<(crate::chat::KdLink, Vec<(String, String)>)>,
        sender: &tokio::sync::mpsc::UnboundedSender<RunEvent>,
    ) {
        if let Some(prompt) = self.retryable().map(str::to_string) {
            self.send_prompt(prompt, pane, run, kd, sender);
        }
    }

    /// The card a message is written in: the text, then who it goes to
    /// and what they may do, then Send.
    fn composer(&self, id: u64, focused: bool) -> Element<'_, ChatMessage> {
        let control = |label, enabled: bool, action: ChatMessage| {
            button(
                text(label)
                    .size(size::LABEL)
                    .font(style::ui_medium())
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding::from([space::XS, space::M]))
            .style(style::quiet)
            .on_press_maybe(enabled.then_some(action))
        };
        let (word, look, action): (_, fn(&iced::Theme, button::Status) -> button::Style, _) =
            if self.is_running() {
                ("Stop", style::danger, ChatMessage::Stop)
            } else {
                ("Send", style::primary, ChatMessage::Send)
            };
        let send = button(
            text(word)
                .size(size::LABEL)
                .font(style::ui_strong())
                .style(style::inherit),
        )
        .padding(Padding::from([space::S, space::XXL]))
        .style(look)
        .on_press_maybe((!self.is_making_copy()).then_some(action));
        let input = text_editor(&self.draft)
            .id(Self::input_id(id))
            .placeholder("Ask anything")
            .size(size::PROSE)
            .padding(Padding::from([space::M, space::L]))
            .height(Length::Shrink)
            .max_height(measure::COMPOSER_MAX)
            .style(style::page)
            .on_action(ChatMessage::Draft)
            .key_binding(|press| {
                let enter = matches!(
                    press.key,
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                );
                if enter && !press.modifiers.shift() && !press.modifiers.logo() {
                    Some(text_editor::Binding::Custom(ChatMessage::Send))
                } else {
                    text_editor::Binding::from_key_press(press)
                }
            });
        let model = self
            .model_label()
            .map(|label| control(label, self.can_switch_model(), ChatMessage::NextModel).into());
        let controls = row![control(
            self.agent.label(),
            !self.is_running(),
            ChatMessage::Agents
        )]
        .extend(model)
        .extend((self.agent == Agent::Local).then(|| {
            control(
                if self.refreshing {
                    "Checking Ollama"
                } else {
                    "Refresh models"
                },
                self.can_refresh_models(),
                ChatMessage::RefreshModels,
            )
            .into()
        }))
        .push(control(
            match (self.agent.has_tools(), self.mode) {
                (false, _) => "No tools",
                (true, Mode::ReadOnly) => "Read only",
                (true, Mode::Edit) => "Can edit files",
            },
            self.agent.has_tools() && !self.is_running(),
            ChatMessage::ToggleMode,
        ))
        .spacing(space::S)
        .align_y(iced::Alignment::Center);
        // Send keeps its size in a narrow pane. The choices beside it go on
        // a second line, so what the agent may do is always readable.
        let controls = row![
            container(controls.wrap()).width(Length::Fill).clip(true),
            send
        ]
        .spacing(space::S)
        .align_y(iced::Alignment::End);
        container(column![input, controls].spacing(space::XS))
            .padding(space::M)
            .style(style::composer_card(focused))
            .into()
    }

    /// Where an imported chat came from, and the way to carry it on.
    fn imported_bar(
        &self,
        origin: &crate::shell::import::Origin,
        focused: bool,
    ) -> Element<'_, ChatMessage> {
        let mut said = format!(
            "{}. Read only: continue it in a new chat.",
            crate::shell::import::imported_from(origin.source, origin.began)
        );
        if self.local_only {
            said.push_str(" It stays on a model that runs on this Mac.");
        }
        container(
            row![
                text(said)
                    .size(size::LABEL)
                    .style(style::muted)
                    .width(Length::Fill),
                button(
                    text("Continue in a new chat")
                        .size(size::LABEL)
                        .font(style::ui_strong())
                )
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::primary)
                .on_press(ChatMessage::Continue),
            ]
            .spacing(space::L)
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([space::M, space::XL]))
        .style(style::well(focused))
        .into()
    }

    pub fn view(&self, id: u64, mode: style::Mode, focused: bool) -> Element<'_, Message> {
        let settings = style::prose(mode, focused, size::PROSE);
        let mut items = column![].spacing(space::XXL);
        if self.transcript.items.is_empty() {
            items = items.push(self.welcome());
        }
        for (index, item) in self.transcript.items.iter().enumerate() {
            items = items.push(match self.marks_of(index) {
                Some((marks, current)) => {
                    container(self.found_view(item, marks, current, mode, focused))
                        .id(Self::item_id(id, index))
                        .width(Length::Fill)
                        .into()
                }
                None => self.item_view(index, item, settings, focused),
            });
        }
        if self.retryable().is_some() {
            let failure = self
                .transcript
                .items
                .iter()
                .rev()
                .find_map(|item| match item {
                    Item::Error { text } => Some(text.as_str()),
                    _ => None,
                });
            let advice = failure.and_then(|text| crate::chat::failure::advice(self.agent, text));
            let mut next = row![].spacing(space::L).align_y(iced::Alignment::Center);
            next = next.push(
                button(
                    text("Retry")
                        .size(size::LABEL)
                        .font(style::ui_strong())
                        .style(style::inherit),
                )
                .padding(Padding::from([space::XS, space::XL]))
                .style(style::secondary)
                .on_press(ChatMessage::Retry),
            );
            if let Some(advice) = advice {
                next = next.push(
                    text(advice)
                        .size(size::LABEL)
                        .style(style::muted)
                        .width(Length::Fill),
                );
            }
            items = items.push(next);
        }
        items = items.extend(self.notes_view());

        let notice = |words: String| {
            container(text(words).size(size::LABEL))
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(style::notice)
        };
        let mut foot = column![].spacing(space::M);
        let imported = self.transcript.origin.is_some();
        // Down here and not under the agent's name, because a short pane
        // cuts that part and never this one.
        if !imported && self.transcript.items.is_empty() {
            foot = foot.extend(self.copy_view(id));
        }
        if let Some(origin) = &self.transcript.origin {
            foot = foot.push(self.imported_bar(origin, focused));
        } else if self.agent.asks_trust() && !self.trusted {
            foot = foot.push(
                container(
                    row![
                        text("Trust this folder? Until you do, its own agent settings, hooks and skills do not load.")
                            .size(size::LABEL)
                            .style(style::muted)
                            .width(Length::Fill),
                        button(text("Trust").size(size::LABEL).font(style::ui_strong()).style(style::inherit))
                            .padding(Padding::from([space::XS, space::XL]))
                            .style(style::secondary)
                            .on_press(ChatMessage::Trust),
                    ]
                    .spacing(space::L)
                    .align_y(iced::Alignment::Center),
                )
                .padding(Padding::from([space::M, space::XL]))
                .style(style::well(focused)),
            );
        }
        if self.local_only && !imported {
            foot = foot.push(notice(String::from(
                "This chat stays on a model that runs on this Mac.",
            )));
        }
        // An imported chat has no message box: it carries on in a new chat.
        if !imported {
            if !self.available.contains(&self.agent) {
                foot = foot.push(notice(crate::chat::harness::missing(self.agent)));
            }
            if let Some(note) = self
                .local_note
                .as_deref()
                .filter(|_| self.agent == Agent::Local)
            {
                foot = foot.push(notice(String::from(note)));
            }
            foot = foot.extend(self.copy_notice());
            foot = foot.extend(self.permit_view());
            foot = foot.extend(self.limit_view());
            foot = foot.extend(self.choose_view());
            let total = usage_line(&self.transcript.total);
            foot = foot.push(self.composer(id, focused)).push(
                container(
                    text(match total.is_empty() {
                        true => String::new(),
                        false => format!("This chat: {total}"),
                    })
                    .size(size::META)
                    .style(style::muted),
                )
                .padding(Padding::default().left(space::L)),
            );
        }

        // A chat with nothing in it has the message box in the middle of
        // the pane, under the agent's name. The box stays the second part of
        // the column either way, so it keeps the keyboard when it moves.
        let empty = self.transcript.items.is_empty();
        let said: Element<'_, ChatMessage> = match empty {
            true => container(items.max_width(measure::READING))
                .center_x(Length::Fill)
                .align_bottom(Length::FillPortion(2))
                .padding(Padding::from([space::HUGE, space::HUGE]).bottom(space::XXL))
                .into(),
            false => scroll::anchored(
                container(items.max_width(measure::READING))
                    .center_x(Length::Fill)
                    .padding(Padding::from([space::HUGE, space::HUGE]).bottom(space::XXL)),
                Self::transcript_id(id),
            )
            .into(),
        };
        let below = empty.then(|| {
            iced::widget::Space::new()
                .height(Length::FillPortion(3))
                .into()
        });
        let find = self.find_bar(id).map(|bar| {
            container(container(bar).max_width(measure::READING))
                .center_x(Length::Fill)
                .padding(Padding::from([space::M, space::HUGE]).bottom(space::NONE))
                .into()
        });
        let page: Element<'_, ChatMessage> = column![]
            .extend(find)
            .push(said)
            .push(
                container(foot.max_width(measure::READING))
                    .center_x(Length::Fill)
                    .padding(Padding::from([space::NONE, space::HUGE]).bottom(space::L)),
            )
            .extend(below)
            .into();
        page.map(move |message| Message::Chat(id, message))
    }
}

/// The marker a state is drawn with. Each differs from the others by its
/// shape as well as its colour: a ring, a square, a bar and a dot.
pub fn marker(state: State) -> Option<Step> {
    match state {
        State::NeedsInput => Some(Step::Waiting),
        State::Blocked => Some(Step::Failed),
        State::Ready => Some(Step::Ready),
        State::Running => Some(Step::Running),
        State::Idle => None,
    }
}

/// One thing an agent did: a marker, then what it was.
fn step<'a>(kind: Step, what: impl Into<Element<'a, ChatMessage>>) -> Element<'a, ChatMessage> {
    row![
        container(style::dot(kind)).padding(Padding::default().top(space::S)),
        what.into()
    ]
    .spacing(space::L)
    .into()
}

/// Draws an agent's Markdown with the shell's own code blocks.
struct ProseViewer;

impl<'a> markdown::Viewer<'a, ChatMessage> for ProseViewer {
    fn on_link_click(url: markdown::Uri) -> ChatMessage {
        ChatMessage::Link(url)
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
    ) -> Element<'a, ChatMessage> {
        style::paragraph(settings, text, ChatMessage::Link)
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, ChatMessage> {
        style::heading(settings, level, text, index, ChatMessage::Link)
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, ChatMessage> {
        let copy = ChatMessage::Copy(code.trim_end().to_string());
        style::code_card(language, lines, settings, copy, ChatMessage::Link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pane on Claude Code with a turn running in a group of its own, so
    /// stopping it stops only a made-up sleep.
    fn running_claude(billed: crate::chat::billing::Billing) -> (ChatPane, std::process::Child) {
        use std::os::unix::process::CommandExt;
        let mut pane = ChatPane::new(Agent::Claude, None, Mode::Edit, true, Transcript::default());
        let child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = i32::try_from(child.id()).unwrap();
        pane.transcript.send(String::from("hello"));
        pane.run = Some(Run { id: 1, group });
        pane.billed = billed;
        (pane, child)
    }

    fn init(source: &str) -> RunEvent {
        let line = format!(
            r#"{{"type":"system","subtype":"init","session_id":"s-1","apiKeySource":"{source}"}}"#
        );
        RunEvent {
            pane: 1,
            run: 1,
            output: RunOutput::Line(line),
        }
    }

    #[test]
    fn a_key_reported_on_the_login_stops_the_turn_and_says_why() {
        use crate::chat::billing::Billing;
        let (mut pane, mut child) = running_claude(Billing::Login);
        assert!(pane.receive(init("apiKeyHelper")));
        assert!(pane.run.is_none());
        assert!(child.wait().is_ok_and(|status| !status.success()));
        assert!(matches!(
            pane.transcript.items.last(),
            Some(Item::Error { text }) if text.starts_with("Stopped") && text.contains("apiKeyHelper")
        ));
        // The login itself goes on, and so does a source this app does not know.
        let (mut pane, mut child) = running_claude(Billing::Login);
        assert!(!pane.receive(init("none")));
        assert!(!pane.receive(init("keyring")));
        assert!(pane.run.is_some());
        assert!(matches!(
            pane.transcript.items.last(),
            Some(Item::Note { text }) if text.contains("keyring")
        ));
        pane.stop();
        let _ = child.wait();
    }

    #[test]
    fn a_chat_has_one_state_and_each_state_its_own_marker() {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        assert_eq!((pane.state(), pane.activity()), (State::Idle, None));
        assert_eq!(pane.status_note(), "Idle");
        pane.transcript.send(String::from("tidy the import"));
        pane.run = Some(Run { id: 1, group: 0 });
        assert_eq!(pane.activity(), Some(Step::Running));
        // The turn ends on a question.
        pane.transcript
            .apply(AgentEvent::Text(String::from("Which file do you mean?")));
        let exit = RunOutput::Exit {
            code: Some(0),
            stderr: String::new(),
        };
        assert!(pane.receive(RunEvent {
            pane: 1,
            run: 1,
            output: exit,
        }));
        assert!(pane.ended.is_some());
        assert_eq!(pane.state(), State::NeedsInput);
        assert_eq!(pane.activity(), Some(Step::Waiting));
        // The same words in a chat restored from disk ask for nobody.
        pane.ended = None;
        assert_eq!(pane.state(), State::Idle);
        pane.unread = true;
        assert_eq!(pane.activity(), Some(Step::Ready));
        assert_eq!(pane.status_note(), "Ready");
        pane.transcript
            .start_failed(String::from("usage limit reached"));
        assert_eq!(pane.activity(), Some(Step::Failed));
        assert_eq!(pane.status_note(), "Blocked");
        let markers: std::collections::HashSet<_> = State::ALL
            .into_iter()
            .map(|state| marker(state).map(|step| format!("{step:?}")))
            .collect();
        assert_eq!(markers.len(), State::ALL.len());
    }

    #[test]
    fn only_an_empty_chat_switches_agent() {
        let mut pane = ChatPane::new(
            Agent::Codex,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        pane.next_agent();
        assert_eq!(pane.agent, Agent::Gemini);
        pane.next_agent();
        assert_eq!(pane.agent, Agent::Antigravity);
        pane.transcript.send(String::from("hi"));
        pane.next_agent();
        assert_eq!(pane.agent, Agent::Antigravity);
    }

    #[test]
    fn the_agent_button_skips_agents_that_are_not_installed() {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        pane.available = vec![Agent::Claude, Agent::Antigravity];
        pane.next_agent();
        assert_eq!(pane.agent, Agent::Antigravity);
        pane.next_agent();
        assert_eq!(pane.agent, Agent::Claude);
        // Retry is offered only after a turn that failed or was stopped.
        assert_eq!(pane.retryable(), None);
        pane.transcript.send(String::from("why?"));
        assert_eq!(pane.retryable(), None);
        pane.transcript.items.push(Item::Error {
            text: String::from("usage limit reached"),
        });
        assert_eq!(pane.retryable(), Some("why?"));
        // A chat on a sensitive issue never moves to a hosted agent.
        pane.agent = Agent::Local;
        pane.available = vec![Agent::Claude, Agent::Qwen, Agent::Local];
        pane.keep_where(|agent| agent.runs_locally());
        for _ in 0..3 {
            pane.next_agent();
            assert!(pane.agent.runs_locally());
        }
        // Qwen Code pointed at a hosted model is hosted, whatever its name.
        pane.available = vec![Agent::Claude, Agent::Qwen, Agent::Local];
        pane.keep_where(|agent| agent == Agent::Local);
        assert_eq!(pane.available, vec![Agent::Local]);
    }

    #[test]
    fn a_local_only_chat_sends_nothing_to_a_hosted_agent() {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        // However a hosted agent came to be chosen, the send is refused.
        pane.local_only = true;
        pane.draft = text_editor::Content::with_text("summarise the payroll file");
        let (sender, mut sent) = tokio::sync::mpsc::unbounded_channel();
        pane.send(1, 1, None, &sender);
        assert!(!pane.is_running());
        assert!(sent.try_recv().is_err());
        assert_eq!(
            pane.transcript.items.last(),
            Some(&Item::Error {
                text: String::from(
                    "This chat is local only. Claude Code is not a model on this Mac. Nothing was sent."
                )
            })
        );
        assert_eq!(pane.retryable(), Some("summarise the payroll file"));
    }

    #[test]
    fn a_running_chat_keeps_its_model_and_a_new_agent_starts_on_its_default() {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        assert_eq!(pane.model_label(), Some("Default model"));
        let choices = Agent::Claude.models();
        pane.next_model();
        assert_eq!(pane.model, choices.first().cloned());
        // A chat with a conversation in it may still change model.
        pane.transcript.send(String::from("hi"));
        pane.run = Some(Run { id: 1, group: 0 });
        pane.next_model();
        assert_eq!(pane.model, choices.first().cloned());
        pane.run = None;
        pane.next_model();
        assert_eq!(pane.model, choices.get(1).cloned());
        pane.transcript = Transcript::default();
        pane.next_agent();
        assert_eq!(pane.model, None);
    }

    #[test]
    fn a_model_in_an_unsupported_layout_never_reaches_the_footer_launch_or_ledger() {
        for agent in [Agent::Qwen, Agent::Gemini] {
            let mut pane = ChatPane::new(agent, None, Mode::ReadOnly, false, Transcript::default());
            pane.model = Some(String::from("not-used-by-this-agent"));
            assert_eq!(
                pane.model.as_deref(),
                Some("not-used-by-this-agent"),
                "{agent:?}"
            );
            assert_eq!(pane.selected_model(), None, "{agent:?}");
            assert_eq!(pane.model_label(), None, "{agent:?}");
            assert_eq!(pane.run_request(None).model, None, "{agent:?}");
            assert_eq!(pane.ledger_entry(Usage::default()).model, None, "{agent:?}");
            // No turn has begun, so there is no length to keep.
            assert_eq!(pane.ledger_entry(Usage::default()).seconds, None);
            let began = std::time::Instant::now() - std::time::Duration::from_secs(90);
            pane.turn_began = Some(began);
            let kept = pane.ledger_entry(Usage::default()).seconds;
            assert!(kept.is_some_and(|seconds| (90..95).contains(&seconds)));
        }
    }

    #[test]
    fn local_choices_keep_the_label_resume_and_request_in_sync() {
        let mut pane = ChatPane::new(
            Agent::Local,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        pane.local_default = "qwen:9b".into();
        pane.local_choices = vec!["deepseek:8b".into()];
        pane.model = Some("old-unused-layout-hint".into());
        pane.transcript.session_id = Some("local-1-2".into());
        assert_eq!(pane.selected_model(), None);
        assert_eq!(pane.model_label(), Some("qwen:9b"));
        assert_eq!(pane.run_request(None).model.as_deref(), Some("qwen:9b"));
        pane.next_model();
        assert_eq!(pane.model_label(), Some("deepseek:8b"));
        let request = pane.run_request(None);
        assert_eq!(
            Agent::Local.args(&request),
            [
                "--local-agent",
                "--resume",
                "local-1-2",
                "--model",
                "deepseek:8b"
            ]
        );
        assert_eq!(
            pane.ledger_entry(Usage::default()).model.as_deref(),
            Some("deepseek:8b")
        );
        pane.run = Some(Run { id: 1, group: 0 });
        pane.next_model();
        assert_eq!(pane.model_label(), Some("deepseek:8b"));
        pane.run = None;
        pane.next_model();
        assert_eq!(pane.model_label(), Some("qwen:9b"));
    }

    fn local_pane() -> ChatPane {
        let mut pane = ChatPane::new(
            Agent::Local,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        pane.local_default = "qwen:9b".into();
        pane.local_choices = Vec::new();
        pane
    }

    #[test]
    fn a_reopened_chat_keeps_a_tag_the_list_does_not_name() {
        let mut pane = local_pane();
        pane.restore_model(Some("deepseek:8b".into()));
        assert_eq!(pane.model_label(), Some("deepseek:8b"));
        assert_eq!(pane.run_request(None).model.as_deref(), Some("deepseek:8b"));
        assert!(
            pane.local_note
                .as_deref()
                .is_some_and(|note| note.contains("deepseek:8b"))
        );
        // Another agent ignores a Local tag, as before.
        let mut other = ChatPane::new(
            Agent::Qwen,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        other.restore_model(Some("deepseek:8b".into()));
        assert_eq!(other.run_request(None).model, None);
    }

    #[test]
    fn a_refresh_fills_the_list_from_ollama() {
        let mut pane = local_pane();
        assert!(pane.begin_refresh());
        assert!(!pane.begin_refresh(), "one check at a time");
        assert!(!pane.can_refresh_models());
        pane.models_found(Ok(vec!["deepseek:8b".into(), "qwen:9b".into()]));
        assert!(pane.can_refresh_models());
        assert_eq!(pane.local_choices, ["deepseek:8b"]);
        assert_eq!(pane.local_note, None);
        assert_eq!(pane.model_label(), Some("qwen:9b"));
        pane.next_model();
        assert_eq!(pane.model_label(), Some("deepseek:8b"));
    }

    #[test]
    fn a_chat_held_to_this_mac_is_not_offered_a_model_ollama_runs_elsewhere() {
        let found = |tag: &str, remote: Option<&str>| Installed {
            tag: String::from(tag),
            remote: remote.map(String::from),
        };
        let installed = vec![
            found("deepseek:8b", None),
            found("gpt-oss:120b-cloud", None),
            found("mine:1b", Some("https://ollama.com:443")),
            found("qwen:9b", None),
        ];
        let mut pane = local_pane();
        pane.keep_where(|agent| agent == Agent::Local);
        pane.models_found(Ok(installed.clone()));
        let mut seen = Vec::new();
        for _ in 0..4 {
            pane.next_model();
            seen.extend(pane.model_label().map(String::from));
        }
        assert_eq!(seen, ["deepseek:8b", "qwen:9b", "deepseek:8b", "qwen:9b"]);
        let note = pane.local_note.clone().unwrap_or_default();
        assert!(note.contains("gpt-oss:120b-cloud, mine:1b"), "{note}");
        // One chosen before the chat knew is refused at the send.
        pane.model = Some(String::from("mine:1b"));
        let (sender, _events) = tokio::sync::mpsc::unbounded_channel();
        pane.draft = text_editor::Content::with_text("the figures");
        pane.send(1, 1, None, &sender);
        assert!(!pane.is_running());
        let told =
            "This chat is local only. Ollama runs mine:1b on another machine. Nothing was sent.";
        assert!(matches!(pane.transcript.items.last(), Some(Item::Error { text }) if text == told));
        // Any other chat may use them.
        let mut free = local_pane();
        free.models_found(Ok(installed));
        assert_eq!(free.model_choices().len(), 3);
    }

    #[test]
    fn offline_empty_and_removed_each_say_something_different() {
        let mut pane = local_pane();
        pane.models_found(Ok(vec!["deepseek:8b".into(), "qwen:9b".into()]));
        pane.next_model();

        pane.models_found(Err("Cannot reach Ollama at http://127.0.0.1:11434.".into()));
        let offline = pane.local_note.clone().unwrap_or_default();
        assert!(offline.contains("Cannot reach Ollama"), "{offline}");
        assert_eq!(
            pane.local_choices,
            ["deepseek:8b"],
            "an offline check keeps the list"
        );
        assert_eq!(pane.model_label(), Some("deepseek:8b"));

        pane.models_found(Ok(vec!["qwen:9b".into(), "llama:3b".into()]));
        let removed = pane.local_note.clone().unwrap_or_default();
        assert!(
            removed.contains("deepseek:8b is no longer installed"),
            "{removed}"
        );
        assert_eq!(
            pane.model_label(),
            Some("deepseek:8b"),
            "never switched quietly"
        );
        assert_eq!(pane.local_choices, ["deepseek:8b", "llama:3b"]);

        pane.models_found(Ok(Vec::new()));
        let empty = pane.local_note.clone().unwrap_or_default();
        assert!(empty.contains("no models installed"), "{empty}");
        assert_eq!(pane.model_label(), Some("deepseek:8b"));
        assert!(offline != removed && removed != empty && offline != empty);
    }

    #[test]
    fn only_a_local_chat_checks_ollama() {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        assert!(!pane.begin_refresh());
    }

    #[test]
    fn an_explicit_supported_model_reaches_the_footer_launch_and_ledger() {
        for (agent, flag, value) in [
            (Agent::Claude, "--model", "layout-model"),
            (Agent::Codex, "-c", "model=\"layout-model\""),
        ] {
            let mut pane = ChatPane::new(agent, None, Mode::ReadOnly, false, Transcript::default());
            pane.model = Some(String::from(" layout-model "));
            assert_eq!(pane.model_label(), Some("layout-model"), "{agent:?}");
            let request = pane.run_request(None);
            assert_eq!(request.model.as_deref(), Some("layout-model"), "{agent:?}");
            assert!(
                agent
                    .args(&request)
                    .windows(2)
                    .any(|args| args == [flag, value]),
                "{agent:?}"
            );
            assert_eq!(
                pane.ledger_entry(Usage::default()).model.as_deref(),
                Some("layout-model"),
                "{agent:?}"
            );
        }
    }
}
