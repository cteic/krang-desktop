//! Plugins joined across agents into rows, and summed per agent.

use super::{AGENTS, Plugin, thousands};
use crate::chat::Agent;

/// One row of the page: a plugin by name, with each agent that has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The name in lower case, which joins the agents' copies.
    pub key: String,
    pub own: bool,
    pub plugins: Vec<Plugin>,
}

impl Row {
    pub fn name(&self) -> &str {
        self.plugins
            .first()
            .map_or("", |plugin| plugin.name.as_str())
    }

    /// The tokens its switched-on copies add to each turn, by their CLIs'
    /// figures. None when no CLI gave one.
    pub fn tokens(&self) -> Option<u64> {
        let on = self
            .plugins
            .iter()
            .filter(|plugin| plugin.enabled != Some(false));
        on.filter_map(|plugin| plugin.always_on)
            .reduce(|a, b| a + b)
    }

    /// Whether two agents have different versions of it.
    pub fn versions_differ(&self) -> bool {
        let mut versions = self
            .plugins
            .iter()
            .filter_map(|plugin| plugin.version.as_deref());
        let first = versions.next();
        versions.any(|version| Some(version) != first)
    }

    pub fn flags(&self) -> usize {
        self.plugins.iter().map(|plugin| plugin.flags().len()).sum()
    }
}

/// The rows of the page: the owner's own plugins first, then by tokens a
/// turn, most first, with those that have no figure last, then by name.
pub fn rows(plugins: Vec<Plugin>, own: &[String]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for plugin in plugins {
        let key = plugin.name.to_lowercase();
        let own = plugin.is_own(own);
        match rows.iter_mut().find(|row| row.key == key) {
            Some(row) => {
                row.own |= own;
                row.plugins.push(plugin);
            }
            None => rows.push(Row {
                key,
                own,
                plugins: vec![plugin],
            }),
        }
    }
    rows.sort_by(|a, b| {
        let tokens = |row: &Row| std::cmp::Reverse(row.tokens().map_or(0, |n| n + 1));
        (!a.own, tokens(a), &a.key).cmp(&(!b.own, tokens(b), &b.key))
    });
    rows
}

/// What one agent has, summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sum {
    pub agent: Agent,
    pub plugins: usize,
    /// Those not switched off.
    pub on: usize,
    /// The tokens the switched-on ones add to each turn, by the CLI's own
    /// figure. None when it gave no figure for any of them.
    pub tokens: Option<u64>,
}

impl Sum {
    /// The sentence under the agent's name.
    pub fn words(&self) -> String {
        let label = self.agent.label();
        let count = match self.plugins {
            1 => String::from("1 plugin"),
            n => format!("{n} plugins"),
        };
        let mut words = format!("{count}, {} on.", self.on);
        match self.tokens {
            Some(tokens) if tokens > 0 => words.push_str(&format!(
                " Switching these off saves about {} tokens each turn, by {label}'s own figure.",
                thousands(tokens)
            )),
            Some(_) => words.push_str(&format!(" {label} counts no tokens for them.")),
            None if self.plugins > 0 => {
                words.push_str(&format!(" {label} gives no token figure: not given."))
            }
            None => {}
        }
        words
    }
}

pub fn sums(plugins: &[Plugin]) -> Vec<Sum> {
    let mut sums = Vec::new();
    for agent in AGENTS {
        let mine: Vec<&Plugin> = plugins.iter().filter(|p| p.agent == agent).collect();
        let on: Vec<&&Plugin> = mine.iter().filter(|p| p.enabled != Some(false)).collect();
        sums.push(Sum {
            agent,
            plugins: mine.len(),
            on: on.len(),
            tokens: on.iter().filter_map(|p| p.always_on).reduce(|a, b| a + b),
        });
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(agent: Agent, id: &str, version: &str, tokens: Option<u64>) -> Plugin {
        Plugin {
            agent,
            id: id.to_string(),
            name: id.split('@').next().unwrap_or(id).to_string(),
            version: Some(version.to_string()),
            enabled: Some(true),
            always_on: tokens,
            ..Plugin::default()
        }
    }

    fn own() -> Vec<String> {
        vec![String::from("demo-co")]
    }

    #[test]
    fn rows_put_own_plugins_first_then_the_costliest() {
        let plugins = vec![
            plugin(Agent::Claude, "cheap@market", "1.0.0", Some(40)),
            plugin(Agent::Codex, "unpriced@market", "1.0.0", None),
            plugin(Agent::Claude, "costly@market", "2.0.0", Some(900)),
            plugin(Agent::Claude, "kit@demo-co-labs", "0.1.0", Some(0)),
            plugin(Agent::Claude, "zero@market", "1.0.0", Some(0)),
        ];
        let rows = rows(plugins, &own());
        let names: Vec<&str> = rows.iter().map(Row::name).collect();
        assert_eq!(names, ["kit", "costly", "cheap", "zero", "unpriced"]);
        assert!(rows[0].own);
        assert!(!rows[1].own);
    }

    #[test]
    fn one_plugin_in_several_agents_is_one_row_that_says_when_versions_differ() {
        let plugins = vec![
            plugin(Agent::Claude, "design@market", "1.1.1", Some(80)),
            plugin(Agent::Codex, "Design@other", "1.1.1", None),
            plugin(Agent::Antigravity, "tidy", "0.3.0", None),
            plugin(Agent::Qwen, "tidy", "0.2.0", None),
        ];
        let rows = rows(plugins, &own());
        assert_eq!(rows.len(), 2);
        let design = rows.iter().find(|row| row.key == "design").unwrap();
        assert_eq!(design.plugins.len(), 2);
        assert!(!design.versions_differ());
        assert_eq!(design.tokens(), Some(80));
        let tidy = rows.iter().find(|row| row.key == "tidy").unwrap();
        assert!(tidy.versions_differ());
        assert_eq!(tidy.tokens(), None);
    }

    #[test]
    fn a_switched_off_plugin_costs_nothing_in_the_sums() {
        let mut off = plugin(Agent::Claude, "off@market", "1.0.0", Some(500));
        off.enabled = Some(false);
        let plugins = vec![
            plugin(Agent::Claude, "a@market", "1.0.0", Some(2599)),
            plugin(Agent::Claude, "b@market", "1.0.0", Some(11)),
            off,
            plugin(Agent::Codex, "c@market", "1.0.0", None),
        ];
        let sums = sums(&plugins);
        let claude = sums.iter().find(|sum| sum.agent == Agent::Claude).unwrap();
        assert_eq!(
            (claude.plugins, claude.on, claude.tokens),
            (3, 2, Some(2610))
        );
        assert_eq!(
            claude.words(),
            "3 plugins, 2 on. Switching these off saves about 2,610 tokens each turn, by Claude Code's own figure."
        );
        let codex = sums.iter().find(|sum| sum.agent == Agent::Codex).unwrap();
        assert_eq!(codex.tokens, None);
        assert_eq!(
            codex.words(),
            "1 plugin, 1 on. Codex gives no token figure: not given."
        );
        let qwen = sums.iter().find(|sum| sum.agent == Agent::Qwen).unwrap();
        assert_eq!(qwen.words(), "0 plugins, 0 on.");
        let rows = rows(plugins, &own());
        let off = rows.iter().find(|row| row.key == "off").unwrap();
        assert_eq!(off.tokens(), None);
    }
}
