//! The Billing section of Settings: for each agent, whether its turns are
//! paid by the person's own login or by an API key. See `docs/billing.md`.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::chat::billing::{self, Billing};
use crate::style::{self, size, space};

use super::Message;

#[derive(Debug, Clone)]
pub enum BillingMessage {
    Choose(Agent, Billing),
    TypeCap(String),
    SaveCap,
}

/// What the panel keeps between frames.
#[derive(Debug, Default)]
pub struct Panel {
    cap: String,
    /// The paid switches set in this app's environment, by name.
    exported: Vec<&'static str>,
}

/// One agent's row, as Settings draws it.
#[derive(Debug, Clone)]
pub struct Row {
    pub agent: Agent,
    pub billing: Billing,
}

/// Everything the Billing section draws.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub rows: Vec<Row>,
    pub exported: Vec<&'static str>,
    pub cap: String,
    pub cap_kept: Option<f64>,
}

impl Panel {
    pub fn load(prefs: &crate::shell::prefs::Prefs) -> Self {
        let cap = billing::choice(prefs, Agent::Claude).cap_usd;
        Self {
            cap: cap.map(|cap| format!("{cap:.2}")).unwrap_or_default(),
            exported: billing::exported_here(),
        }
    }

    pub fn facts(&self, prefs: &crate::shell::prefs::Prefs) -> Facts {
        let rows = Agent::ALL
            .into_iter()
            .map(|agent| Row {
                agent,
                billing: match billing::key_only(agent) {
                    true => Billing::Key,
                    false => billing::choice(prefs, agent).billing,
                },
            })
            .collect();
        Facts {
            rows,
            exported: self.exported.clone(),
            cap: self.cap.clone(),
            cap_kept: billing::choice(prefs, Agent::Claude).cap_usd,
        }
    }
}

impl super::App {
    pub(super) fn billing_update(&mut self, message: BillingMessage) -> Task<Message> {
        let panel = &mut self.billing;
        match message {
            BillingMessage::Choose(agent, chosen) => {
                if billing::offers_key(agent) && !billing::key_only(agent) {
                    self.choose(|prefs| {
                        prefs
                            .billing
                            .entry(agent.name().to_string())
                            .or_default()
                            .billing = chosen;
                    });
                }
            }
            BillingMessage::TypeCap(typed) => panel.cap = typed,
            BillingMessage::SaveCap => {
                let cap = cap_of(&panel.cap);
                panel.cap = cap.map(|cap| format!("{cap:.2}")).unwrap_or_default();
                self.choose(|prefs| {
                    prefs
                        .billing
                        .entry(Agent::Claude.name().to_string())
                        .or_default()
                        .cap_usd = cap;
                });
            }
        }
        Task::none()
    }
}

/// A cap typed in dollars. Nothing, zero or words mean no cap.
pub fn cap_of(typed: &str) -> Option<f64> {
    let typed = typed.trim().trim_start_matches('$');
    typed
        .parse::<f64>()
        .ok()
        .filter(|cap| cap.is_finite() && *cap > 0.0)
        .map(|cap| (cap * 100.0).round() / 100.0)
}

fn send(message: BillingMessage) -> Message {
    Message::Billing(message)
}

fn meta(words: impl Into<String>) -> Element<'static, Message> {
    text(words.into())
        .size(size::META)
        .style(style::muted)
        .into()
}

fn small_button(words: &'static str, message: Option<BillingMessage>) -> Element<'static, Message> {
    button(text(words).size(size::LABEL).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::secondary)
        .on_press_maybe(message.map(send))
        .into()
}

/// The two ways to pay, for an agent that has both.
fn modes(agent: Agent, chosen: Billing) -> Element<'static, Message> {
    let part = |words: &'static str, billing: Billing| -> Element<'static, Message> {
        button(
            container(text(words).size(size::LABEL).style(style::inherit)).center_x(Length::Fill),
        )
        .width(Length::Fixed(110.0))
        .padding(Padding::from([space::XXS, space::XS]))
        .style(style::segment(chosen == billing))
        .on_press(send(BillingMessage::Choose(agent, billing)))
        .into()
    };
    container(
        row![
            part("Your login", Billing::Login),
            part("API key", Billing::Key)
        ]
        .spacing(space::XXS),
    )
    .padding(space::XXS)
    .style(style::segments)
    .into()
}

