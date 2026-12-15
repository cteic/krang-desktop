//! Permission requests in a chat pane: what the agent asks, how the pane
//! shows it, and the person's answer. `crate::chat::permit` has the rules.

use std::time::Instant;

use iced::widget::{button, column, container, row, text};
use iced::{Element, Length, Padding};

use crate::chat::Mode;
use crate::chat::event::{AgentEvent, Outcome};
use crate::chat::permit::{self, Answered, Ask, Reply};
use crate::style::{self, measure, size, space};

use super::super::tool::ToolCall;
use super::{ChatMessage, ChatPane};

impl ChatPane {
    /// Whether a request is waiting on the person.
    pub fn needs_person(&self) -> bool {
        !self.permits.is_empty()
    }

    /// The number of the request on show, which an answer must carry.
    pub(in crate::app) fn permit_number(&self) -> Option<u64> {
        self.permits.current().map(|(number, _)| number)
    }

    /// Takes a request from this pane's agent. It waits for the person,
    /// unless nothing here could have asked: then the answer is no.
    pub fn ask(&mut self, ask: Ask, reply: ToolCall) {
        let asking = self.run.is_some() && self.mode == Mode::Edit && self.agent.asks_permission();
        if !asking {
            reply.send(&crate::kd::protocol::Verdict::deny(permit::NO_TURN));
            return;
        }
        if let Some(refused) = self.permits.push(ask, reply) {
            self.note(refused);
        }
    }

    /// The time to answer a request ran out, and the agent was told no.
    pub fn lapsed(&mut self, call: &ToolCall) {
        if let Some(late) = self.permits.lapse(|reply| reply.same(call)) {
            self.note(late);
        }
    }

    /// Notes whether the person can see this pane now.
    pub(in crate::app) fn permits_on_show(&mut self, visible: bool) {
        self.permits.on_show(visible, Instant::now());
    }

    /// The person clicked Allow once or Deny on the request numbered
    /// `number`. Only that request is answered.
    pub fn answer(&mut self, number: u64, allow: bool) {
        let answered = if allow {
            self.permits.allow_once(number, Instant::now())
        } else {
            self.permits.deny(number)
        };
        if let Some(answered) = answered {
            self.note(answered);
        }
    }

    /// The request on show, above the message box: the tool, the whole of
    /// what it was asked to do, and the two answers.
    pub(super) fn permit_view(&self) -> Option<Element<'_, ChatMessage>> {
        let (number, ask) = self.permits.current()?;
        let shown = self.permits.shown()?;
        let more = self.permits.len() - 1;
        let answer = |label, look: fn(&iced::Theme, button::Status) -> button::Style, allow| {
            button(
                text(label)
                    .size(size::LABEL)
                    .font(style::ui_strong())
                    .style(style::inherit)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding::from([space::XS, space::XL]))
            .style(look)
            .on_press(ChatMessage::Permit { number, allow })
        };
        let heading = row![
            text(format!("{} asks to use", self.agent.label())).size(size::LABEL),
            text(permit::visible(&ask.tool))
                .size(size::LABEL)
                .font(style::ui_strong())
                .width(Length::Fill),
        ]
        .push((more > 0).then(|| {
            text(format!("{more} more waiting"))
                .size(size::META)
                .style(style::muted)
        }))
        .spacing(space::S)
        .align_y(iced::Alignment::Center);
        let whole = container(
            iced::widget::scrollable(
                text(shown)
                    .size(size::MONO)
                    .font(style::mono())
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            )
            .direction(style::scroll_direction())
            .style(style::scrollbar),
        )
        .max_height(measure::PERMIT_MAX)
        .padding(Padding::from([space::M, space::L]))
        .width(Length::Fill)
        .style(style::well(false));
        let answers = row![
            text(format!(
                "Nothing runs until you answer. No answer in {} minutes is a no.",
                crate::kd::protocol::PERMIT_ANSWER_WITHIN.as_secs() / 60
            ))
            .size(size::META)
            .style(style::muted)
            .width(Length::Fill),
            answer("Deny", style::secondary, false),
            answer("Allow once", style::primary, true),
        ]
        .spacing(space::M)
        .align_y(iced::Alignment::Center);
        Some(
            container(column![heading, whole, answers].spacing(space::M))
                .padding(Padding::from([space::M, space::XL]))
                .width(Length::Fill)
                .style(style::notice)
                .into(),
        )
    }

    /// Says no to every waiting request.
    pub(super) fn refuse_waiting(&mut self, why: &str) {
        for refused in self.permits.deny_all(why) {
            self.note(refused);
        }
    }

    /// Writes an answer into the transcript. The agent may report the same
    /// decision later, and the transcript keeps one line for the two.
    fn note(&mut self, Answered { ask, allowed }: Answered) {
        self.transcript.apply(AgentEvent::Permission {
            id: Some(ask.id.clone()).filter(|id| !id.is_empty()),
            target: ask.summary(),
            tool: ask.tool,
            outcome: if allowed {
                Outcome::Allowed
            } else {
                Outcome::Denied
            },
        });
        self.refresh();
    }
}

#[cfg(test)]
mod tests;
