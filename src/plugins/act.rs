//! What the buttons ask a CLI to do, and the rule that each is asked
//! first.

use super::text::argument;
use crate::chat::Agent;

/// What a button asks a CLI to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Disable,
    Enable,
    Update,
    Remove,
}

impl Verb {
    pub fn label(self) -> &'static str {
        match self {
            Verb::Disable => "Switch off",
            Verb::Enable => "Switch on",
            Verb::Update => "Update",
            Verb::Remove => "Remove",
        }
    }
}

/// The verbs an agent's CLI has a command for.
pub fn verbs(agent: Agent) -> &'static [Verb] {
    match agent {
        Agent::Claude | Agent::Qwen => &[Verb::Disable, Verb::Enable, Verb::Update, Verb::Remove],
        Agent::Antigravity => &[Verb::Disable, Verb::Enable, Verb::Remove],
        Agent::Codex => &[Verb::Remove],
        _ => &[],
    }
}

/// A command ready to run, once the person has said yes to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub agent: Agent,
    pub verb: Verb,
    pub id: String,
    pub args: Vec<String>,
}

impl Planned {
    /// The command as the person reads it before saying yes.
    pub fn shown(&self) -> String {
        format!("{} {}", self.agent.program(), self.args.join(" "))
    }
}

/// The command for a verb on a plugin. Claude Code and Codex take `--`
/// before the id. Antigravity and Qwen Code read `--` as a name, so there
/// [`argument`] alone keeps the id from being read as a flag.
pub fn plan(agent: Agent, verb: Verb, id: &str) -> Result<Planned, String> {
    let id = argument(id)?;
    if !verbs(agent).contains(&verb) {
        return Err(format!(
            "{} has no command to {} a plugin.",
            agent.label(),
            verb.label().to_lowercase()
        ));
    }
    let words: &[&str] = match (agent, verb) {
        (Agent::Claude, Verb::Disable) => &["plugin", "disable", "--"],
        (Agent::Claude, Verb::Enable) => &["plugin", "enable", "--"],
        (Agent::Claude, Verb::Update) => &["plugin", "update", "--"],
        (Agent::Claude, Verb::Remove) => &["plugin", "uninstall", "--"],
        (Agent::Codex, _) => &["plugin", "remove", "--"],
        (Agent::Antigravity, Verb::Disable) => &["plugin", "disable"],
        (Agent::Antigravity, Verb::Enable) => &["plugin", "enable"],
        (Agent::Antigravity, _) => &["plugin", "uninstall"],
        (Agent::Qwen, Verb::Disable) => &["extensions", "disable"],
        (Agent::Qwen, Verb::Enable) => &["extensions", "enable"],
        (Agent::Qwen, Verb::Update) => &["extensions", "update"],
        _ => &["extensions", "uninstall"],
    };
    let mut args: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    args.push(id.to_string());
    Ok(Planned {
        agent,
        verb,
        id: id.to_string(),
        args,
    })
}

/// The rule that nothing changes before the person says yes. A command is
/// asked first and kept here with a number. Only a yes with that number
/// takes it out to run, so a late or stray yes runs nothing.
#[derive(Debug, Default)]
pub struct Gate {
    asked: Option<(u64, Planned)>,
    count: u64,
}

impl Gate {
    /// Asks about a command, in place of any asked before. Gives the
    /// number a yes must carry.
    pub fn ask(&mut self, planned: Planned) -> u64 {
        self.count += 1;
        self.asked = Some((self.count, planned));
        self.count
    }

    pub fn asking(&self) -> Option<(u64, &Planned)> {
        self.asked
            .as_ref()
            .map(|(number, planned)| (*number, planned))
    }

    /// The command to run, for a yes to the question with this number.
    pub fn confirm(&mut self, number: u64) -> Option<Planned> {
        match &self.asked {
            Some((asked, _)) if *asked == number => self.asked.take().map(|(_, planned)| planned),
            _ => None,
        }
    }

    pub fn cancel(&mut self) {
        self.asked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cli_gets_its_own_command_with_the_id_as_one_argument() {
        let shown = |agent, verb| plan(agent, verb, "demo-kit@demo-market").map(|p| p.shown());
        assert_eq!(
            shown(Agent::Claude, Verb::Disable),
            Ok(String::from(
                "claude plugin disable -- demo-kit@demo-market"
            ))
        );
        assert_eq!(
            shown(Agent::Claude, Verb::Remove),
            Ok(String::from(
                "claude plugin uninstall -- demo-kit@demo-market"
            ))
        );
        assert_eq!(
            shown(Agent::Codex, Verb::Remove),
            Ok(String::from("codex plugin remove -- demo-kit@demo-market"))
        );
        let planned = plan(Agent::Antigravity, Verb::Enable, "demo-kit").unwrap();
        assert_eq!(planned.args, ["plugin", "enable", "demo-kit"]);
        let planned = plan(Agent::Qwen, Verb::Update, "demo-ext").unwrap();
        assert_eq!(planned.shown(), "qwen extensions update demo-ext");
        // A CLI with no such command is refused, not sent something close.
        assert!(plan(Agent::Codex, Verb::Disable, "x").is_err());
        assert!(plan(Agent::Antigravity, Verb::Update, "x").is_err());
        assert!(plan(Agent::OpenCode, Verb::Remove, "x").is_err());
    }

    #[test]
    fn an_id_that_could_be_read_as_a_flag_is_never_planned() {
        for id in ["--all", "-a", "x y", "x\u{200B}", ""] {
            for agent in [Agent::Claude, Agent::Codex, Agent::Antigravity, Agent::Qwen] {
                assert!(plan(agent, Verb::Remove, id).is_err(), "{agent:?} {id:?}");
            }
        }
    }

    #[test]
    fn nothing_runs_until_the_question_it_was_asked_with_gets_a_yes() {
        let mut gate = Gate::default();
        assert_eq!(gate.confirm(0), None);
        assert_eq!(gate.confirm(1), None);
        let off = plan(Agent::Claude, Verb::Disable, "a@m").unwrap();
        let first = gate.ask(off.clone());
        assert_eq!(gate.asking().map(|(_, p)| p.shown()), Some(off.shown()));
        // A second question replaces the first: a yes to the old one runs nothing.
        let remove = plan(Agent::Claude, Verb::Remove, "b@m").unwrap();
        let second = gate.ask(remove.clone());
        assert_ne!(first, second);
        assert_eq!(gate.confirm(first), None);
        assert_eq!(gate.confirm(second), Some(remove));
        // Each yes runs once.
        assert_eq!(gate.confirm(second), None);
        let third = gate.ask(off);
        gate.cancel();
        assert_eq!(gate.confirm(third), None);
        assert!(gate.asking().is_none());
    }
}
