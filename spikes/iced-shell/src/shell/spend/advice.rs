//! What the numbers show: observations the usage pane lists under its
//! charts. Each rule is one function. It gives a sentence and the figures
//! the sentence rests on, and it gives nothing when a figure is missing.
//!
//! No rule names a saving. The only money a sentence may hold is a plan
//! price the person typed, or a cost a CLI printed, each called what it is.

use super::history::Hit;
use super::plans::{Report, money};
use super::{Clock, DAY, Span, within};
use crate::chat::Agent;
use crate::shell::ledger::Entry;

#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    pub text: String,
    /// The figures behind the sentence, each with where it came from.
    pub basis: Vec<String>,
}

/// A subscription is called idle after this many days with no turn.
pub const IDLE_DAYS: u64 = 14;
/// A small turn is under this many tokens, in and out together.
pub const SMALL_TOKENS: u64 = 500;
/// Small turns are worth a line from this many, and this share of the
/// agent's turns.
pub const SMALL_TURNS: u64 = 10;
pub const SMALL_SHARE: f64 = 0.25;
/// Limits are hit "often" from this many turns in 7 days.
pub const HITS: u64 = 3;

const IN_APP: &str = "Counts only turns run in this app, from its ledger.";

fn price(report: &Report) -> Option<String> {
    let plan = report.plan.as_ref()?;
    let price = money(plan.monthly?, plan.currency.as_deref());
    Some(format!("Plan price you entered: {price} a month."))
}

/// A typed subscription with no turn in [`IDLE_DAYS`] days. `ledger_days`
/// is how far back the ledger goes: an agent with no turn at all is only
/// reported when the ledger itself is that old.
pub fn idle(report: &Report, ledger_days: Option<u64>) -> Option<Advice> {
    report.plan.as_ref()?;
    let label = report.agent.label();
    let said = match (report.idle_days, ledger_days) {
        (Some(days), _) if days >= IDLE_DAYS => format!("{label}: no turns in {days} days."),
        (None, Some(days)) if days >= IDLE_DAYS => {
            format!("{label}: no turns in this app's ledger, which goes back {days} days.")
        }
        _ => return None,
    };
    let text = [Some(said), price(report)].into_iter().flatten();
    Some(Advice {
        text: text.collect::<Vec<_>>().join(" "),
        basis: vec![String::from(IN_APP)],
    })
}

fn is_small(entry: &Entry) -> bool {
    match (entry.usage.input_tokens, entry.usage.output_tokens) {
        (Some(input), Some(output)) => input + output < SMALL_TOKENS,
        _ => false,
    }
}

/// Many small turns in the last 7 days going to a hosted agent that has a
/// typed plan price or a printed cost, while a local model answered turns
/// that small in this app in the last 30 days. The hosted agent with the
/// most small turns is given.
pub fn small_turns(entries: &[Entry], reports: &[Report], clock: Clock) -> Option<Advice> {
    let month = within(entries, Span::Month, clock);
    let local = month
        .iter()
        .filter(|e| e.agent.runs_locally() && is_small(e))
        .count();
    if local == 0 {
        return None;
    }
    let week = within(entries, Span::Week, clock);
    let costly = |agent: Agent| {
        let typed = reports.iter().any(|report| {
            report.agent == agent
                && report
                    .plan
                    .as_ref()
                    .is_some_and(|plan| plan.monthly.is_some())
        });
        typed
            || week
                .iter()
                .any(|e| e.agent == agent && e.usage.cost_usd.is_some_and(|c| c > 0.0))
    };
    let count = |agent: Agent| {
        let own = week.iter().filter(|entry| entry.agent == agent);
        let small = own.clone().filter(|entry| is_small(entry)).count() as u64;
        (small, own.count() as u64)
    };
    let hosted = Agent::ALL
        .into_iter()
        .filter(|agent| !agent.runs_locally() && costly(*agent));
    let (agent, (small, turns)) = hosted
        .map(|agent| (agent, count(agent)))
        .max_by_key(|(_, (small, _))| *small)?;
    // Turn counts stay far below 2^52, where f64 stops being exact.
    if small < SMALL_TURNS || (small as f64) < SMALL_SHARE * turns as f64 {
        return None;
    }
    let label = agent.label();
    let mut basis = vec![String::from(
        "A turn's tokens are its input and output as the CLI reported them, kept in this app's ledger.",
    )];
    let printed: f64 = week
        .iter()
        .filter(|entry| entry.agent == agent && is_small(entry))
        .filter_map(|entry| entry.usage.cost_usd)
        .sum();
    if printed > 0.0 {
        basis.push(format!(
            "{label} printed ${printed:.2} as the API-equivalent cost of those turns. That is not money paid on a subscription."
        ));
    }
    Some(Advice {
        text: format!(
            "{small} of {label}'s {turns} turns in the last 7 days were under {SMALL_TOKENS} tokens. A local model answered {local} turns that small in this app in the last 30 days, on this Mac."
        ),
        basis,
    })
}

/// The agents whose turns ended at a usage limit [`HITS`] times or more in
/// the last 7 days.
pub fn limit_hits(hits: &[Hit], clock: Clock) -> Vec<Advice> {
    let recent = |hit: &&Hit| Span::Week.contains(clock, hit.at);
    let count = |agent| {
        hits.iter()
            .filter(recent)
            .filter(|hit| hit.agent == agent)
            .count() as u64
    };
    Agent::ALL
        .into_iter()
        .map(|agent| (agent, count(agent)))
        .filter(|(_, count)| *count >= HITS)
        .map(|(agent, count)| Advice {
            text: format!(
                "{}: {count} turns ended at a usage limit in the last 7 days.",
                agent.label()
            ),
            basis: vec![String::from(
                "Counted by this app, from the CLI's own limit message at the end of a turn.",
            )],
        })
        .collect()
}

