//! Handing a chat to another agent.
//!
//! Krang owns the context. Models and coding harnesses are interchangeable
//! workers. Two moves look alike and are not:
//!
//! - A model switch keeps the agent and its session. The provider still
//!   holds the whole conversation, so nothing has to be carried.
//! - A handoff starts a new session on another agent. That agent knows
//!   only what this app types into its first message.
//!
//! Nothing here touches the window or starts a process. The window asks
//! `targets` who a chat may go to, opens a new chat, and puts the brief in
//! its message box, not sent, so the person reads it first.

use super::Agent;

/// What moving a chat from one agent to another means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The same agent on another model. The provider keeps the session.
    ModelSwitch,
    /// A new session on another agent, which starts with no memory.
    Handoff,
}

impl Kind {
    /// A short name for a button or a menu row.
    pub fn label(self) -> &'static str {
        match self {
            Kind::ModelSwitch => "Switch model",
            Kind::Handoff => "Hand off",
        }
    }

    /// One line that says what the other side will know.
    pub fn explain(self, from: Agent, to: Agent) -> String {
        match self {
            Kind::ModelSwitch => format!(
                "{} keeps this session. The new model sees the whole conversation.",
                from.label()
            ),
            Kind::Handoff => format!(
                "{} starts a new session. It knows only the summary Krang types in, which you can read and edit before you send it.",
                to.label()
            ),
        }
    }
}

/// A move to the same agent can only be a change of model. A move to any
/// other agent is a handoff, even when both run the same model.
pub fn kind(from: Agent, to: Agent) -> Kind {
    if from == to {
        Kind::ModelSwitch
    } else {
        Kind::Handoff
    }
}

/// The agents a chat may be handed to, in the order `available` lists them.
/// Never the agent the chat is on. A local-only chat, one opened on a
/// sensitive issue, goes only to an agent `is_local` accepts: its
/// transcript must not be offered to a hosted agent, whatever is installed.
pub fn targets(
    from: Agent,
    available: &[Agent],
    local_only: bool,
    is_local: impl Fn(Agent) -> bool,
) -> Vec<Agent> {
    let mut targets = Vec::new();
    for agent in available.iter().copied() {
        let allowed = !local_only || is_local(agent);
        if agent != from && allowed && !targets.contains(&agent) {
            targets.push(agent);
        }
    }
    targets
}

/// Whether `to` is still a target. The window checks this again when the
/// person clicks, since the list a button came from may be stale.
pub fn allowed(
    from: Agent,
    to: Agent,
    available: &[Agent],
    local_only: bool,
    is_local: impl Fn(Agent) -> bool,
) -> bool {
    targets(from, available, local_only, is_local).contains(&to)
}

/// The title of the new chat, such as `DEMO-12 · Codex (from Claude Code)`.
/// The old title's subject is kept and its agent is replaced, so a chat
/// handed on twice names only the last hop.
pub fn title(from: Agent, to: Agent, old_title: Option<&str>) -> String {
    let hop = format!("{} (from {})", to.label(), from.label());
    match old_title.and_then(subject) {
        Some(subject) => format!("{subject} · {hop}"),
        None => hop,
    }
}

