//! The work pane: a project's Krang Work issues, and a way to start an
//! agent on one that is ready. It reads the tracker and never writes to it.

use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::shell::projects::name_of;
use crate::shell::worktree::Place;
use crate::style::{self, size, space};
use crate::work::checkin::Session;
use crate::work::{self, Issue, Readiness};

use super::Message;

mod plan;
#[cfg(test)]
mod plan_tests;
mod plan_view;

pub use plan::PlanMessage;

#[derive(Debug, Clone)]
pub enum WorkMessage {
    Refresh,
    Loaded(Arc<Result<Vec<Issue>, String>>),
    /// Open an issue's details, or close them when it is open.
    Select(String),
    /// Show every project's issues, or only this project's.
    Everything(bool),
    /// Open a chat on this agent with the issue as its first message.
    Start(String, Agent),
    /// The worktree for a started issue was made, or could not be.
    Placed(String, Agent, Arc<Result<Place, String>>),
    /// The plan: the queue and what it is laid out from.
    Plan(PlanMessage),
}

pub struct WorkPane {
    /// The project's folder. Its name picks the tracker's project.
    pub directory: Option<String>,
    pub everything: bool,
    issues: Vec<Issue>,
    error: Option<String>,
    loading: bool,
    selected: Option<String>,
    /// The issue whose worktree is being made now.
    starting: Option<String>,
    pub plan: plan::Plan,
}

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

impl WorkPane {
    pub fn new(id: u64, directory: Option<String>, everything: bool) -> (Self, Task<Message>) {
        let pane = Self {
            directory,
            everything,
            issues: Vec::new(),
            error: None,
            loading: true,
            selected: None,
            starting: None,
            plan: plan::Plan::new(),
        };
        (pane, Task::batch([load(id), plan::load(id)]))
    }

    /// The name of the pane's project folder, whatever the list shows.
    fn folder_name(&self) -> Option<String> {
        self.directory.as_deref().map(name_of)
    }

    fn folder(&self) -> Option<String> {
        self.directory
            .as_deref()
            .map(name_of)
            .filter(|_| !self.everything)
    }

    pub fn issue(&self, id: &str) -> Option<&Issue> {
        self.issues.iter().find(|issue| issue.id == id)
    }

    /// The first issue an agent may start on, for the self-test. None
    /// until the issues have loaded.
    pub fn first_ready(&self) -> Option<&Issue> {
        let rows = work::listed(&self.issues, self.folder().as_deref());
        let ready =
            |(_, issue): &(usize, &Issue)| work::readiness(issue, &self.issues) == Readiness::Ready;
        rows.into_iter().find(ready).map(|(_, issue)| issue)
    }

    pub fn update(&mut self, id: u64, message: WorkMessage) -> Task<Message> {
        match message {
            WorkMessage::Refresh => {
                self.loading = true;
                return Task::batch([load(id), plan::load(id)]);
            }
            WorkMessage::Loaded(result) => {
                self.loading = false;
                match &*result {
                    Ok(issues) => {
                        self.issues = issues.clone();
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error.clone()),
                }
            }
            WorkMessage::Select(issue) => {
                let open = self.selected.as_deref() == Some(issue.as_str());
                self.selected = (!open).then_some(issue);
            }
            WorkMessage::Everything(everything) => {
                self.everything = everything;
                self.plan.showing = false;
            }
            // The window makes the worktree and opens the chat, see
            // `App::work`.
            WorkMessage::Start(issue, _) => self.starting = Some(issue),
            WorkMessage::Placed(issue, agent, place) => {
                self.not_starting();
                if let Ok(place) = &*place {
                    self.plan.started(&issue, agent, place);
                }
            }
            WorkMessage::Plan(message) => self.plan.update(message, &self.issues),
        }
        Task::none()
    }

    #[cfg(test)]
    pub fn is_starting(&self) -> bool {
        self.starting.is_some()
    }

    /// No worktree is being made any more, whether or not one was.
    pub fn not_starting(&mut self) {
        self.starting = None;
    }

    pub fn status_note(&self) -> String {
        match (&self.error, self.loading) {
            (_, true) => String::from("Loading"),
            (Some(_), _) => String::from("Failed"),
            _ => format!(
                "{} open",
                work::listed(&self.issues, self.folder().as_deref()).len()
            ),
        }
    }

    pub fn context(&self) -> String {
        self.folder()
            .unwrap_or_else(|| String::from("every project"))
    }

