//! The Billing section of Settings: for each agent, whether its turns are
//! paid by the person's own login or by an API key, and the key itself.
//!
//! A pasted key goes to the Keychain at once and leaves this panel. Only
//! its last four characters are ever drawn. See `docs/billing.md`.

use std::sync::Arc;

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::chat::Agent;
use crate::chat::billing::{self, Billing, Secret};
use crate::chat::keycheck;
use crate::shell::keychain;
use crate::style::{self, size, space};

use super::Message;

/// Text typed into a key field. It prints as hidden, so a message log
/// never shows it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Typed(String);

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Typed(hidden)")
    }
}

#[derive(Debug, Clone)]
pub enum BillingMessage {
    Choose(Agent, Billing),
    Type(Agent, Typed),
    Save(Agent),
    Delete(Agent),
    Check(Agent),
    Checked(Agent, Arc<keycheck::Verdict>),
    TypeCap(String),
    SaveCap,
}

/// What the panel keeps between frames. No saved key is ever held here.
#[derive(Debug, Default)]
pub struct Panel {
    typed: Vec<(Agent, Typed)>,
    /// The last four characters of each saved key, read from the Keychain.
    endings: Vec<(Agent, String)>,
    /// What the last press said, for each agent.
    said: Vec<(Agent, String)>,
    checking: Vec<Agent>,
    cap: String,
    /// The paid switches set in this app's environment, by name.
    exported: Vec<&'static str>,
}

/// One agent's row, as Settings draws it.
#[derive(Debug, Clone)]
pub struct Row {
    pub agent: Agent,
    pub billing: Billing,
    pub ending: Option<String>,
    pub typed: Typed,
    pub said: Option<String>,
    pub checking: bool,
    /// The agent is installed on this Mac.
    pub found: bool,
}

/// Everything the Billing section draws.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub rows: Vec<Row>,
    pub exported: Vec<&'static str>,
    pub cap: String,
    pub cap_kept: Option<f64>,
}

fn find<T: Clone>(list: &[(Agent, T)], agent: Agent) -> Option<T> {
    list.iter()
        .find(|(known, _)| *known == agent)
        .map(|(_, value)| value.clone())
}

fn put<T>(list: &mut Vec<(Agent, T)>, agent: Agent, value: T) {
    list.retain(|(known, _)| *known != agent);
    list.push((agent, value));
}

impl Panel {
    /// Reads which keys are saved, without reading the keys.
    pub fn load(prefs: &crate::shell::prefs::Prefs) -> Self {
        let service = keychain::service();
        let endings = Agent::ALL
            .into_iter()
            .filter(|agent| billing::offers_key(*agent))
            .filter_map(|agent| {
                let ending = keychain::ending(&service, agent.name()).ok().flatten()?;
                Some((agent, ending))
            })
            .collect();
        let cap = billing::choice(prefs, Agent::Claude).cap_usd;
        Self {
            endings,
            cap: cap.map(|cap| format!("{cap:.2}")).unwrap_or_default(),
            exported: billing::exported_here(),
            ..Self::default()
        }
    }

    /// A saved key, as a picture shows it. No Keychain is touched.
    pub fn pose_saved(&mut self, agent: Agent, ending: &str) {
        put(&mut self.endings, agent, String::from(ending));
    }