fn cap_form(facts: &Facts) -> Element<'static, Message> {
    let kept = match facts.cap_kept {
        Some(cap) => format!("Each turn stops at ${cap:.2}."),
        None => String::from("No cap: a turn may spend what it needs."),
    };
    let field = text_input("No cap", &facts.cap)
        .size(size::BODY)
        .width(Length::Fixed(120.0))
        .padding(Padding::from([space::XS, space::L]))
        .style(style::input)
        .on_input(|typed| send(BillingMessage::TypeCap(typed)))
        .on_submit(send(BillingMessage::SaveCap));
    column![
        row![
            text("Most one turn may spend, in US dollars")
                .size(size::META)
                .width(Length::Fill),
            field,
            small_button("Set", Some(BillingMessage::SaveCap)),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center),
        meta(kept),
    ]
    .spacing(space::XS)
    .into()
}

fn agent_row(row: &Row, facts: &Facts) -> Element<'static, Message> {
    let agent = row.agent;
    let choice: Element<'static, Message> =
        match (billing::offers_key(agent), billing::key_only(agent)) {
            (true, false) => modes(agent, row.billing),
            (true, true) => meta("API key only"),
            (false, _) if agent.runs_locally() || matches!(agent, Agent::OpenCode) => {
                meta("Your own models")
            }
            (false, _) => meta("Your login only"),
        };
    let mut body = column![
        row![
            text(agent.label())
                .size(size::BODY)
                .font(style::ui_medium())
                .width(Length::Fill),
            choice,
        ]
        .align_y(Alignment::Center),
        meta(billing::explain(agent, row.billing)),
    ]
    .spacing(space::XS);
    if let Some(caution) = agent.caution() {
        body = body.push(text(caution).size(size::META).style(style::wait));
    }
    if row.billing == Billing::Key && agent == Agent::Claude {
        body = body.push(cap_form(facts));
    }
    body.into()
}

/// The section's rows, for Settings to place.
pub fn section(facts: Facts) -> Vec<Element<'static, Message>> {
    let mut rows: Vec<Element<'static, Message>> = Vec::new();
    if !facts.exported.is_empty() {
        let names = facts.exported.join(", ");
        let verb = if facts.exported.len() == 1 {
            "is"
        } else {
            "are"
        };
        let words = format!(
            "{names} {verb} set where this app was started. Chats ignore {}: each agent uses only what you choose here.",
            if facts.exported.len() == 1 {
                "it"
            } else {
                "them"
            }
        );
        rows.push(
            container(text(words).size(size::META))
                .padding(Padding::from([space::S, space::L]))
                .width(Length::Fill)
                .style(style::notice)
                .into(),
        );
    }
    rows.push(meta(
        "Your login is the account you signed in with in each agent's own app. An API key is billed per token by its provider and is kept only in the macOS Keychain.",
    ));
    for row in &facts.rows {
        rows.push(agent_row(row, &facts));
    }
    rows.push(Space::new().height(space::XS).into());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(billing: Billing, exported: Vec<&'static str>) -> Facts {
        let rows = Agent::ALL
            .into_iter()
            .map(|agent| Row {
                agent,
                billing: if agent == Agent::Claude || billing::key_only(agent) {
                    billing
                } else {
                    Billing::Login
                },
            })
            .collect();
        Facts {
            rows,
            exported,
            ..Facts::default()
        }
    }

    fn draw(facts: Facts) -> iced_test::Simulator<'static, Message> {
        let page = column(section(facts));
        iced_test::simulator(Element::from(page))
    }

    #[test]
    fn the_login_is_the_default_and_a_press_chooses_a_key() {
        let mut ui = draw(facts(Billing::Login, Vec::new()));
        // DeepSeek has no login.
        assert!(ui.find("API key only").is_ok());
        assert!(ui.find(crate::chat::deepseek::CAUTION).is_ok());
        assert!(ui.click("API key").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.first(),
            Some(Message::Billing(BillingMessage::Choose(
                Agent::Claude,
                Billing::Key
            )))
        ));
    }

    #[test]
    fn an_exported_switch_is_named_and_its_value_never_drawn() {
        let mut ui = draw(facts(Billing::Login, vec!["ANTHROPIC_API_KEY"]));
        assert!(
            ui.find("ANTHROPIC_API_KEY is set where this app was started. Chats ignore it: each agent uses only what you choose here.")
                .is_ok()
        );
    }

    #[test]
    fn a_cap_is_dollars_and_cents_or_none() {
        assert_eq!(cap_of("1.5"), Some(1.5));
        assert_eq!(cap_of(" $2.345 "), Some(2.35));
        assert_eq!(cap_of("0"), None);
        assert_eq!(cap_of("lots"), None);
        assert_eq!(cap_of(""), None);
    }
}
