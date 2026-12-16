//! What each CLI prints about its plugins, read into [`Plugin`]s. A field
//! a CLI leaves out stays unknown, and a field it adds is ignored. Every
//! text a plugin's author wrote is made plain here.

use std::path::PathBuf;

use serde_json::Value;

use super::{DESCRIPTION_MOST, NAME_MOST, Parts, Plugin, plain};
use crate::chat::Agent;

fn text(value: Option<&Value>, most: usize) -> Option<String> {
    let text = value?.as_str()?;
    Some(plain(text, most)).filter(|text| !text.is_empty())
}

fn names(value: Option<&Value>) -> Option<Vec<String>> {
    let items: Vec<String> = match value? {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Value::Object(map) => map.keys().cloned().collect(),
        _ => return None,
    };
    Some(
        items
            .into_iter()
            .map(|name: String| plain(&name, NAME_MOST))
            .collect(),
    )
}

/// The name in an id such as `name@market`.
fn bare(id: &str) -> String {
    plain(id.split('@').next().unwrap_or(id), NAME_MOST)
}

/// `claude plugin list --json`: an array of installed plugins.
pub fn claude_list(printed: &str) -> Result<Vec<Plugin>, String> {
    let value: Value = serde_json::from_str(printed)
        .map_err(|error| format!("`claude plugin list --json` printed no JSON: {error}"))?;
    let items = value
        .as_array()
        .ok_or("`claude plugin list --json` printed no list")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            Some(Plugin {
                agent: Agent::Claude,
                name: bare(&id),
                version: text(item.get("version"), NAME_MOST).filter(|v| v != "unknown"),
                source: id
                    .split_once('@')
                    .map(|(_, market)| plain(market, NAME_MOST)),
                enabled: item.get("enabled").and_then(Value::as_bool),
                description: text(item.get("summary"), DESCRIPTION_MOST),
                parts: Parts {
                    mcp: names(item.get("mcpServers")),
                    ..Parts::default()
                },
                path: item
                    .get("installPath")
                    .and_then(Value::as_str)
                    .map(PathBuf::from),
                id,
                ..Plugin::default()
            })
        })
        .collect())
}

/// A cost as Claude Code prints it, such as `~2,599` or `~2.7k`.
fn tokens(printed: &str) -> Option<u64> {
    let figure = printed.trim().trim_start_matches('~').replace(',', "");
    match figure.strip_suffix('k') {
        Some(thousands) => thousands
            .parse::<f64>()
            .ok()
            .map(|k| (k * 1000.0).round() as u64),
        None => figure.parse().ok(),
    }
}

/// `claude plugin details <name>` is text. This takes what it adds, the
/// always-on cost and the cost lines into a plugin read from the list.
/// A plugin it cannot find is an error, though the CLI exits with 0.
pub fn claude_details(printed: &str, plugin: &mut Plugin) -> Result<(), String> {
    if printed
        .lines()
        .next()
        .is_some_and(|line| line.contains("not found"))
    {
        return Err(plain(
            printed.lines().next().unwrap_or_default(),
            DESCRIPTION_MOST,
        ));
    }
    let mut in_costs = false;
    for line in printed.lines() {
        let trimmed = line.trim();
        if let Some(description) = trimmed.strip_prefix("Description:") {
            plugin.description = Some(plain(description, DESCRIPTION_MOST));
        } else if let Some(rest) = trimmed.strip_prefix("Always-on:") {
            plugin.always_on = rest.split_whitespace().next().and_then(tokens);
        } else if trimmed.starts_with("component ") {
            in_costs = true;
        } else if in_costs && trimmed.is_empty() {
            in_costs = false;
        } else if in_costs {
            let cells: Vec<&str> = split_columns(trimmed);
            if let [part, always, used] = cells[..] {
                let plain = |cell: &str| plain(cell, NAME_MOST);
                plugin.costs.push([plain(part), plain(always), plain(used)]);
            }
        } else if let Some((kind, list)) = inventory(trimmed) {
            let slot = match kind {
                "Skills" => &mut plugin.parts.skills,
                "Commands" => &mut plugin.parts.commands,
                "Agents" => &mut plugin.parts.agents,
                "Hooks" => &mut plugin.parts.hooks,
                "MCP servers" => &mut plugin.parts.mcp,
                _ => continue,
            };
            *slot = Some(list);
        }
    }
    Ok(())
}

/// Columns set apart by two spaces or more.
fn split_columns(line: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("  ") {
        cells.push(rest[..at].trim());
        rest = rest[at..].trim_start();
    }
    if !rest.is_empty() {
        cells.push(rest.trim());
    }
    cells
}

/// A line such as `Skills (2)  hi, tidy` or `MCP servers (1)  demo  (note)`.
fn inventory(line: &str) -> Option<(&str, Vec<String>)> {
    let (kind, rest) = line.split_once(" (")?;
    let (count, rest) = rest.split_once(')')?;
    let count: usize = count.parse().ok()?;
    // What follows two spaces and a bracket is the CLI's own note.
    let listed = rest.trim_start().split("  (").next().unwrap_or_default();
    let items: Vec<String> = listed
        .split(", ")
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| plain(item, NAME_MOST))
        .collect();
    (count == 0 || !items.is_empty()).then_some((kind, items))
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
