//! The subscriptions the person typed into `settings.toml`, and what the
//! ledger says about each one's current period.
//!
//! ```toml
//! [subscriptions.claude]
//! plan = "Max"
//! monthly = 100.0
//! currency = "USD"
//! renews_day = 12
//! ```
//!
//! Every key is optional. The app never looks a price up and never guesses
//! one: a figure that needs the price is empty until the person types it.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Clock, DAY, date, day_of};
use crate::chat::Agent;
use crate::shell::ledger::Entry;

/// One `[subscriptions.<agent>]` table, as typed.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Plan {
    pub plan: Option<String>,
    /// The price for a month, in `currency`.
    pub monthly: Option<f64>,
    pub currency: Option<String>,
    /// The day of the month the plan renews on, from 1 to 31.
    pub renews_day: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
struct Settings {
    #[serde(default)]
    subscriptions: BTreeMap<String, Plan>,
}

/// The subscriptions `settings.toml` names. A name that is no agent, a
/// price below zero or a day outside 1 to 31 is an error, so a typo is not
/// silently ignored.
pub fn configured(text: &str) -> Result<Vec<(Agent, Plan)>, String> {
    let settings: Settings =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    let mut plans = Vec::new();
    for (name, plan) in settings.subscriptions {
        let agent = Agent::from_name(&name).ok_or_else(|| {
            let known: Vec<&str> = Agent::ALL.iter().map(|agent| agent.name()).collect();
            format!(
                "[subscriptions] has {name}, which is not one of {}",
                known.join(", ")
            )
        })?;
        if plan
            .monthly
            .is_some_and(|price| price < 0.0 || price.is_nan())
        {
            return Err(format!("[subscriptions.{name}] monthly is below zero"));
        }
        if plan.renews_day.is_some_and(|day| !(1..=31).contains(&day)) {
            return Err(format!("[subscriptions.{name}] renews_day is not 1 to 31"));
        }
        plans.push((agent, plan));
    }
    plans.sort_by_key(|(agent, _)| Agent::ALL.iter().position(|known| known == agent));
    Ok(plans)
}

/// The subscriptions in the person's own settings file, or why the file
/// was not used. A missing file is no subscriptions.
pub fn load() -> Result<Vec<(Agent, Plan)>, String> {
    let file =
        crate::shell::store::state_dir().map(|dir| dir.join(crate::chat::harness::SETTINGS_FILE));
    match file.and_then(|file| std::fs::read_to_string(file).ok()) {
        Some(text) => configured(&text),
        None => Ok(Vec::new()),
    }
}

/// An amount in the currency the person typed. Dollars, euro and pounds get
/// their sign, anything else its code, and no currency gets no unit.
pub fn money(amount: f64, currency: Option<&str>) -> String {
    match currency.map(str::trim).filter(|code| !code.is_empty()) {
        Some("USD") => format!("${amount:.2}"),
        Some("EUR") => format!("€{amount:.2}"),
        Some("GBP") => format!("£{amount:.2}"),
        Some(code) => format!("{amount:.2} {code}"),
        None => format!("{amount:.2}"),
    }
}

fn month_length(year: i64, month: u32) -> u32 {
    let next = if month == 12 {
        day_of(year + 1, 1, 1)
    } else {
        day_of(year, month + 1, 1)
    };
    (next - day_of(year, month, 1)) as u32
}

/// The local day the current period began on. With a renewal day that is
/// the latest such day up to today, or the month's last day when the month
/// is shorter. With none typed it is 30 days back, and `renewal` is false.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub first_day: i64,
    pub renewal: bool,
}

impl Period {
    pub fn of(plan: Option<&Plan>, clock: Clock) -> Self {
        let today = clock.today();
        let Some(renews) = plan.and_then(|plan| plan.renews_day) else {
            return Self {
                first_day: today - 29,
                renewal: false,
            };
        };
        let (year, month, _) = date(today);
        let on = |year, month| day_of(year, month, renews.min(month_length(year, month)));
        let this_month = on(year, month);
        let first_day = if this_month <= today {
            this_month
        } else if month == 1 {
            on(year - 1, 12)
        } else {
            on(year, month - 1)
        };
        Self {
            first_day,
            renewal: true,
        }
    }

    pub fn contains(self, clock: Clock, at: u64) -> bool {
        (self.first_day..=clock.today()).contains(&clock.day(at))
    }
}

/// What the ledger and the typed plan say about one agent.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub agent: Agent,
    pub plan: Option<Plan>,
    pub period: Period,
    /// Turns in the period, counted from the ledger.
    pub turns: u64,
    pub tokens: u64,
    /// Whole days since the agent's last turn in the ledger. None when the
    /// ledger has no turn of its.
    pub idle_days: Option<u64>,
    /// The typed monthly price divided by the period's turns. Arithmetic on
    /// the person's own figure, and empty without a price or without turns.
    pub per_turn: Option<f64>,
    /// The sum of the costs the CLI printed for the period's turns. This is
    /// the CLI's own figure for what the turns would cost through the API.
    /// It is not money paid for the subscription.
    pub printed_cost: Option<f64>,
    /// How many of the period's turns had a printed cost.
    pub priced: u64,
}

