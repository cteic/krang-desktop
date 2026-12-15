//! What the numbers show: observations the usage pane lists under its
//! charts. Each rule is one function. It gives a sentence and the figures
//! the sentence rests on, and it gives nothing when a figure is missing.
//!
//! No rule names a saving. The only money a sentence may hold is a plan
//! price the person typed, or a cost a CLI printed, each called what it is.

use super::history::{Hit, Meter, Reading, latest};
use super::plans::{Report, money};
use super::{Clock, DAY, Span, project_of, within};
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
/// A weekly limit is "near its reset" in its last day.
pub const NEAR_RESET_SECONDS: i64 = 24 * 60 * 60;
/// An allowance is "mostly unused" when at least this share is left.
pub const MOSTLY_UNUSED: f64 = 0.5;
/// An untouched limit is reported once its readings span this many days.
pub const UNTOUCHED_DAYS: u64 = 7;
/// Two agents share a project when each has this many turns in 7 days.
pub const SHARED_TURNS: u64 = 5;
/// An agent is "far below its allowance" with this share left.
pub const FAR_BELOW: f64 = 0.7;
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

fn named(agent: Agent, meter: &Meter) -> String {
    let parts = [agent.label(), meter.group.as_str(), meter.name.as_str()];
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(", ")
}

/// The weekly limits of an agent whose printed allowance was mostly unused
/// near its reset, with how many resets running that held. Also a weekly
/// limit every reading showed untouched for [`UNTOUCHED_DAYS`] days: the
/// CLI prints no reset time for an unused limit, so no period is counted.
pub fn unused_allowance(agent: Agent, readings: &[Reading]) -> Vec<Advice> {
    // Each weekly meter with its reading time, grouped by limit, oldest first.
    let mut limits: Vec<(String, Vec<(u64, &Meter)>)> = Vec::new();
    let mut own: Vec<&Reading> = readings.iter().filter(|r| r.agent == agent).collect();
    own.sort_by_key(|reading| reading.at);
    for reading in own {
        for meter in reading.meters.iter().filter(|meter| meter.is_weekly()) {
            let name = named(agent, meter);
            match limits.iter_mut().find(|(known, _)| *known == name) {
                Some((_, seen)) => seen.push((reading.at, meter)),
                None => limits.push((name, vec![(reading.at, meter)])),
            }
        }
    }
    let mut found = Vec::new();
    for (name, seen) in &limits {
        found.extend(untouched(name, seen).or_else(|| unused_near_reset(name, seen)));
    }
    found
}

fn untouched(name: &str, seen: &[(u64, &Meter)]) -> Option<Advice> {
    let unused = |(_, meter): &(u64, &Meter)| {
        meter.remaining_fraction == Some(1.0) && meter.resets().is_none()
    };
    let days = (seen.last()?.0 - seen.first()?.0) / DAY;
    (days >= UNTOUCHED_DAYS && seen.iter().all(unused)).then(|| Advice {
        text: format!(
            "{name}: each of {} readings over {days} days printed 1 remaining and no reset time.",
            seen.len()
        ),
        basis: vec![String::from("Printed by the CLI, read by this app.")],
    })
}

fn unused_near_reset(name: &str, seen: &[(u64, &Meter)]) -> Option<Advice> {
    // The last reading before each reset, newest reset first.
    let mut periods: Vec<(i64, u64, f64)> = Vec::new();
    for (at, meter) in seen.iter().rev() {
        let (Some(reset), Some(left)) = (meter.resets(), meter.remaining_fraction) else {
            continue;
        };
        if *at as i64 <= reset && periods.iter().all(|(known, ..)| *known != reset) {
            periods.push((reset, *at, left));
        }
    }
    periods.sort_by_key(|(reset, ..)| std::cmp::Reverse(*reset));
    let near = |(reset, at, _): &(i64, u64, f64)| reset - *at as i64 <= NEAR_RESET_SECONDS;
    // A period still under way, last read long before its reset, says nothing yet.
    let closed: Vec<&(i64, u64, f64)> = periods.iter().skip_while(|period| !near(period)).collect();
    let run = closed
        .iter()
        .take_while(|period| near(period) && period.2 >= MOSTLY_UNUSED)
        .count();
    let (reset, at, left) = **closed.first().filter(|_| run > 0)?;
    let hours = (reset - at as i64) / 3600;
    let repeat = match run {
        1 => String::from("Seen for 1 reset so far."),
        run => format!("The same held for {run} resets running."),
    };
    Some(Advice {
        text: format!(
            "{name}: {left} of the allowance was left {hours} hours before its reset. {repeat}"
        ),
        basis: vec![String::from(
            "The remaining share is the CLI's printed figure. This app kept each reading and its time.",
        )],
    })
}