    /// What the person may do with an issue now, and why not when not.
    fn actions<'a>(
        &'a self,
        id: u64,
        issue: &'a Issue,
        available: &[Agent],
    ) -> Element<'a, Message> {
        let why = match work::readiness(issue, &self.issues) {
            Readiness::Ready => None,
            Readiness::NotApproved => Some(format!(
                "Not approved. Only you approve: krang issue approve {}",
                issue.id
            )),
            Readiness::Blocked(by) => Some(format!("Waits on {}.", by.join(", "))),
            Readiness::Claimed(worker) => Some(format!("{worker} is working on it.")),
            Readiness::InReview => Some(format!(
                "Submitted. Only you accept: krang issue review {} --accept",
                issue.id
            )),
        };
        if let Some(why) = why {
            return label(why).style(style::muted).into();
        }
        if self.starting.is_some() {
            return label("Making a worktree and a branch for this issue...")
                .style(style::muted)
                .into();
        }
        let agents = work::agents_for(issue, available);
        let mut starts = row![].spacing(space::M);
        for agent in &agents {
            let start = WorkMessage::Start(issue.id.clone(), *agent);
            starts = starts.push(
                button(label(format!("Start with {}", agent.label())).style(style::inherit))
                    .padding(Padding::from([space::XS, space::XL]))
                    .style(style::secondary)
                    .on_press(Message::Work(id, start)),
            );
        }
        let note = match (issue.sensitive, agents.is_empty()) {
            (true, true) => {
                "Sensitive: it may go only to a model on this Mac, and none is installed."
            }
            (true, false) => "Sensitive: offered only to models that run on this Mac.",
            (false, true) => "No agent is installed.",
            (false, false) => {
                "The chat opens in a new worktree on its own branch, read only, with the issue typed in. You send it."
            }
        };
        let mut queue = row![].spacing(space::M);
        let queued = self.plan.queue.position(&issue.id);
        for agent in agents.iter().filter(|_| queued.is_none()) {
            let add = WorkMessage::Plan(PlanMessage::Add(issue.id.clone(), *agent));
            queue = queue.push(
                button(label(format!("Queue for {}", agent.label())).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::quiet)
                    .on_press(Message::Work(id, add)),
            );
        }
        let mut actions = column![starts.wrap(), label(note).style(style::muted)];
        actions = match queued.map(|at| self.plan.queue.items[at].agent) {
            Some(agent) => actions.push(
                label(format!("In the plan queue for {}.", agent.label())).style(style::muted),
            ),
            None => actions.push(queue.wrap()),
        };
        actions.spacing(space::M).into()
    }

    fn details<'a>(
        &'a self,
        id: u64,
        issue: &'a Issue,
        available: &[Agent],
    ) -> Element<'a, Message> {
        let mut body = column![].spacing(space::M);
        if !issue.description.trim().is_empty() {
            body = body.push(label(issue.description.trim()));
        }
        let lists = [
            ("Done when", &issue.criteria),
            ("Evidence", &issue.evidence),
            ("Pull requests", &issue.prs),
        ];
        for (name, lines) in lists {
            if lines.is_empty() {
                continue;
            }
            body = body.push(text(name).size(size::META).style(style::muted));
            for line in lines {
                body = body.push(label(format!("•  {line}")));
            }
        }
        if let Some(handoff) = &issue.handoff {
            body = body.push(text("Handoff").size(size::META).style(style::muted));
            body = body.push(label(handoff.as_str()));
        }
        container(body.push(self.actions(id, issue, available)))
            .padding(Padding::from([space::M, space::XL]).bottom(space::XL))
            .width(Length::Fill)
            .style(style::well(false))
            .into()
    }

    /// `sessions` is the chats in the window, for the plan's check-in.
    pub fn view<'a>(
        &'a self,
        id: u64,
        available: &[Agent],
        sessions: &[Session],
    ) -> Element<'a, Message> {
        let planning = self.plan.showing;
        let scope = |words, everything: bool| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(!planning && self.everything == everything))
                .on_press(Message::Work(id, WorkMessage::Everything(everything)))
        };
        let mut head = row![].spacing(space::M).align_y(iced::Alignment::Center);
        if let Some(directory) = &self.directory {
            head = head.push(scope(name_of(directory), false));
        }
        let queued = self.plan.queue.items.len();
        let plan = match queued {
            0 => String::from("Plan"),
            queued => format!("Plan · {queued}"),
        };
        head = head
            .push(scope(String::from("Every project"), true))
            .push(
                button(label(plan).style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::toggle(planning))
                    .on_press(Message::Work(
                        id,
                        WorkMessage::Plan(PlanMessage::Show(true)),
                    )),
            )
            .push(Space::new().width(Length::Fill))
            .extend(self.directory.is_some().then(|| {
                button(label("Worktrees").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::quiet)
                    .on_press(Message::ShowWorktrees(Some(id)))
                    .into()
            }))
            .push(
                button(label("Refresh").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::quiet)
                    .on_press(Message::Work(id, WorkMessage::Refresh)),
            );
        let mut body = column![head].spacing(space::XS);
        if let Some(error) = &self.error {
            body = body.push(
                container(label(format!("Krang Work did not answer: {error}")))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        }
        if planning {
            body = body.push(self.plan_view(id, available, sessions));
        }
        let rows = match planning {
            true => Vec::new(),
            false => work::listed(&self.issues, self.folder().as_deref()),
        };
        if rows.is_empty() && self.error.is_none() && !self.loading && !planning {
            body = body.push(label("No open issues here.").style(style::muted));
        }
        let mut heading = None;
        for (section, issue) in rows {
            if heading != Some(section) {
                heading = Some(section);
                body = body.push(
                    container(
                        text(work::SECTIONS[section])
                            .size(size::META)
                            .style(style::muted),
                    )
                    .padding(Padding::default().top(space::L)),
                );
            }
            let selected = self.selected.as_deref() == Some(issue.id.as_str());
            let mut notes = vec![issue.priority.label().to_string()];
            notes.extend(issue.sensitive.then(|| String::from("sensitive")));
            notes.extend(issue.claimed_by.clone());
            notes.retain(|note| !note.is_empty());
            let line = row![
                text(issue.id.as_str())
                    .size(size::MONO)
                    .font(style::mono())
                    .style(style::muted),
                label(issue.title.as_str())
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::None),
                text(notes.join(" · ")).size(size::META).style(style::muted),
            ]
            .spacing(space::L)
            .align_y(iced::Alignment::Center);
            body = body.push(
                button(line)
                    .width(Length::Fill)
                    .padding(Padding::from([space::S, space::M]))
                    .style(style::list_row(selected))
                    .on_press(Message::Work(id, WorkMessage::Select(issue.id.clone()))),
            );
            if selected {
                body = body.push(self.details(id, issue, available));
            }
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .id(Self::scroll_id(id))
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    /// The name of the pane's scrolling area, for the self-test.
    pub fn scroll_id(id: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("work-{id}"))
    }
}

