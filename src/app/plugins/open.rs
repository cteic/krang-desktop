//! The open row: each agent's copy of the plugin, with what it adds, its
//! cost by the CLI's own figure, the tools its skills ask for and what
//! deserves a look.

use iced::widget::{column, container, text};
use iced::{Element, Length, Padding};

use super::view::{label, meta};
use super::{Message, PluginsPane};
use crate::plugins::{Plugin, Row, thousands};
use crate::style::{self, size, space};

/// What a plugin's copy costs each turn, with whose figure it is.
fn cost(plugin: &Plugin) -> String {
    match plugin.always_on {
        Some(tokens) => format!(
            "about {} tokens each turn, by {}'s own figure",
            thousands(tokens),
            plugin.agent.label()
        ),
        None => format!("tokens each turn: not given by {}", plugin.agent.label()),
    }
}

/// `2 skills: a, b`, or None when there are none.
fn part(name: &str, items: &[String]) -> Option<String> {
    let noun = match items.len() {
        0 => return None,
        1 => name.to_string(),
        _ => format!("{name}s"),
    };
    Some(format!("{} {noun}: {}", items.len(), items.join(", ")))
}

fn adds(plugin: &Plugin) -> String {
    let parts = &plugin.parts;
    let known = [
        ("skill", &parts.skills),
        ("command", &parts.commands),
        ("agent", &parts.agents),
        ("hook", &parts.hooks),
        ("MCP server", &parts.mcp),
    ];
    if known.iter().all(|(_, items)| items.is_none()) {
        return format!("{} does not say what it adds.", plugin.agent.label());
    }
    let listed: Vec<String> = known
        .iter()
        .filter_map(|(name, items)| part(name, items.as_deref()?))
        .collect();
    match listed.is_empty() {
        true => String::from("Adds nothing the CLI lists."),
        false => format!("Adds {}.", listed.join("; ")),
    }
}

fn state(enabled: Option<bool>) -> &'static str {
    match enabled {
        Some(true) => "on",
        Some(false) => "off",
        None => "on or off: not given",
    }
}

impl PluginsPane {
    /// The well under the open row.
    pub(super) fn opened<'a>(&'a self, id: u64, row: &'a Row) -> Element<'a, Message> {
        let mut well = column![].spacing(space::L);
        if let Some(description) = row.plugins.iter().find_map(|p| p.description.as_deref()) {
            well = well.push(label(description));
        }
        for plugin in &row.plugins {
            well = well.push(self.copy(id, plugin));
        }
        container(well)
            .padding(Padding::from([space::M, space::XL]).bottom(space::XL))
            .width(Length::Fill)
            .style(style::well(false))
            .into()
    }

    /// One agent's copy of the open plugin.
    fn copy<'a>(&'a self, id: u64, plugin: &'a Plugin) -> Element<'a, Message> {
        let mut head = vec![plugin.agent.label().to_string()];
        head.extend(plugin.version.clone());
        head.extend(
            plugin
                .source
                .as_ref()
                .map(|source| format!("from {source}")),
        );
        head.push(state(plugin.enabled).to_string());
        let mut copy = column![
            label(head.join(" · ")).font(style::ui_medium()),
            label(adds(plugin)),
            meta(cost(plugin)),
        ]
        .spacing(space::XS);
        for [part, always, used] in plugin.costs.iter().take(8) {
            copy = copy.push(
                meta(format!(
                    "{part}: {always} always loaded, {used} each time it is used"
                ))
                .font(style::mono()),
            );
        }
        for (skill, tools) in &plugin.grants {
            copy = copy.push(meta(format!(
                "Skill {skill} asks for: {}",
                tools.join(", ")
            )));
        }
        for flag in plugin.flags() {
            copy = copy.push(text(flag).size(size::META).style(style::wait));
        }
        copy.push(self.actions(id, plugin)).into()
    }
}
