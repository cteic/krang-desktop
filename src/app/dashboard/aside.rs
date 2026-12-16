//! What stands beside the list of issues: the open chats, the daily
//! briefing and the projects.

use iced::widget::{button, column, container, markdown, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::projects::Projects;
use crate::style::{self, measure, size, space};
use crate::work::briefing;

use super::super::Message;
use super::super::projects::ProjectMessage;
use super::super::sessions::{self, Board};
use super::{DashboardMessage, DashboardPane, label, quiet};

/// How many projects are listed.
const PROJECTS: usize = 8;

impl DashboardPane {
    pub(super) fn aside<'a>(
        &'a self,
        mode: style::Mode,
        focused: bool,
        projects: &'a Projects,
        live: &'a Board,
    ) -> Element<'a, Message> {
        let mut parts = column![].spacing(space::HUGE);
        if !live.rows.is_empty() {
            parts = parts.push(sessions::view(live));
        }
        let parts = parts
            .push(self.briefing(mode, focused))
            .push(self.projects(projects));
        scrollable(
            container(parts).padding(Padding::default().right(space::XL).bottom(space::HUGE)),
        )
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    fn briefing(&self, mode: style::Mode, focused: bool) -> Element<'_, Message> {
        let mut body = column![super::heading("Briefing", None)].spacing(space::M);
        if let Some(error) = &self.briefing.error {
            body = body.push(label(format!(
                "No briefing: krang briefing did not answer ({error}). The rest of the dashboard does not need it."
            )).style(style::muted));
        }
        match (&self.rendered, self.briefing.value.is_some()) {
            (Some(content), _) => {
                // The briefing's own headings sit under the section's, so
                // they are set smaller than in a chat.
                let settings = markdown::Settings {
                    h1_size: size::HEADING.into(),
                    h2_size: size::HEADING.into(),
                    h3_size: size::BODY.into(),
                    ..style::prose(mode, focused, size::BODY)
                };
                body = body.push(markdown::view_with(content.items(), settings, &Prose));
            }
            (None, true) if !self.issues.loading => {
                body = body.push(label(
                    "The briefing is held back: the issue list did not load, so sensitive titles in it cannot be hidden. Show sensitive titles to read it."
                ).style(style::muted));
            }
            (None, _) if self.briefing.loading || self.issues.loading => {
                body = body.push(label("Reading the briefing...").style(style::muted));
            }
            (None, _) => {}
        }
        body.into()
    }

    /// The projects in the rail's order, each with its count of open
    /// issues. A click goes to the project.
    fn projects<'a>(&'a self, projects: &'a Projects) -> Element<'a, Message> {
        let rows = briefing::project_rows(projects, self.issues.value.as_deref(), PROJECTS);
        let mut body = column![super::heading("Projects", None)].spacing(space::XS);
        if rows.is_empty() {
            body =
                body.push(label("No projects yet. Open one from the palette.").style(style::muted));
        }
        for line in rows {
            let open = line.open.map(|open| format!("{open} open"));
            let star = if line.project.favourite { "★" } else { " " };
            let content = row![
                text(star)
                    .size(size::LABEL)
                    .style(style::muted)
                    .width(measure::ICON_WIDTH),
                label(line.project.name())
                    .style(style::inherit)
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::None),
                quiet(open.unwrap_or_default()),
            ]
            .spacing(space::L)
            .align_y(Alignment::Center);
            let go = ProjectMessage::Open(line.project.path.clone());
            body = body.push(
                button(content)
                    .width(Length::Fill)
                    .padding(Padding::from([space::XS, space::M]))
                    .style(style::list_row(false))
                    .on_press(Message::Project(go)),
            );
        }
        body.into()
    }
}

/// Draws the briefing's Markdown as the chat draws a reply.
struct Prose;

impl<'a> markdown::Viewer<'a, Message> for Prose {
    fn on_link_click(url: markdown::Uri) -> Message {
        // The pane's id is not known here, and the window needs none.
        Message::Dashboard(0, DashboardMessage::Link(url))
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
    ) -> Element<'a, Message> {
        style::paragraph(settings, text, Self::on_link_click)
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Message> {
        style::heading(settings, level, text, index, Self::on_link_click)
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let copy = Message::Dashboard(0, DashboardMessage::Copy(code.trim_end().to_string()));
        let link = |url| Message::Dashboard(0, DashboardMessage::Link(url));
        style::code_card(language, lines, settings, copy, link)
    }
}