pub fn report(agent: Agent, plan: Option<&Plan>, entries: &[Entry], clock: Clock) -> Report {
    let period = Period::of(plan, clock);
    let own = || entries.iter().filter(|entry| entry.agent == agent);
    let tally = super::Tally::of(own().filter(|entry| period.contains(clock, entry.at)));
    let last = own()
        .map(|entry| entry.at)
        .filter(|at| *at <= clock.now)
        .max();
    let price = plan.and_then(|plan| plan.monthly);
    Report {
        agent,
        plan: plan.cloned(),
        period,
        turns: tally.turns,
        tokens: tally.tokens(),
        idle_days: last.map(|at| (clock.now - at) / DAY),
        // Turn counts stay far below 2^52, where f64 stops being exact.
        per_turn: price
            .filter(|_| tally.turns > 0)
            .map(|price| price / tally.turns as f64),
        printed_cost: tally.cost,
        priced: tally.priced,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{CLOCK, turn};
    use super::*;

    const TYPED: &str = "[agents]\ncodex = \"/opt/codex\"\n\n[subscriptions.claude]\nplan = \"Max\"\nmonthly = 100.0\ncurrency = \"USD\"\nrenews_day = 12\n\n[subscriptions.codex]\nmonthly = 20\n";

    #[test]
    fn typed_subscriptions_are_read_and_a_typo_is_refused() {
        let plans = configured(TYPED).unwrap_or_default();
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].0, Agent::Claude);
        assert_eq!(plans[0].1.plan.as_deref(), Some("Max"));
        assert_eq!(plans[0].1.renews_day, Some(12));
        assert_eq!(plans[1].1.monthly, Some(20.0));
        assert_eq!(plans[1].1.currency, None);
        assert_eq!(configured("[agents]\ncodex = \"/x\"\n"), Ok(Vec::new()));
        let wrong = |text| configured(text).err().unwrap_or_default();
        assert!(wrong("[subscriptions.claud]\nmonthly = 1\n").contains("claud"));
        assert!(wrong("[subscriptions.claude]\nmonthly = -1\n").contains("below zero"));
        assert!(wrong("[subscriptions.claude]\nrenews_day = 32\n").contains("1 to 31"));
        assert!(configured("[subscriptions.claude]\nmonthly = \"x\"\n").is_err());
    }

    #[test]
    fn money_wears_the_typed_currency() {
        assert_eq!(money(100.0, Some("USD")), "$100.00");
        assert_eq!(money(18.5, Some("EUR")), "€18.50");
        assert_eq!(money(20.0, Some("CHF")), "20.00 CHF");
        assert_eq!(money(20.0, None), "20.00");
    }

    #[test]
    fn a_period_starts_on_the_latest_renewal_day() {
        let plan = |day| Plan {
            renews_day: day,
            ..Plan::default()
        };
        let first = |day, clock| date(Period::of(Some(&plan(day)), clock).first_day);
        // Today is 15 December 2026.
        assert_eq!(first(Some(12), CLOCK), (2026, 12, 12));
        assert_eq!(first(Some(15), CLOCK), (2026, 12, 15));
        assert_eq!(first(Some(20), CLOCK), (2026, 11, 20));
        // November has 30 days, so a plan that renews on the 31st began then.
        assert_eq!(first(Some(31), CLOCK), (2026, 11, 30));
        let january = Clock {
            now: day_of(2027, 1, 5) as u64 * DAY,
            offset: 0,
        };
        assert_eq!(first(Some(12), january), (2026, 12, 12));
        let none = Period::of(None, CLOCK);
        assert!(!none.renewal);
        assert_eq!(none.first_day, CLOCK.today() - 29);
        assert!(!Period::of(Some(&plan(None)), CLOCK).renewal);
    }

    #[test]
    fn a_report_counts_the_period_and_divides_only_a_typed_price() {
        let now = CLOCK.now;
        let entries = [
            turn(now - 2 * DAY, Agent::Claude, 1000, 100, Some(0.40)),
            turn(now - DAY, Agent::Claude, 2000, 200, Some(0.10)),
            turn(now - 10 * DAY, Agent::Claude, 9000, 900, Some(5.0)),
            turn(now - 23 * DAY - 60, Agent::Codex, 500, 50, None),
        ];
        let plans = configured(TYPED).unwrap_or_default();
        let claude = report(Agent::Claude, Some(&plans[0].1), &entries, CLOCK);
        assert_eq!(claude.turns, 2);
        assert_eq!(claude.tokens, 3300);
        assert_eq!(claude.idle_days, Some(1));
        assert_eq!(claude.per_turn, Some(50.0));
        assert!((claude.printed_cost.unwrap_or(0.0) - 0.50).abs() < 1e-9);
        assert_eq!(claude.priced, 2);
        // No renewal day: the last 30 days. No turn printed a cost.
        let codex = report(Agent::Codex, Some(&plans[1].1), &entries, CLOCK);
        assert_eq!((codex.turns, codex.idle_days), (1, Some(23)));
        assert_eq!(codex.per_turn, Some(20.0));
        assert_eq!(codex.printed_cost, None);
        // No plan typed: no price to divide. Never used: no idle days.
        let bare = report(Agent::Claude, None, &entries, CLOCK);
        assert_eq!(bare.per_turn, None);
        let unused = report(Agent::Gemini, Some(&plans[1].1), &entries, CLOCK);
        assert_eq!((unused.turns, unused.idle_days), (0, None));
        assert_eq!(unused.per_turn, None);
    }
}
