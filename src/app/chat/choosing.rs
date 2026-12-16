//! Choosing which agent a chat goes to, with what is known of each one's
//! allowance beside its name. `crate::shell::spend::standing` has the rules
//! for the allowance line.

use std::path::Path;

use iced::widget::{button, column, container, row, text};
use iced::{Element, Length, Padding};

use crate::chat::Agent;
use crate::chat::transcript::Item;
use crate::shell::spend::history;
use crate::shell::spend::standing::{self, Level, Standing};
use crate::style::{self, Step, size, space};

use super::{ChatMessage, ChatPane};

/// What picking an agent in the list would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The agent the chat is on now.
    Current,
    /// Nothing is said yet, so the chat itself moves to the agent.
    Switch,
    /// A new chat opens on the agent with a brief of this one.
    HandOff,
    /// Not installed, or kept out because the chat stays on local models.
    Unavailable,
}

impl ChatPane {
    /// Reads what is kept of every agent's allowance.
    pub(in crate::app) fn read_standing(&mut self, dir: Option<&Path>, now: u64) {
        let (readings, hits) = match dir {
            Some(dir) => (history::read(dir), history::read_hits(dir)),
            None => Default::default(),
        };
        self.standing = Agent::ALL
            .into_iter()
            .map(|agent| {
                let local = crate::chat::harness::runs_on_this_machine(agent);
                (agent, standing::of(agent, &readings, &hits, now, local))
            })
            .collect();
    }

    fn standing_of(&self, agent: Agent) -> Option<&Standing> {
        self.standing
            .iter()
            .find(|(known, _)| *known == agent)
            .map(|(_, standing)| standing)
    }

    /// Opens or shuts the list. Says whether it is now open.
    pub(in crate::app) fn toggle_choosing(&mut self) -> bool {
        self.choosing = !self.choosing && !self.is_running();
        self.choosing
    }

    /// Moves a chat with nothing said to another agent.
    pub(in crate::app) fn pick(&mut self, agent: Agent) {
        self.choosing = false;
        if self.can_switch_agent() && self.available.contains(&agent) && agent != self.agent {
            self.agent = agent;
            self.model = None;
            self.transcript.session_id = None;
        }
    }

    /// Every agent the app knows, and what picking it would do.
    pub(in crate::app) fn choices(&self) -> Vec<(Agent, Choice)> {
        let said = self
            .transcript
            .items
            .iter()
            .any(|item| matches!(item, Item::User { .. }));
        Agent::ALL
            .into_iter()
            // Gemini's CLI is listed only where it is installed.
            .filter(|agent| *agent != Agent::Gemini || self.available.contains(agent))
            .map(|agent| {
                let choice = match (agent == self.agent, self.available.contains(&agent)) {
                    (true, _) => Choice::Current,
                    (false, false) => Choice::Unavailable,
                    (false, true) if said => Choice::HandOff,
                    (false, true) => Choice::Switch,
                };
                (agent, choice)
            })
            .collect()
    }