/// The `krang` program to ask, or why there is none.
pub(super) fn krang() -> Result<std::path::PathBuf, String> {
    let path = crate::chat::runner::agent_path(
        dirs::home_dir().as_deref(),
        std::env::var("PATH").ok().as_deref(),
    );
    let named = std::env::var_os(work::ENV_BIN).filter(|value| !value.is_empty());
    work::program(named.map(Into::into), &path)
        .ok_or_else(|| String::from("the krang command was not found"))
}

/// Asks `krang` for the issues, off the window's thread.
fn load(id: u64) -> Task<Message> {
    Task::perform(
        async {
            let asked = tokio::task::spawn_blocking(|| work::fetch(&krang()?));
            asked.await.unwrap_or_else(|error| Err(error.to_string()))
        },
        move |result| Message::Work(id, WorkMessage::Loaded(Arc::new(result))),
    )
}

/// These tests lay the pane out without a window, with iced's own test
/// simulator. It finds a text by its exact words and clicks its middle, so
/// a test fails when a control is missing, hidden or sends the wrong thing.
#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;

    const PANE: u64 = 7;
    const FOLDER: &str = "/Users/demo/src/demo-api";
    const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Qwen];

    const LISTING: &str = r#"[
      {"id":"DEMO-12","title":"Keep rows with a blank date","status":"todo","project":"demo-api",
       "priority":"high","sensitivity":"normal","approved":true,
       "description":"The import drops every row whose date is blank.",
       "acceptance_criteria":["A row with a blank date is imported"]},
      {"id":"DEMO-9","title":"Stream the export","status":"in_progress","project":"demo-api",
       "priority":"medium","sensitivity":"normal","approved":true,"claimed_by":"codex"},
      {"id":"DEMO-7","title":"Document the import format","status":"in_review","project":"demo-api",
       "priority":"low","sensitivity":"normal","approved":true,"claimed_by":"claude-code"},
      {"id":"DEMO-14","title":"Reconcile the payroll export","status":"todo","project":"demo-api",
       "priority":"urgent","sensitivity":"sensitive","approved":true},
      {"id":"DEMO-16","title":"Try a column diff view","status":"backlog","project":"demo-api",
       "priority":"low","sensitivity":"normal","approved":false},
      {"id":"TIDE-3","title":"Show the next low tide","status":"todo","project":"tide-times",
       "priority":"medium","sensitivity":"normal","approved":true}
    ]"#;

    /// A pane that holds made-up issues and asked no tracker for them.
    fn pane() -> WorkPane {
        WorkPane {
            directory: Some(String::from(FOLDER)),
            everything: false,
            issues: work::parse(LISTING).unwrap_or_default(),
            error: None,
            loading: false,
            selected: None,
            starting: None,
            plan: plan::Plan::for_test(),
        }
    }

    fn shows(pane: &WorkPane, available: &[Agent], words: &str) -> bool {
        simulator(pane.view(PANE, available, &[]))
            .find(words)
            .is_ok()
    }

    /// Clicks the text that reads `words`, gives the pane every message the
    /// click sent, and returns them.
    fn click(pane: &mut WorkPane, available: &[Agent], words: &str) -> Vec<WorkMessage> {
        let mut ui = simulator(pane.view(PANE, available, &[]));
        let clicked = ui.click(words);
        assert!(clicked.is_ok(), "nothing to click reads {words:?}");
        let sent: Vec<WorkMessage> = ui
            .into_messages()
            .filter_map(|message| match message {
                Message::Work(PANE, sent) => Some(sent),
                _ => None,
            })
            .collect();
        for message in &sent {
            let _ = pane.update(PANE, message.clone());
        }
        sent
    }

    #[test]
    fn the_list_shows_each_heading_and_the_projects_issues() {
        let pane = pane();
        for heading in work::SECTIONS {
            assert!(shows(&pane, &AGENTS, heading), "no heading {heading}");
        }
        for id in ["DEMO-12", "DEMO-9", "DEMO-7", "DEMO-14", "DEMO-16"] {
            assert!(shows(&pane, &AGENTS, id), "no row for {id}");
        }
        assert!(shows(&pane, &AGENTS, "Stream the export"));
        assert!(shows(&pane, &AGENTS, "urgent · sensitive"));
        assert!(shows(&pane, &AGENTS, "medium · codex"));
        // Another project's issue, and details nobody opened.
        assert!(!shows(&pane, &AGENTS, "TIDE-3"));
        assert!(!shows(&pane, &AGENTS, "Done when"));
        assert_eq!(pane.status_note(), "5 open");
    }

    #[test]
    fn a_click_on_an_issue_opens_its_details_and_a_second_closes_them() {
        let mut pane = pane();
        let sent = click(&mut pane, &AGENTS, "Keep rows with a blank date");
        assert!(matches!(sent.as_slice(), [WorkMessage::Select(id)] if id == "DEMO-12"));
        assert!(shows(
            &pane,
            &AGENTS,
            "The import drops every row whose date is blank."
        ));
        assert!(shows(&pane, &AGENTS, "Done when"));
        assert!(shows(
            &pane,
            &AGENTS,
            "•  A row with a blank date is imported"
        ));
        // The id is part of the same row, so it opens and closes it too.
        let _ = click(&mut pane, &AGENTS, "DEMO-12");
        assert!(!shows(&pane, &AGENTS, "Done when"));
    }

    #[test]
    fn a_ready_issue_offers_each_agent_and_a_click_starts_that_one() {
        let mut pane = pane();
        let _ = click(&mut pane, &AGENTS, "DEMO-12");
        for agent in AGENTS {
            let words = format!("Start with {}", agent.label());
            assert!(shows(&pane, &AGENTS, &words), "no button {words}");
        }
        assert!(!shows(&pane, &AGENTS, "Start with Gemini"));
        let sent = click(&mut pane, &AGENTS, "Start with Codex");
        assert!(matches!(
            sent.as_slice(),
            [WorkMessage::Start(id, Agent::Codex)] if id == "DEMO-12"
        ));
    }

    #[test]
    fn a_sensitive_issue_offers_only_agents_on_this_machine() {
        let mut pane = pane();
        let _ = click(&mut pane, &AGENTS, "DEMO-14");
        assert!(shows(&pane, &AGENTS, "Start with Qwen Code (local)"));
        assert!(!shows(&pane, &AGENTS, "Start with Claude Code"));
        assert!(!shows(&pane, &AGENTS, "Start with Codex"));
        assert!(shows(
            &pane,
            &AGENTS,
            "Sensitive: offered only to models that run on this Mac."
        ));
        let sent = click(&mut pane, &AGENTS, "Start with Qwen Code (local)");
        assert!(matches!(
            sent.as_slice(),
            [WorkMessage::Start(id, Agent::Qwen)] if id == "DEMO-14"
        ));
        // With only hosted agents installed there is nothing to start.
        pane.starting = None;
        let hosted = [Agent::Claude, Agent::Codex];
        assert!(!shows(&pane, &hosted, "Start with Claude Code"));
        assert!(shows(
            &pane,
            &hosted,
            "Sensitive: it may go only to a model on this Mac, and none is installed."
        ));
    }

    #[test]
    fn an_issue_that_is_not_ready_says_why_and_offers_no_start() {
        let mut pane = pane();
        let reasons = [
            (
                "DEMO-16",
                "Not approved. Only you approve: krang issue approve DEMO-16",
            ),
            ("DEMO-9", "codex is working on it."),
            (
                "DEMO-7",
                "Submitted. Only you accept: krang issue review DEMO-7 --accept",
            ),
        ];
        for (id, why) in reasons {
            let _ = click(&mut pane, &AGENTS, id);
            assert!(shows(&pane, &AGENTS, why), "{id} does not say: {why}");
            for agent in AGENTS {
                let words = format!("Start with {}", agent.label());
                assert!(!shows(&pane, &AGENTS, &words), "{id} offers {words}");
            }
        }
    }

    #[test]
    fn every_project_shows_the_other_projects_and_the_name_goes_back() {
        let mut pane = pane();
        let sent = click(&mut pane, &AGENTS, "Every project");
        assert!(matches!(sent.as_slice(), [WorkMessage::Everything(true)]));
        assert!(shows(&pane, &AGENTS, "TIDE-3"));
        assert_eq!(pane.context(), "every project");
        let sent = click(&mut pane, &AGENTS, "demo-api");
        assert!(matches!(sent.as_slice(), [WorkMessage::Everything(false)]));
        assert!(!shows(&pane, &AGENTS, "TIDE-3"));
        assert_eq!(pane.context(), "demo-api");
    }

    #[test]
    fn an_empty_list_and_a_failed_read_each_say_so() {
        let mut pane = pane();
        pane.issues.clear();
        assert!(shows(&pane, &AGENTS, "No open issues here."));
        let failed = WorkMessage::Loaded(Arc::new(Err(String::from("no such command"))));
        let _ = pane.update(PANE, failed);
        assert!(shows(
            &pane,
            &AGENTS,
            "Krang Work did not answer: no such command"
        ));
        assert!(!shows(&pane, &AGENTS, "No open issues here."));
        let sent = click(&mut pane, &AGENTS, "Refresh");
        assert!(matches!(sent.as_slice(), [WorkMessage::Refresh]));
        assert_eq!(pane.status_note(), "Loading");
    }

    /// Draws the pane with an issue open, 820 points wide, and compares
    /// every pixel with the picture kept in `tests/snapshots`. The file
    /// name ends in the renderer that drew it. A missing picture is written
    /// and the test fails, so a person looks at it before it is kept.
    #[test]
    #[ignore = "exact pixels: only checked on the Mac that drew the kept pictures"]
    fn an_open_issue_looks_like_its_kept_picture() {
        let kept = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
        let count = || std::fs::read_dir(&kept).map_or(0, Iterator::count);
        let mut pane = pane();
        let _ = pane.update(PANE, WorkMessage::Select(String::from("DEMO-12")));
        for (mode, name) in [(style::Mode::Dark, "dark"), (style::Mode::Light, "light")] {
            let settings = iced_test::core::Settings {
                default_font: style::ui(),
                default_text_size: style::default_text_size(),
                ..Default::default()
            };
            let view = pane.view(PANE, &AGENTS, &[]);
            let mut ui = iced_test::Simulator::with_size(settings, (820.0, 600.0), view);
            let before = count();
            let same = ui
                .snapshot(&mode.theme())
                .and_then(|shot| shot.matches_image(kept.join(format!("work-open-{name}"))));
            assert!(
                matches!(same, Ok(true)),
                "work-open-{name} changed: {same:?}"
            );
            assert_eq!(count(), before, "work-open-{name} was new: look at it");
        }
    }
}