/// Two hosted agents that each ran [`SHARED_TURNS`] turns in one project in
/// the last 7 days, where the last reading of one showed a weekly limit
/// with [`FAR_BELOW`] or more left. The pair with the most turns is given.
pub fn overlap(
    entries: &[Entry],
    projects: &[String],
    readings: &[Reading],
    clock: Clock,
) -> Option<Advice> {
    let week = within(entries, Span::Week, clock);
    let roomy = |agent: Agent| {
        let meters = latest(readings, agent)?.meters.iter();
        meters.filter(|meter| meter.is_weekly()).find(|meter| {
            meter
                .remaining_fraction
                .is_some_and(|left| left >= FAR_BELOW)
        })
    };
    let mut best: Option<(u64, Advice)> = None;
    let mut counts: Vec<(String, Agent, u64)> = Vec::new();
    for entry in week.iter().filter(|entry| !entry.agent.runs_locally()) {
        let project = project_of(entry.directory.as_deref(), projects);
        match counts
            .iter_mut()
            .find(|(p, a, _)| *p == project && *a == entry.agent)
        {
            Some((.., turns)) => *turns += 1,
            None => counts.push((project, entry.agent, 1)),
        }
    }
    counts.retain(|(.., turns)| *turns >= SHARED_TURNS);
    for (project, spare, spare_turns) in &counts {
        let Some(meter) = roomy(*spare) else { continue };
        for (_, busy, busy_turns) in counts.iter().filter(|(p, a, _)| p == project && a != spare) {
            let both = spare_turns + busy_turns;
            if best.as_ref().is_some_and(|(most, _)| *most >= both) {
                continue;
            }
            let left = meter.remaining_fraction.unwrap_or_default();
            let text = format!(
                "{} and {} both worked in {project} in the last 7 days: {busy_turns} and {spare_turns} turns. {} printed {left} remaining when last read.",
                busy.label(),
                spare.label(),
                named(*spare, meter),
            );
            let basis = vec![
                String::from("Turns are counted from this app's ledger."),
                String::from("The remaining share is the CLI's printed figure."),
            ];
            best = Some((both, Advice { text, basis }));
        }
    }
    best.map(|(_, advice)| advice)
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
pub fn all(
    entries: &[Entry],
    reports: &[Report],
    readings: &[Reading],
    hits: &[Hit],
    projects: &[String],
    clock: Clock,
) -> Vec<Advice> {
    let oldest = entries.iter().map(|entry| entry.at).min();
    let ledger_days = oldest.map(|at| clock.now.saturating_sub(at) / DAY);
    let mut found = limit_hits(hits, clock);
    found.extend(
        reports
            .iter()
            .filter_map(|report| idle(report, ledger_days)),
    );
    for agent in Agent::ALL {
        found.extend(unused_allowance(agent, readings));
    }
    found.extend(overlap(entries, projects, readings, clock));
    found.extend(small_turns(entries, reports, clock));
    found
}

#[cfg(test)]
mod tests {
    use super::super::history::tests_support::{reading, weekly};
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

    // The resets fall on Mondays at 07:00 UTC: 14, 7 and 1 December 2026.
    const RESETS: [(&str, u64); 3] = [
        ("2026-12-14T07:00:00Z", 1_797_231_600),
        ("2026-12-07T07:00:00Z", 1_796_626_800),
        ("2026-11-30T07:00:00Z", 1_796_022_000),
    ];

    #[test]
    fn an_allowance_left_unused_near_its_reset_is_counted_by_resets() {
        let agy = Agent::Antigravity;
        let mut kept: Vec<Reading> = RESETS
            .iter()
            .map(|(text, reset)| reading(agy, reset - 9 * 3600, weekly(0.82, Some(text))))
            .collect();
        let said = |kept: &[Reading]| {
            let found = unused_allowance(agy, kept);
            found.first().map(|advice| advice.text.clone())
        };
        assert_eq!(
            said(&kept).as_deref(),
            Some(
                "Antigravity, Gemini Models, Weekly Limit Remaining: 0.82 of the allowance was left 9 hours before its reset. The same held for 3 resets running."
            )
        );
        // A new period, read days before its reset, says nothing yet and
        // does not hide the ones before it.
        kept.push(reading(
            agy,
            RESETS[0].1 + 3600,
            weekly(0.95, Some("2026-12-21T07:00:00Z")),
        ));
        assert!(said(&kept).is_some_and(|text| text.contains("3 resets running")));
        // The middle period was mostly used, so the run is one.
        kept[1] = reading(agy, RESETS[1].1 - 3600, weekly(0.2, Some(RESETS[1].0)));
        assert!(said(&kept).is_some_and(|text| text.ends_with("Seen for 1 reset so far.")));
        // The newest closed period was mostly used: silent.
        kept[0] = reading(agy, RESETS[0].1 - 3600, weekly(0.1, Some(RESETS[0].0)));
        assert_eq!(said(&kept), None);
        // Readings taken long before every reset, another agent's readings,
        // and a reset time that is not a time: silent.
        let early = [reading(
            agy,
            RESETS[0].1 - 3 * DAY,
            weekly(0.9, Some(RESETS[0].0)),
        )];
        assert_eq!(said(&early), None);
        assert!(unused_allowance(Agent::Claude, &kept).is_empty());
        let vague = [reading(agy, RESETS[0].1 - 3600, weekly(0.9, Some("soon")))];
        assert_eq!(said(&vague), None);
    }

    #[test]
    fn a_limit_never_touched_is_said_once_readings_span_a_week() {
        let agy = Agent::Antigravity;
        let at = |days: u64| CLOCK.now - days * DAY;
        let kept = [
            reading(agy, at(21), weekly(1.0, None)),
            reading(agy, at(9), weekly(1.0, None)),
            reading(agy, at(0), weekly(1.0, None)),
        ];
        let found = unused_allowance(agy, &kept);
        assert_eq!(
            found.first().map(|advice| advice.text.as_str()),
            Some(
                "Antigravity, Gemini Models, Weekly Limit Remaining: each of 3 readings over 21 days printed 1 remaining and no reset time."
            )
        );
        assert!(unused_allowance(agy, &kept[1..2]).is_empty());
        let touched = [
            kept[0].clone(),
            reading(agy, at(0), weekly(0.9, Some(RESETS[0].0))),
        ];
        assert!(unused_allowance(agy, &touched).is_empty());
    }

    #[test]
    fn two_hosted_agents_in_one_project_with_one_far_below_its_allowance() {
        let now = CLOCK.now;
        let in_project = |agent, n: u64| {
            let mut entry = turn(now - n * 600, agent, 4000, 400, None);
            entry.directory = Some(String::from("/Users/demo/src/demo-api"));
            entry
        };
        let mut entries: Vec<Entry> = (0..9).map(|n| in_project(Agent::Claude, n)).collect();
        entries.extend((0..5).map(|n| in_project(Agent::Antigravity, n)));
        entries.extend((0..6).map(|n| in_project(Agent::Qwen, n)));
        let projects = [String::from("/Users/demo/src/demo-api")];
        let roomy = [reading(
            Agent::Antigravity,
            now - 60,
            weekly(0.82, Some(RESETS[0].0)),
        )];
        let said = overlap(&entries, &projects, &roomy, CLOCK).map(|advice| advice.text);
        assert_eq!(
            said.as_deref(),
            Some(
                "Claude Code and Antigravity both worked in demo-api in the last 7 days: 9 and 5 turns. Antigravity, Gemini Models, Weekly Limit Remaining printed 0.82 remaining when last read."
            )
        );
        // No reading, a limit mostly used, or too few turns: silent.
        assert_eq!(overlap(&entries, &projects, &[], CLOCK), None);
        let tight = [reading(
            Agent::Antigravity,
            now - 60,
            weekly(0.3, Some(RESETS[0].0)),
        )];
        assert_eq!(overlap(&entries, &projects, &tight, CLOCK), None);
        assert_eq!(overlap(&entries[5..], &projects, &roomy, CLOCK), None);
        // Everything together, in a fixed order.
        let found = all(&entries, &[], &roomy, &[], &projects, CLOCK);
        assert_eq!(found.len(), 1);
    }
}
