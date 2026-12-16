//! The buttons under one agent's copy of the open plugin, the question
//! that comes before each, and what the last command said.

use iced::widget::{button, column, container, row, text};
use iced::{Element, Length, Padding};

use super::view::{label, meta, press, send};
use super::{Message, PluginsMessage, PluginsPane};
use crate::plugins::Plugin;
use crate::plugins::act::{Verb, verbs};
use crate::style::{self, size, space};

impl PluginsPane {
    /// The buttons, or the question before one runs, and what the last
    /// command on this copy said.
    pub(super) fn actions<'a>(&'a self, id: u64, plugin: &'a Plugin) -> Element<'a, Message> {
        let mine = |agent, plugin_id: &str| agent == plugin.agent && plugin_id == plugin.id;
        if let Some((number, planned)) = self.gate.asking().filter(|(_, p)| mine(p.agent, &p.id)) {
            let question = format!(
                "{} {} in {}? This runs:",
                planned.verb.label(),
                plugin.name,
                plugin.agent.label()
            );
            let yes = button(label(planned.verb.label()).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::primary)
                .on_press(send(id, PluginsMessage::Confirm(number)));
            let ask = column![
                label(question),
                text(planned.shown()).size(size::MONO).font(style::mono()),
                row![yes, press("Cancel", Some(send(id, PluginsMessage::Cancel)))]
                    .spacing(space::M),
            ]
            .spacing(space::S);
            return container(ask)
                .padding(Padding::from([space::M, space::L]))
                .width(Length::Fill)
                .style(style::notice)
                .into();
        }
        let idle = self.running.is_none();
        let mut buttons = row![].spacing(space::M);
        for verb in verbs(plugin.agent) {
            let shown = match verb {
                Verb::Disable => plugin.enabled != Some(false),
                Verb::Enable => plugin.enabled == Some(false),
                _ => true,
            };
            if !shown {
                continue;
            }
            let ask = PluginsMessage::Ask(plugin.agent, *verb, plugin.id.clone());
            let mut button = press(verb.label(), idle.then(|| send(id, ask)));
            if *verb == Verb::Remove {
                button = button.style(style::danger);
            }
            buttons = buttons.push(button);
        }
        let mut column = column![buttons].spacing(space::S);
        if verbs(plugin.agent).is_empty() {
            column = column.push(meta("Its CLI has no command to change plugins."));
        }
        if let Some(running) = self.running.as_ref().filter(|p| mine(p.agent, &p.id)) {
            column = column.push(meta(format!("Running: {}", running.shown())).font(style::mono()));
        }
        if let Some(refusal) = &self.refusal {
            column = column.push(label(refusal.as_str()).style(style::bad));
        }
        if let Some((planned, said)) = self.outcome.as_ref().filter(|(p, _)| mine(p.agent, &p.id)) {
            let words = match said {
                Ok(_) => format!("Done: {}. Read again after.", planned.shown()),
                Err(_) => format!("Failed: {}. It said:", planned.shown()),
            };
            column = column.push(label(words));
            let (Ok(printed) | Err(printed)) = said;
            if !printed.is_empty() {
                let shown = container(text(printed.as_str()).size(size::META).font(style::mono()))
                    .padding(Padding::from([space::S, space::L]))
                    .width(Length::Fill);
                column = column.push(match said {
                    Ok(_) => shown.style(style::well(true)),
                    Err(_) => shown.style(style::well_bad),
                });
            }
        }
        column.into()
    }
}