    pub fn facts(&self, prefs: &crate::shell::prefs::Prefs, installed: &[Agent]) -> Facts {
        let rows = Agent::ALL
            .into_iter()
            .map(|agent| Row {
                agent,
                billing: match billing::key_only(agent) {
                    true => Billing::Key,
                    false => billing::choice(prefs, agent).billing,
                },
                ending: find(&self.endings, agent),
                typed: find(&self.typed, agent).unwrap_or_default(),
                said: find(&self.said, agent),
                checking: self.checking.contains(&agent),
                found: installed.contains(&agent),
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
        let service = keychain::service();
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
            BillingMessage::Type(agent, typed) => put(&mut panel.typed, agent, typed),
            BillingMessage::Save(agent) => {
                let typed = find(&panel.typed, agent).unwrap_or_default();
                panel.typed.retain(|(known, _)| *known != agent);
                let said = match Secret::new(&typed.0) {
                    None => String::from("Paste a key first."),
                    Some(key) => match keychain::save(&service, agent.name(), &key) {
                        Ok(()) => {
                            put(&mut panel.endings, agent, key.ending());
                            String::from("Saved in the Keychain.")
                        }
                        Err(error) => format!("Not saved: {error}."),
                    },
                };
                put(&mut panel.said, agent, said);
            }
            BillingMessage::Delete(agent) => {
                let said = match keychain::delete(&service, agent.name()) {
                    Ok(()) => {
                        panel.endings.retain(|(known, _)| *known != agent);
                        String::from("Deleted from the Keychain.")
                    }
                    Err(error) => format!("Not deleted: {error}."),
                };
                put(&mut panel.said, agent, said);
            }
            BillingMessage::Check(agent) => {
                let Some(provider) = billing::provider(agent) else {
                    return Task::none();
                };
                if panel.checking.contains(&agent) {
                    return Task::none();
                }
                panel.checking.push(agent);
                let ask = move || match keychain::load(&service, agent.name()) {
                    Ok(Some(key)) => keycheck::check(provider, &key),
                    Ok(None) => keycheck::Verdict::Unclear(String::from("no key is saved")),
                    Err(error) => keycheck::Verdict::Unclear(error),
                };
                return Task::perform(
                    async move {
                        let asked = tokio::task::spawn_blocking(ask).await;
                        asked.unwrap_or_else(|error| keycheck::Verdict::Unclear(error.to_string()))
                    },
                    move |verdict| {
                        let said = BillingMessage::Checked(agent, Arc::new(verdict));
                        Message::Billing(said)
                    },
                );
            }
            BillingMessage::Checked(agent, verdict) => {
                panel.checking.retain(|known| *known != agent);
                put(&mut panel.said, agent, verdict.words());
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
        .width(Length::Fill)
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

/// The key's field and buttons, for an agent on a key.
fn key_form(row: &Row) -> Element<'static, Message> {
    let agent = row.agent;
    let (state, hint) = match &row.ending {
        Some(ending) => (
            format!("Key saved in the Keychain, ends in {ending}."),
            "Paste a new key to replace it",
        ),
        None => (String::from("No key saved yet."), "Paste your API key"),
    };
    let field = text_input(hint, &row.typed.0)
        .secure(true)
        .size(size::BODY)
        .padding(Padding::from([space::XS, space::L]))
        .style(style::input)
        .on_input(move |typed| send(BillingMessage::Type(agent, Typed(typed))))
        .on_submit(send(BillingMessage::Save(agent)));
    let typed = !row.typed.0.trim().is_empty();
    let saved = row.ending.is_some();
    let save_words = if saved { "Replace" } else { "Save" };
    let mut buttons = row![small_button(
        save_words,
        typed.then_some(BillingMessage::Save(agent))
    )]
    .spacing(space::M)
    .align_y(Alignment::Center);
    if saved {
        let check = (!row.checking).then_some(BillingMessage::Check(agent));
        buttons = buttons
            .push(small_button("Check key", check))
            .push(small_button("Delete", Some(BillingMessage::Delete(agent))));
    }
    let mut form = column![text(state).size(size::META), field, buttons].spacing(space::XS);
    let said = match row.checking {
        true => Some(String::from("Asking the provider...")),
        false => row.said.clone(),
    };
    if let Some(said) = said {
        form = form.push(meta(said));
    }
    form.into()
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
        text("Most one turn may spend, in US dollars").size(size::META),
        row![field, small_button("Set", Some(BillingMessage::SaveCap)),]
            .spacing(space::M)
            .align_y(Alignment::Center),
        meta(kept),
    ]
    .spacing(space::XS)
    .into()
}

/// Whether nobody bills an agent's turns, because the models are the
/// person's own.
fn own_models(agent: Agent) -> bool {
    agent.runs_locally() || matches!(agent, Agent::OpenCode)
}

fn agent_row(row: &Row, facts: &Facts) -> Element<'static, Message> {
    let agent = row.agent;
    let choice: Element<'static, Message> =
        match (billing::offers_key(agent), billing::key_only(agent)) {
            (true, false) => modes(agent, row.billing),
            (true, true) => meta("API key only"),
            (false, _) => meta("Your login only"),
        };
    let name = text(agent.label())
        .size(size::BODY)
        .font(style::ui_medium())
        .width(Length::Fill);
    let head: Element<'static, Message> =
        match billing::offers_key(agent) && !billing::key_only(agent) {
            true => column![name, choice].spacing(space::XS).into(),
            false => row![name, choice].align_y(Alignment::Center).into(),
        };
    // What a login means is said once, above the rows.
    let explained =
        (row.billing == Billing::Key).then(|| meta(billing::explain(agent, row.billing)));
    let mut body = column![head].extend(explained).spacing(space::XS);
    if let Some(caution) = agent.caution() {
        body = body.push(text(caution).size(size::META).style(style::wait));
    }
    if row.billing == Billing::Key {
        body = body.push(key_form(row));
        if agent == Agent::Claude {
            body = body.push(cap_form(facts));
        }
    }
    body.into()
}

/// Several agents that have nothing to choose, on one line.
fn line(name: &'static str, agents: &str, says: &'static str) -> Element<'static, Message> {
    column![
        text(name).size(size::BODY).font(style::ui_medium()),
        text(agents.to_string()).size(size::LABEL),
        meta(says),
    ]
    .spacing(space::XS)
    .into()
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
    let names = |keep: &dyn Fn(&Row) -> bool| {
        let kept = facts.rows.iter().filter(|row| keep(row));
        let names: Vec<&str> = kept.map(|row| row.agent.label()).collect();
        names.join(", ")
    };
    for row in &facts.rows {
        if row.found && !own_models(row.agent) {
            rows.push(agent_row(row, &facts));
        }
    }
    let own = names(&|row| row.found && own_models(row.agent));
    if !own.is_empty() {
        rows.push(line("Your own models", &own, "Nobody bills these turns."));
    }
    let missing = names(&|row| !row.found);
    if !missing.is_empty() {
        let says = "An agent is listed above once it is installed and the app is started again.";
        rows.push(line("Not installed", &missing, says));
    }
    rows.push(Space::new().height(space::XS).into());
    rows
}

/// Opens Settings at the Billing section for a picture. `billing-key`
/// also poses Claude Code on a key that ends in 0000, with a cap. Nothing
/// is saved and the Keychain is not touched. `KRANG_SELFTEST_OFFSET` says
/// how far down to scroll.
pub(super) fn scene(app: &mut super::App, show: &str) -> Task<Message> {
    if show == "billing-key" {
        // Kept in the scene's own state folder too, since opening Settings
        // reads the choices again.
        app.choose(|prefs| {
            let choice = prefs
                .billing
                .entry(Agent::Claude.name().to_string())
                .or_default();
            choice.billing = Billing::Key;
            choice.cap_usd = Some(1.5);
        });
        app.billing.cap = String::from("1.50");
        app.billing.pose_saved(Agent::Claude, "0000");
        app.billing.pose_saved(Agent::DeepSeek, "4242");
    }
    let offset: f32 = std::env::var("KRANG_SELFTEST_OFFSET")
        .ok()
        .and_then(|offset| offset.parse().ok())
        .unwrap_or(0.0);
    app.bar.settings = super::settings::Page::Agents;
    let open = Task::done(Message::Shortcut(super::shortcuts::Action::Settings));
    let wait = Task::perform(
        tokio::time::sleep(std::time::Duration::from_millis(400)),
        |()| (),
    );
    // A scroll alone does not draw a frame, so the same cap is typed again.
    let redraw = send(BillingMessage::TypeCap(app.billing.cap.clone()));
    open.chain(wait.then(move |()| {
        iced::widget::operation::scroll_to(
            super::settings::scroll_id(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(offset),
            },
        )
    }))
    .chain(Task::done(redraw))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(billing: Billing, ending: Option<&str>, exported: Vec<&'static str>) -> Facts {
        let rows = Agent::ALL
            .into_iter()
            .map(|agent| Row {
                agent,
                billing: if agent == Agent::Claude || billing::key_only(agent) {
                    billing
                } else {
                    Billing::Login
                },
                ending: ending.filter(|_| agent == Agent::Claude).map(String::from),
                typed: Typed::default(),
                said: None,
                checking: false,
                found: agent != Agent::Codex,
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
    fn a_saved_key_shows_only_its_last_four_and_its_buttons() {
        let mut ui = draw(facts(Billing::Key, Some("0000"), Vec::new()));
        assert!(ui.find("Key saved in the Keychain, ends in 0000.").is_ok());
        assert!(ui.click("Check key").is_ok());
        assert!(ui.click("Delete").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [
                Message::Billing(BillingMessage::Check(Agent::Claude)),
                Message::Billing(BillingMessage::Delete(Agent::Claude)),
            ]
        ));
    }

    #[test]
    fn the_login_is_the_default_and_a_press_chooses_a_key() {
        let mut ui = draw(facts(Billing::Login, None, Vec::new()));
        assert!(ui.find("Paste your API key").is_err());
        // DeepSeek has no login, so its key field is always there.
        assert!(ui.find("API key only").is_ok());
        // One with nothing to choose is only named.
        assert!(ui.find("Not installed").is_ok() && ui.find("Codex").is_ok());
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
        let mut ui = draw(facts(Billing::Login, None, vec!["ANTHROPIC_API_KEY"]));
        assert!(
            ui.find("ANTHROPIC_API_KEY is set where this app was started. Chats ignore it: each agent uses only what you choose here.")
                .is_ok()
        );
    }

    #[test]
    fn typed_keys_never_print() {
        let typed = BillingMessage::Type(Agent::Claude, Typed(String::from("sk-test-0000")));
        assert!(!format!("{:?}", Message::Billing(typed)).contains("sk-test"));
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