    /// The list of agents, shown above the message box while it is open.
    pub(super) fn choose_view(&self) -> Option<Element<'_, ChatMessage>> {
        if !self.choosing {
            return None;
        }
        let choices = self.choices();
        let handing = choices.iter().any(|(_, choice)| *choice == Choice::HandOff);
        let heading = match handing {
            true => {
                "Hand this chat to another agent. A new chat opens beside this one with a brief you can read before it is sent."
            }
            false => "Choose who this chat goes to.",
        };
        let mut list =
            column![text(heading).size(size::META).style(style::muted)].spacing(space::XS);
        for (agent, choice) in choices {
            let unknown = Standing {
                level: Level::Unknown,
                text: String::new(),
            };
            let standing = self.standing_of(agent).unwrap_or(&unknown);
            let (step, note) = match (choice, self.local_only) {
                (Choice::Unavailable, true) => {
                    let why = self.kept_out.iter().find(|(known, _)| *known == agent);
                    let why = why.map_or("It is not installed.", |(_, why)| why.as_str());
                    let told = format!("Not offered: this chat stays on models on this Mac. {why}");
                    (Step::Quiet, told)
                }
                (Choice::Unavailable, false) => (Step::Quiet, String::from("Not installed.")),
                _ => (
                    match standing.level {
                        Level::Clear => Step::Done,
                        Level::Unknown => Step::Quiet,
                        Level::Near => Step::Waiting,
                        Level::Out => Step::Failed,
                    },
                    standing.text.clone(),
                ),
            };
            let name = match choice {
                Choice::Current => format!("{} (this chat)", agent.label()),
                _ => String::from(agent.label()),
            };
            let caution = agent
                .caution()
                .filter(|_| choice != Choice::Unavailable)
                .map(|caution| text(caution).size(size::META).style(style::wait));
            let words = column![
                text(name)
                    .size(size::LABEL)
                    .font(style::ui_strong())
                    .style(match choice {
                        Choice::Unavailable => style::muted,
                        _ => style::inherit,
                    }),
                text(note).size(size::META).style(style::muted),
            ]
            .push(caution)
            .spacing(space::XXS)
            .width(Length::Fill);
            let line = row![style::dot(step), words]
                .spacing(space::M)
                .align_y(iced::Alignment::Center);
            let press = match choice {
                Choice::Switch | Choice::HandOff => Some(ChatMessage::Pick(agent)),
                Choice::Current | Choice::Unavailable => None,
            };
            list = list.push(
                button(line)
                    .width(Length::Fill)
                    .padding(Padding::from([space::XS, space::M]))
                    .style(style::list_row(choice == Choice::Current))
                    .on_press_maybe(press),
            );
        }
        list = list.push(
            text("Each line is what that CLI printed, or a turn it refused. The Usage tab has every figure.")
                .size(size::META)
                .style(style::muted),
        );
        Some(
            container(list)
                .padding(Padding::from([space::M, space::M]))
                .width(Length::Fill)
                .style(style::well(false))
                .into(),
        )
    }

    /// One line when the agent this chat is on is near a limit or past it.
    pub(super) fn limit_view(&self) -> Option<Element<'_, ChatMessage>> {
        let standing = self.standing_of(self.agent)?;
        let (step, lead) = match standing.level {
            Level::Near => (Step::Waiting, "is near a limit"),
            Level::Out => (Step::Failed, "is at a limit"),
            Level::Clear | Level::Unknown => return None,
        };
        let words = format!("{} {lead}: {}", self.agent.label(), standing.text);
        let other = button(
            text("Choose another")
                .size(size::META)
                .style(style::inherit),
        )
        .padding(Padding::from([space::XXS, space::M]))
        .style(style::quiet)
        .on_press_maybe((!self.is_running() && !self.choosing).then_some(ChatMessage::Agents));
        Some(
            container(
                row![
                    style::dot(step),
                    text(words).size(size::META).width(Length::Fill),
                    other
                ]
                .spacing(space::M)
                .align_y(iced::Alignment::Center),
            )
            .padding(Padding::from([space::NONE, space::M]))
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Mode;
    use crate::chat::transcript::Transcript;
    use crate::shell::spend::history::{Hit, record_hit};

    fn pane() -> ChatPane {
        let mut pane = ChatPane::new(
            Agent::Claude,
            None,
            Mode::ReadOnly,
            false,
            Transcript::default(),
        );
        pane.available = vec![Agent::Claude, Agent::Codex, Agent::Antigravity, Agent::Qwen];
        pane
    }

    fn of(pane: &ChatPane, agent: Agent) -> Choice {
        let choices = pane.choices();
        let found = choices.iter().find(|(known, _)| *known == agent);
        found.map_or(Choice::Unavailable, |(_, choice)| *choice)
    }

    #[test]
    fn every_installed_agent_can_be_chosen_and_the_rest_are_listed_as_unavailable() {
        let mut pane = pane();
        assert_eq!(pane.choices().len(), Agent::ALL.len() - 1);
        assert_eq!(of(&pane, Agent::Claude), Choice::Current);
        for agent in [Agent::Codex, Agent::Antigravity, Agent::Qwen] {
            assert_eq!(of(&pane, agent), Choice::Switch);
        }
        assert_eq!(of(&pane, Agent::OpenCode), Choice::Unavailable);
        assert!(pane.toggle_choosing());
        pane.pick(Agent::Antigravity);
        assert_eq!(pane.agent, Agent::Antigravity);
        assert!(!pane.choosing);
        // An agent that is not installed is not taken.
        pane.pick(Agent::OpenCode);
        assert_eq!(pane.agent, Agent::Antigravity);
    }

    #[test]
    fn once_something_is_said_a_pick_is_a_handoff_and_the_chat_stays_put() {
        let mut pane = pane();
        pane.transcript.send(String::from("why?"));
        pane.transcript.items.push(Item::Error {
            text: String::from("usage limit reached"),
        });
        assert_eq!(of(&pane, Agent::Codex), Choice::HandOff);
        pane.pick(Agent::Codex);
        assert_eq!(pane.agent, Agent::Claude);
        // A chat held to local models offers no hosted agent.
        pane.keep_where(|agent| agent == Agent::Qwen);
        assert_eq!(of(&pane, Agent::Codex), Choice::Unavailable);
        assert_eq!(of(&pane, Agent::Qwen), Choice::HandOff);
    }

    #[test]
    fn an_agent_that_just_hit_its_limit_is_marked_in_the_list_and_under_the_chat() {
        let dir = std::env::temp_dir().join(format!("krang-choosing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let now = 1_800_000_000;
        assert!(record_hit(&dir, Agent::Claude, now - 600).is_ok());
        let mut pane = pane();
        assert!(pane.limit_view().is_none());
        pane.read_standing(Some(&dir), now);
        assert_eq!(
            pane.standing_of(Agent::Claude)
                .map(|standing| standing.level),
            Some(Level::Out)
        );
        assert!(pane.limit_view().is_some());
        assert_eq!(
            pane.standing_of(Agent::Codex)
                .map(|standing| standing.level),
            Some(Level::Unknown)
        );
        let _ = Hit {
            at: now,
            agent: Agent::Claude,
        };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
