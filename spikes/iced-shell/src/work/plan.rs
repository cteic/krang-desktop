//! The planner's rows: each queued item with what it is now, the size to
//! plan it at and where it falls in the window. The work pane draws these
//! and works nothing out itself.

use super::Issue;
use super::estimate::{self, Suggestion, Unit};
use super::fit::{self, Allowance, Ask, Placement, Rules, Unplaced, Window};
use super::queue::{self, Item, Queue, State};
use crate::chat::Agent;
use crate::shell::spend::history::{Hit, Reading};
use crate::shell::spend::standing::{self, Level};

/// What an agent's standing says for a layout. A limit with no printed
/// reset, or a refused turn, is `Out`: there is nothing to wait for.
pub fn allowance(
    agent: Agent,
    readings: &[Reading],
    hits: &[Hit],
    now: u64,
    local: bool,
) -> Allowance {
    match standing::of(agent, readings, hits, now, local).level {
        Level::Clear if local => Allowance::Local,
        Level::Clear => Allowance::Room { near: false },
        Level::Near => Allowance::Room { near: true },
        Level::Unknown => Allowance::Unknown,
        Level::Out => match standing::out_until(agent, readings, hits, now) {
            Some(reset) => Allowance::OutUntil(reset),
            None => Allowance::Out,
        },
    }
}

/// Everything a plan is made from, read before the pane draws.
pub struct Facts<'a> {
    /// The tracker's open issues, and the finished ones for history.
    pub open: &'a [Issue],
    pub finished: &'a [Issue],
    /// The agents installed, and those whose model runs on this Mac.
    pub available: &'a [Agent],
    pub local: &'a [Agent],
    pub allowances: &'a [(Agent, Allowance)],
    pub window: Window,
    pub rules: &'a Rules,
}

impl Facts<'_> {
    pub fn runs_here(&self, agent: Agent) -> bool {
        self.local.contains(&agent)
    }

    fn allowance(&self, agent: Agent) -> Allowance {
        let known = self.allowances.iter().find(|(known, _)| *known == agent);
        known.map_or(Allowance::Unknown, |(_, allowance)| *allowance)
    }
}

pub struct Row<'a> {
    pub item: &'a Item,
    /// None when the tracker no longer lists the issue as open.
    pub issue: Option<&'a Issue>,
    pub state: State,
    pub hours: Suggestion,
    pub tokens: Suggestion,
    pub placement: Placement,
}

impl Row<'_> {
    /// The planned agent time in whole minutes, when there is a size.
    pub fn minutes(&self) -> Option<u64> {
        let hours = self.hours.planned()?;
        Some((hours * 60.0).round() as u64)
    }
}

/// The queue as rows, in its order.
pub fn rows<'a>(queue: &'a Queue, facts: &Facts<'a>) -> Vec<Row<'a>> {
    let mut rows: Vec<Row> = Vec::new();
    for item in &queue.items {
        let issue = facts.open.iter().find(|issue| issue.id == item.issue);
        let size = |unit| match issue {
            Some(issue) => estimate::suggest(issue, facts.finished, item.agent.actor(), unit),
            None => Suggestion::Nothing,
        };
        let runs_here = |agent| facts.runs_here(agent);
        rows.push(Row {
            item,
            issue,
            state: queue::state(item, facts.open, facts.available, runs_here),
            hours: size(Unit::Hours),
            tokens: size(Unit::Tokens),
            placement: Placement::Unplaced(Unplaced::NotWaiting),
        });
    }
    let asks: Vec<Ask> = rows
        .iter()
        .map(|row| Ask {
            agent: row.item.agent,
            minutes: row.minutes(),
            waiting: row.state == State::Runnable,
        })
        .collect();
    let allowance = |agent| facts.allowance(agent);
    let placed = fit::lay_out(&asks, allowance, facts.window, facts.rules);
    for (row, placement) in rows.iter_mut().zip(placed) {
        row.placement = placement;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::spend::history::tests_support::{reading, weekly};

    #[test]
    fn a_standing_becomes_an_allowance_and_only_a_printed_reset_is_waited_for() {
        const NOW: u64 = 1_800_000_000;
        let of = |agent, readings: &[Reading], hits: &[Hit], local| {
            allowance(agent, readings, hits, NOW, local)
        };
        assert_eq!(of(Agent::Qwen, &[], &[], true), Allowance::Local);
        assert_eq!(of(Agent::Codex, &[], &[], false), Allowance::Unknown);
        let read = |left| [reading(Agent::Antigravity, NOW - 60, weekly(left, None))];
        let room = Allowance::Room { near: false };
        assert_eq!(of(Agent::Antigravity, &read(0.8), &[], false), room);
        let near = Allowance::Room { near: true };
        assert_eq!(of(Agent::Antigravity, &read(0.1), &[], false), near);
        // Out, and the CLI printed no reset: nothing to wait for.
        assert_eq!(
            of(Agent::Antigravity, &read(0.0), &[], false),
            Allowance::Out
        );
        let mut out = weekly(0.0, None);
        out.resets_at = Some(NOW as i64 + 7200);
        let out = [reading(Agent::Antigravity, NOW - 60, out)];
        let until = Allowance::OutUntil(NOW + 7200);
        assert_eq!(of(Agent::Antigravity, &out, &[], false), until);
        // A turn refused since that reading: the reset no longer counts.
        let hit = [Hit {
            at: NOW - 30,
            agent: Agent::Antigravity,
        }];
        assert_eq!(of(Agent::Antigravity, &out, &hit, false), Allowance::Out);
    }
}
