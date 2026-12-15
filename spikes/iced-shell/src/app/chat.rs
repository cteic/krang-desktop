//! The chat pane: a transcript over a command-line agent.

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, markdown, row, text, text_editor};
use iced::{Element, Length, Padding};

use crate::chat::event::{AgentEvent, Usage};
use crate::chat::runner::{self, RunEvent, RunOutput};
use crate::chat::transcript::{Item, Status, Transcript};
use crate::chat::{Agent, KdLink, Mode, RunRequest};
use crate::shell::layout::expand_home;
use crate::shell::ledger;
use crate::style::{self, Step, measure, size, space};

use super::{Message, scroll};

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
    Link(String),
    /// Put a reply, or one block of code from it, on the clipboard.
    Copy(String),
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
    /// The model to ask for. None leaves the agent on its own default.
    pub(super) model: Option<String>,
    local_default: String,
    local_choices: Vec<String>,
    pub directory: Option<String>,
    pub mode: Mode,
    pub trusted: bool,
    pub transcript: Transcript,
    pub draft: text_editor::Content,
    run: Option<Run>,
    /// Parsed Markdown for each transcript item that is a message, kept in
    /// step with the transcript so a frame never parses anything.
    rendered: Vec<Option<(usize, markdown::Content)>>,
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
            model: None,
            local_default,
            local_choices,
            directory,
            mode,
            trusted,
            transcript: transcript.restored(),
            draft: text_editor::Content::new(),
            run: None,
            rendered: Vec::new(),
        };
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

    /// Keeps the chat on agents whose model runs on this machine.
    pub fn keep_local(&mut self) {
        self.local_only = true;
        self.available.retain(|agent| agent.runs_locally());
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
        if self.agent == Agent::Local {
            return self.local_choices.clone();
        }
        self.agent.models()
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
        ledger::Entry::now(self.agent, model, self.directory.clone(), usage)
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
        self.transcript.send(prompt.clone());
        let request = self.run_request(kd.as_ref().map(|(link, _)| link.clone()));
        let directory: Option<PathBuf> = self.directory.as_deref().map(expand_home);
        let mut args = self.agent.args(&request);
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
                env: kd.map(|(_, env)| env).unwrap_or_default(),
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
                })
            }
            Err(error) => self.transcript.start_failed(error),
        }
        self.refresh();
    }

    pub fn stop(&mut self) {
        if let Some(run) = self.run.take() {
            runner::stop_group(run.group);
            self.transcript.stop();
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
                for agent_event in self.agent.parse_line(&line) {
                    if let AgentEvent::Done(usage) = &agent_event {
                        self.record(*usage);
                    }
                    self.transcript.apply(agent_event);
                }
                false
            }
            RunOutput::Exit { code, stderr } => {
                self.transcript.exit(code, &stderr);
                self.run = None;
                true
            }
        };
        self.refresh();
        ended
    }

    /// Writes a finished turn to the token ledger. A ledger that cannot be
    /// written never stops the chat.
    fn record(&self, usage: Usage) {
        if usage.is_empty() {
            return;
        }
        let Some(dir) = crate::shell::store::state_dir() else {
            return;
        };
        let entry = self.ledger_entry(usage);
        if let Err(error) = ledger::append(&dir, &entry) {
            eprintln!("krang-shell: could not write the token ledger: {error}");
        }
    }

    /// The note at the right of the pane's status line: what the agent is
    /// doing, and what the chat has cost.
    pub fn status_note(&self) -> String {
        let state = match (self.transcript.status, self.run.is_some()) {
            (_, true) => "Running",
            (Status::Error, _) => "Failed",
            _ => "Ready",
        };
        match self.transcript.total.cost_usd {
            Some(cost) => format!("{state}, ${cost:.2}"),
            None => String::from(state),
        }
    }

    pub fn view(&self, id: u64, mode: style::Mode, focused: bool) -> Element<'_, Message> {
        let message = move |message: ChatMessage| Message::Chat(id, message);
        let settings = style::prose(mode, focused, size::PROSE);

        let mut items = column![].spacing(space::XL);
        for (index, item) in self.transcript.items.iter().enumerate() {
            let element: Element<'_, Message> = match item {
                Item::User { text: said } => row![
                    style::mark(),
                    column![
                        text("You").size(size::META).style(style::muted),
                        text(said.clone())
                            .size(size::ASK)
                            .font(style::ui_strong())
                            .line_height(style::leading::DISPLAY),
                    ]
                    .spacing(space::XXS)
                ]
                .spacing(space::L)
                .into(),
                Item::Assistant { stopped, .. } => {
                    let body: Element<'_, Message> =
                        match self.rendered.get(index).and_then(Option::as_ref) {
                            Some((_, content)) => {
                                markdown::view_with(content.items(), settings, &ProseViewer)
                                    .map(message)
                            }
                            None => Space::new().into(),
                        };
                    if *stopped {
                        column![
                            body,
                            step(
                                Step::Quiet,
                                text("Stopped").size(size::BODY).style(style::muted)
                            )
                        ]
                        .spacing(space::M)
                        .into()
                    } else {
                        body
                    }
                }
                Item::Tool { name, summary, .. } => step(
                    Step::Done,
                    row![
                        text(name.clone())
                            .size(size::BODY)
                            .font(style::ui_strong())
                            .wrapping(text::Wrapping::None),
                        text(summary.clone())
                            .size(size::MONO)
                            .font(style::mono())
                            .style(style::muted),
                    ]
                    .spacing(space::L)
                    .align_y(iced::Alignment::Center),
                ),
                Item::Note { text: note } => text(note.clone())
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
                        container(text(error.clone()).size(size::MONO).font(style::mono()))
                            .padding(Padding::from([space::L, space::XL]))
                            .width(Length::Fill)
                            .style(style::well_bad),
                    ]
                    .spacing(space::M),
                ),
                Item::Usage { usage } => text(usage_line(usage))
                    .size(size::META)
                    .style(style::muted)
                    .into(),
            };
            items = items.push(element);
        }

        let total = usage_line(&self.transcript.total);
        let control = |label, enabled: bool, action| {
            button(
                text(label)
                    .size(size::LABEL)
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding::from([space::XXS, space::M]))
            .style(style::quiet)
            .on_press_maybe(enabled.then(|| message(action)))
        };
        let model = self
            .model_label()
            .map(|label| control(label, self.can_switch_model(), ChatMessage::NextModel).into());
        let summary = row![
            text(if total.is_empty() {
                String::from("Nothing spent in this chat yet.")
            } else {
                format!("This chat: {total}")
            })
            .size(size::LABEL)
            .style(style::muted)
            .width(Length::Fill),
            control(
                self.agent.label(),
                self.can_switch_agent(),
                ChatMessage::NextAgent
            ),
        ]
        .extend(model)
        .push(control(
            match (self.agent.has_tools(), self.mode) {
                (false, _) => "No tools",
                (true, Mode::ReadOnly) => "Read only",
                (true, Mode::Edit) => "Can edit files",
            },
            self.agent.has_tools() && !self.is_running(),
            ChatMessage::ToggleMode,
        ))
        .spacing(space::L)
        .align_y(iced::Alignment::Center);

        let action = if self.is_running() {
            button(
                text("Stop")
                    .size(size::BODY)
                    .font(style::ui_strong())
                    .style(style::inherit),
            )
            .style(style::danger)
            .on_press(message(ChatMessage::Stop))
        } else {
            button(
                text("Send")
                    .size(size::BODY)
                    .font(style::ui_strong())
                    .style(style::inherit),
            )
            .style(style::primary)
            .on_press(message(ChatMessage::Send))
        }
        .padding(Padding::from([space::L, space::XXL]));
        let input = text_editor(&self.draft)
            .id(Self::input_id(id))
            .placeholder("Message the agent. Enter sends, Shift+Enter adds a line.")
            .size(size::BODY)
            .padding(Padding::from([space::L, space::XL]))
            .height(Length::Shrink)
            .max_height(measure::COMPOSER_MAX)
            .style(style::composer)
            .on_action(move |action| message(ChatMessage::Draft(action)))
            .key_binding(move |press| {
                let enter = matches!(
                    press.key,
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                );
                if enter && !press.modifiers.shift() && !press.modifiers.logo() {
                    Some(text_editor::Binding::Custom(message(ChatMessage::Send)))
                } else {
                    text_editor::Binding::from_key_press(press)
                }
            });

        let mut foot = column![].spacing(space::M);
        if self.agent.asks_trust() && !self.trusted {
            foot = foot.push(
                container(
                    row![
                        text("Trust this folder? Until you do, its own agent settings, hooks and skills do not load.")
                            .size(size::LABEL)
                            .width(Length::Fill),
                        button(text("Trust").size(size::LABEL).font(style::ui_strong()).style(style::inherit))
                            .padding(Padding::from([space::XS, space::XL]))
                            .style(style::secondary)
                            .on_press(message(ChatMessage::Trust)),
                    ]
                    .spacing(space::L)
                    .align_y(iced::Alignment::Center),
                )
                .padding(Padding::from([space::M, space::XL]))
                .style(style::notice),
            );
        }
        if self.local_only {
            foot = foot.push(
                container(
                    text("Sensitive issue: this chat stays on a model that runs on this Mac.")
                        .size(size::LABEL),
                )
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(style::notice),
            );
        }
        if !self.available.contains(&self.agent) {
            foot = foot.push(
                container(text(crate::chat::harness::missing(self.agent)).size(size::LABEL))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::notice),
            );
        }
        foot = foot.push(summary).push(
            row![input, action]
                .spacing(space::L)
                .align_y(iced::Alignment::End),
        );

        column![
            scroll::anchored(
                container(items.max_width(measure::READING))
                    .center_x(Length::Fill)
                    .padding(Padding::from([space::HUGE, space::HUGE]).bottom(space::XXL)),
                Self::transcript_id(id),
            ),
            container(foot.max_width(measure::READING))
                .center_x(Length::Fill)
                .padding(Padding::from([space::NONE, space::HUGE]).bottom(space::XL)),
        ]
        .into()
    }
}

/// One thing an agent did: a marker, then what it was.
fn step<'a>(kind: Step, what: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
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
        // A chat on a sensitive issue never moves to a hosted agent.
        pane.agent = Agent::Local;
        pane.available = vec![Agent::Claude, Agent::Qwen, Agent::Local];
        pane.keep_local();
        for _ in 0..3 {
            pane.next_agent();
            assert!(pane.agent.runs_locally());
        }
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