/// Every observation that holds now, in a fixed order.
pub fn all(entries: &[Entry], reports: &[Report], hits: &[Hit], clock: Clock) -> Vec<Advice> {
    let oldest = entries.iter().map(|entry| entry.at).min();
    let ledger_days = oldest.map(|at| clock.now.saturating_sub(at) / DAY);
    let mut found = limit_hits(hits, clock);
    found.extend(
        reports
            .iter()
            .filter_map(|report| idle(report, ledger_days)),
    );
    found.extend(small_turns(entries, reports, clock));
    found
}

#[cfg(test)]
mod tests {
    use super::super::plans::{Plan, report};
    use super::super::tests::{CLOCK, turn};
    use super::*;

    fn plan(monthly: Option<f64>) -> Plan {
        Plan {
            monthly,
            currency: Some(String::from("USD")),
            ..Plan::default()
        }
    }

    #[test]
    fn an_idle_subscription_is_named_with_its_typed_price() {
        let now = CLOCK.now;
        let entries = [
            turn(now - 23 * DAY - 60, Agent::Codex, 500, 50, None),
            turn(now - DAY, Agent::Claude, 500, 50, None),
        ];
        let typed = plan(Some(20.0));
        let codex = idle(
            &report(Agent::Codex, Some(&typed), &entries, CLOCK),
            Some(23),
        );
        assert_eq!(
            codex.map(|advice| advice.text).as_deref(),
            Some("Codex: no turns in 23 days. Plan price you entered: $20.00 a month.")
        );
        // No price typed: the sentence has no money in it.
        let bare = idle(
            &report(Agent::Codex, Some(&plan(None)), &entries, CLOCK),
            Some(23),
        );
        assert_eq!(
            bare.map(|advice| advice.text).as_deref(),
            Some("Codex: no turns in 23 days.")
        );
        // Used yesterday, or no subscription typed: silent.
        assert_eq!(
            idle(
                &report(Agent::Claude, Some(&typed), &entries, CLOCK),
                Some(23)
            ),
            None
        );
        assert_eq!(
            idle(&report(Agent::Codex, None, &entries, CLOCK), Some(23)),
            None
        );
        // Never used: only said once the ledger itself is old enough.
        let gemini = report(Agent::Gemini, Some(&typed), &entries, CLOCK);
        assert_eq!(idle(&gemini, Some(3)), None);
        assert_eq!(idle(&gemini, None), None);
        let said = idle(&gemini, Some(23))
            .map(|advice| advice.text)
            .unwrap_or_default();
        assert!(
            said.starts_with("Gemini: no turns in this app's ledger, which goes back 23 days.")
        );
    }

    #[test]
    fn small_turns_need_a_costly_agent_and_a_local_model_that_did_the_same() {
        let now = CLOCK.now;
        let mut entries: Vec<Entry> = (0..12)
            .map(|n| turn(now - n * 3600, Agent::Claude, 200, 50, Some(0.01)))
            .collect();
        entries.extend((0..8).map(|n| turn(now - n * 3600, Agent::Claude, 9000, 900, Some(0.2))));
        // No local model has answered a small turn: silent.
        assert_eq!(small_turns(&entries, &[], CLOCK), None);
        entries.push(turn(now - 9 * DAY, Agent::Local, 100, 40, Some(0.0)));
        let advice = small_turns(&entries, &[], CLOCK);
        assert_eq!(
            advice.as_ref().map(|advice| advice.text.as_str()),
            Some(
                "12 of Claude Code's 20 turns in the last 7 days were under 500 tokens. A local model answered 1 turns that small in this app in the last 30 days, on this Mac."
            )
        );
        let basis = advice
            .map(|advice| advice.basis.join(" "))
            .unwrap_or_default();
        assert!(basis.contains("printed $0.12") && basis.contains("not money paid"));
        // Too few, or too small a share of the agent's turns: silent.
        assert_eq!(small_turns(&entries[3..], &[], CLOCK), None);
        entries.extend((0..40).map(|n| turn(now - n * 60, Agent::Claude, 9000, 900, Some(0.2))));
        assert_eq!(small_turns(&entries, &[], CLOCK), None);
        // An agent with no typed price and no printed cost is not called costly.
        let mut codex: Vec<Entry> = (0..12)
            .map(|n| turn(now - n * 3600, Agent::Codex, 200, 50, None))
            .collect();
        codex.push(turn(now - DAY, Agent::Qwen, 100, 40, None));
        assert_eq!(small_turns(&codex, &[], CLOCK), None);
        let typed = [report(Agent::Codex, Some(&plan(Some(20.0))), &codex, CLOCK)];
        assert!(small_turns(&codex, &typed, CLOCK).is_some());
    }

    #[test]
    fn limit_hits_are_counted_per_agent_over_seven_days() {
        let hit = |days: u64, agent| Hit {
            at: CLOCK.now - days * DAY,
            agent,
        };
        let hits = [
            hit(0, Agent::Claude),
            hit(1, Agent::Claude),
            hit(6, Agent::Claude),
            hit(9, Agent::Claude),
            hit(1, Agent::Codex),
            hit(2, Agent::Codex),
        ];
        let found = limit_hits(&hits, CLOCK);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].text,
            "Claude Code: 3 turns ended at a usage limit in the last 7 days."
        );
        assert!(limit_hits(&hits[1..], CLOCK).is_empty());
    }
}