/// What a title is about, with any agent name and earlier hop taken off.
fn subject(title: &str) -> Option<&str> {
    let mut rest = title.trim();
    for agent in Agent::ALL {
        if let Some(cut) = rest.strip_suffix(&format!(" (from {})", agent.label())) {
            rest = cut.trim_end();
            break;
        }
    }
    for agent in Agent::ALL {
        if rest == agent.label() {
            return None;
        }
        if let Some(cut) = rest.strip_suffix(&format!(" · {}", agent.label())) {
            rest = cut.trim_end();
            break;
        }
    }
    (!rest.is_empty()).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(agent: Agent) -> bool {
        agent.runs_locally()
    }

    #[test]
    fn the_same_agent_is_a_model_switch_and_any_other_is_a_handoff() {
        for from in Agent::ALL {
            for to in Agent::ALL {
                let expected = if from == to {
                    Kind::ModelSwitch
                } else {
                    Kind::Handoff
                };
                assert_eq!(kind(from, to), expected);
            }
        }
        // Qwen Code and Local can run the same Ollama model. The session
        // still does not carry over, so it is a handoff.
        assert_eq!(kind(Agent::Qwen, Agent::Local), Kind::Handoff);
    }

    #[test]
    fn each_kind_says_what_the_other_side_knows() {
        let switch = Kind::ModelSwitch.explain(Agent::Claude, Agent::Claude);
        assert!(switch.contains("Claude Code keeps this session"));
        let handoff = Kind::Handoff.explain(Agent::Claude, Agent::Codex);
        assert!(handoff.contains("Codex starts a new session"));
        assert!(handoff.contains("only the summary"));
        assert_ne!(Kind::ModelSwitch.label(), Kind::Handoff.label());
    }

    #[test]
    fn a_chat_is_never_handed_to_its_own_agent() {
        for from in Agent::ALL {
            for local_only in [false, true] {
                let offered = targets(from, &Agent::ALL, local_only, local);
                assert!(!offered.contains(&from), "{from:?} offered to itself");
            }
        }
        assert_eq!(targets(Agent::Claude, &[Agent::Claude], false, local), []);
        assert_eq!(targets(Agent::Claude, &[], false, local), []);
    }

    #[test]
    fn an_open_chat_goes_to_every_other_installed_agent_in_order() {
        let installed = [Agent::Local, Agent::Claude, Agent::Codex, Agent::Claude];
        assert_eq!(
            targets(Agent::Claude, &installed, false, local),
            [Agent::Local, Agent::Codex]
        );
        assert_eq!(
            targets(Agent::Gemini, &installed, false, local),
            [Agent::Local, Agent::Claude, Agent::Codex]
        );
    }

    #[test]
    fn a_local_only_chat_is_never_offered_to_a_hosted_agent() {
        // Every agent the chat could be on, against every set of installed
        // agents: 6 agents and 64 sets.
        for from in Agent::ALL {
            for mask in 0u32..(1 << Agent::ALL.len()) {
                let installed: Vec<Agent> = Agent::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(bit, _)| mask & (1 << bit) != 0)
                    .map(|(_, agent)| agent)
                    .collect();
                let offered = targets(from, &installed, true, local);
                for agent in &offered {
                    assert!(agent.runs_locally(), "{agent:?} is hosted");
                    assert!(installed.contains(agent));
                }
                for hosted in Agent::ALL.into_iter().filter(|agent| !local(*agent)) {
                    assert!(!allowed(from, hosted, &installed, true, local));
                }
            }
        }
    }

    #[test]
    fn a_local_only_chat_with_no_local_agent_has_no_target() {
        let hosted = [
            Agent::Claude,
            Agent::Codex,
            Agent::Gemini,
            Agent::Antigravity,
        ];
        assert_eq!(targets(Agent::Local, &hosted, true, local), []);
        assert_eq!(targets(Agent::Qwen, &hosted, true, local), []);
        // Local is the only local agent installed, and the chat is on it.
        assert_eq!(
            targets(Agent::Local, &[Agent::Claude, Agent::Local], true, local),
            []
        );
    }

    #[test]
    fn a_local_only_chat_moves_between_local_agents() {
        assert_eq!(
            targets(Agent::Qwen, &Agent::ALL, true, local),
            [Agent::Local]
        );
        assert_eq!(
            targets(Agent::Local, &Agent::ALL, true, local),
            [Agent::Qwen]
        );
    }

    #[test]
    fn the_caller_decides_what_counts_as_local() {
        // If the check says nothing is local, a local-only chat goes nowhere.
        assert_eq!(targets(Agent::Local, &Agent::ALL, true, |_| false), []);
        // The check is not asked at all for a chat that is not local-only.
        assert_eq!(
            targets(Agent::Local, &[Agent::Claude], false, |_| false),
            [Agent::Claude]
        );
        assert!(allowed(
            Agent::Claude,
            Agent::Codex,
            &Agent::ALL,
            false,
            local
        ));
        assert!(!allowed(
            Agent::Claude,
            Agent::Claude,
            &Agent::ALL,
            false,
            local
        ));
        assert!(!allowed(
            Agent::Claude,
            Agent::Codex,
            &[Agent::Claude],
            false,
            local
        ));
    }

    #[test]
    fn the_new_title_keeps_the_subject_and_names_the_last_hop() {
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("DEMO-12 · Claude Code")),
            "DEMO-12 · Codex (from Claude Code)"
        );
        assert_eq!(
            title(
                Agent::Codex,
                Agent::Local,
                Some("DEMO-12 · Codex (from Claude Code)")
            ),
            "DEMO-12 · Local (text only) (from Codex)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, None),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("Claude Code")),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("  ")),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Qwen, Some("Import fix")),
            "Import fix · Qwen Code (local) (from Claude Code)"
        );
        // A subject that only ends in an agent's name is left whole.
        assert_eq!(
            title(Agent::Claude, Agent::Local, Some("Compare with Codex")),
            "Compare with Codex · Local (text only) (from Claude Code)"
        );
    }
}
