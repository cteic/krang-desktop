//! The work pane: a project's Krang Work issues. It reads the tracker and
//! never writes to it.

use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding, Task};

use crate::shell::projects::name_of;
use crate::style::{self, size, space};
use crate::work::{self, Issue, Readiness};

use super::Message;

#[derive(Debug, Clone)]
pub enum WorkMessage {
    Refresh,
    Loaded(Arc<Result<Vec<Issue>, String>>),
    /// Open an issue's details, or close them when it is open.
    Select(String),
    /// Show every project's issues, or only this project's.
    Everything(bool),
}

pub struct WorkPane {
    /// The project's folder. Its name picks the tracker's project.
    pub directory: Option<String>,
    pub everything: bool,
    issues: Vec<Issue>,
    error: Option<String>,
    loading: bool,
    selected: Option<String>,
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
        };
        (pane, load(id))
    }

    fn folder(&self) -> Option<String> {
        self.directory
            .as_deref()
            .map(name_of)
            .filter(|_| !self.everything)
    }

    pub fn update(&mut self, id: u64, message: WorkMessage) -> Task<Message> {
        match message {
            WorkMessage::Refresh => {
                self.loading = true;
                return load(id);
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
            WorkMessage::Everything(everything) => self.everything = everything,
        }
        Task::none()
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

    /// Whether an agent may start on an issue now, and why not when not.
    fn standing(&self, issue: &Issue) -> String {
        match work::readiness(issue, &self.issues) {
            Readiness::Ready => String::from("Approved, unclaimed and waiting on nothing."),
            Readiness::NotApproved => format!(
                "Not approved. Only you approve: krang issue approve {}",
                issue.id
            ),
            Readiness::Blocked(by) => format!("Waits on {}.", by.join(", ")),
            Readiness::Claimed(worker) => format!("{worker} is working on it."),
            Readiness::InReview => format!(
                "Submitted. Only you accept: krang issue review {} --accept",
                issue.id
            ),
        }
    }

    fn details<'a>(&'a self, issue: &'a Issue) -> Element<'a, Message> {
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
        container(body.push(label(self.standing(issue)).style(style::muted)))
            .padding(Padding::from([space::M, space::XL]).bottom(space::XL))
            .width(Length::Fill)
            .style(style::well(false))
            .into()
    }

    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let scope = |words, everything: bool| {
            button(label(words).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::toggle(self.everything == everything))
                .on_press(Message::Work(id, WorkMessage::Everything(everything)))
        };
        let mut head = row![].spacing(space::M).align_y(iced::Alignment::Center);
        if let Some(directory) = &self.directory {
            head = head.push(scope(name_of(directory), false));
        }
        head = head
            .push(scope(String::from("Every project"), true))
            .push(Space::new().width(Length::Fill))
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
        let rows = work::listed(&self.issues, self.folder().as_deref());
        if rows.is_empty() && self.error.is_none() && !self.loading {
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
                body = body.push(self.details(issue));
            }
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }
}

/// Asks `krang` for the issues, off the window's thread.
fn load(id: u64) -> Task<Message> {
    Task::perform(
        async {
            let asked = tokio::task::spawn_blocking(|| {
                let path = crate::chat::runner::agent_path(
                    dirs::home_dir().as_deref(),
                    std::env::var("PATH").ok().as_deref(),
                );
                let named = std::env::var_os(work::ENV_BIN).filter(|value| !value.is_empty());
                let program = work::program(named.map(Into::into), &path)
                    .ok_or_else(|| String::from("the krang command was not found"))?;
                work::fetch(&program)
            });
            asked.await.unwrap_or_else(|error| Err(error.to_string()))
        },
        move |result| Message::Work(id, WorkMessage::Loaded(Arc::new(result))),
    )
}
