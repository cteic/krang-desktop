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

/// What an agent's standing says for a layout. A limit or a refused turn
/// with no printed reset is `Out`: there is nothing to wait for.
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

/// Where an item falls, in words. `clock` writes a moment as the time on
/// the wall, such as 23:00. Empty for an item that is not waiting.
pub fn placement_words(
    placement: &Placement,
    agent: Agent,
    clock: impl Fn(u64) -> String,
) -> String {
    let span = |slot: &fit::Slot| format!("{} to {}", clock(slot.start), clock(slot.end));
    let notes = |slot: &fit::Slot| {
        let mut notes = String::new();
        if slot.near {
            notes.push_str(" Its last reading was near a limit.");
        }
        if slot.on_cap_alone {
            notes.push_str(&format!(
                " Placed on your cap alone: {} prints no allowance.",
                agent.label()
            ));
        }
        if slot.after_unsized {
            notes.push_str(" An earlier item has no size, so it starts later than this.");
        }
        notes
    };
    let lead = |slot: &fit::Slot| match slot.after_reset {
        Some(reset) => format!("Starts after the reset printed for {}: ", clock(reset)),
        None => String::new(),
    };
    match placement {
        Placement::Fits(slot) => format!(
            "{}{}, fits in this window.{}",
            lead(slot),
            span(slot),
            notes(slot)
        ),
        Placement::RunsPast(slot) => format!(
            "{}{}, would run past the window end.{}",
            lead(slot),
            span(slot),
            notes(slot)
        ),
        Placement::Unplaced(why) => match why {
            Unplaced::NotWaiting => String::new(),
            Unplaced::NoSize => String::from("Cannot be placed: it has no size to plan with."),
            Unplaced::AllowanceUnknown => {
                let said = match agent {
                    Agent::Claude | Agent::Antigravity => "No reading of it is kept yet.",
                    _ => "Its CLI prints none.",
                };
                format!("Cannot be placed: this agent's allowance is not known. {said}")
            }
            Unplaced::OutNoReset => String::from(
                "Cannot be placed: the agent is at a usage limit and no reset time was printed.",
            ),
            Unplaced::ResetAfterWindow(reset) => format!(
                "Cannot be placed: the agent is at a limit that resets at {}, after the window ends.",
                clock(*reset)
            ),
            Unplaced::AfterWindow => {
                String::from("Not in this window: its turn comes after the window ends.")
            }
            Unplaced::OverCap(hours) => format!(
                "Not in this window: it would pass your cap of {} for {}.",
                estimate::size(*hours, Unit::Hours),
                agent.label()
            ),
        },
    }
}

/// What one agent is asked for by the items that still wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Total {
    pub agent: Agent,
    pub items: usize,
    /// Minutes planned, over the items that have a size.
    pub minutes: u64,
    pub no_size: usize,
    pub tokens: u64,
    pub no_tokens: usize,
    /// Items that start inside the window.
    pub placed: usize,
}

/// Totals per agent, in the order the agents first appear in the queue.
pub fn totals(rows: &[Row]) -> Vec<Total> {
    let mut totals: Vec<Total> = Vec::new();
    for row in rows.iter().filter(|row| row.state == State::Runnable) {
        let agent = row.item.agent;
        if !totals.iter().any(|total| total.agent == agent) {
            totals.push(Total {
                agent,
                items: 0,
                minutes: 0,
                no_size: 0,
                tokens: 0,
                no_tokens: 0,
                placed: 0,
            });
        }
        let Some(total) = totals.iter_mut().find(|total| total.agent == agent) else {
            continue;
        };
        total.items += 1;
        match row.minutes() {
            Some(minutes) => total.minutes += minutes,
            None => total.no_size += 1,
        }
        match row.tokens.planned() {
            Some(tokens) => total.tokens += tokens.round() as u64,
            None => total.no_tokens += 1,
        }
        let placed = matches!(row.placement, Placement::Fits(_) | Placement::RunsPast(_));
        total.placed += usize::from(placed);
    }
    totals
}

fn items(count: usize) -> String {
    match count {
        1 => String::from("1 item"),
        count => format!("{count} items"),
    }
}

impl Total {
    /// "3 items · about 7 h 20 min planned · about 900k tokens · 2 start
    /// in this window". A figure no item has is left out, and the items
    /// without one are counted.
    pub fn words(&self) -> String {
        let mut said = vec![items(self.items)];
        if self.items > self.no_size {
            let hours = self.minutes as f64 / 60.0;
            said.push(format!("{} planned", estimate::about(hours, Unit::Hours)));
        }
        if self.no_size > 0 {
            said.push(format!("{} with no size", items(self.no_size)));
        }
        if self.items > self.no_tokens {
            said.push(estimate::about(self.tokens as f64, Unit::Tokens));
        }
        if self.no_tokens > 0 {
            said.push(format!("{} with no token figure", items(self.no_tokens)));
        }
        let start = if self.placed == 1 { "starts" } else { "start" };
        said.push(format!("{} {start} in this window", self.placed));
        said.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::spend::history::tests_support::{reading, weekly};
    use crate::work::estimate::fixtures::{finished, open};

    const HOUR: u64 = 3600;
    const NIGHT: Window = Window {
        start: 23 * HOUR,
        end: 31 * HOUR,
    };
    const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Qwen];

    fn clock(moment: u64) -> String {
        format!("{:02}:{:02}", moment / HOUR % 24, moment % HOUR / 60)
    }

    /// Three approved issues: two with a two hour estimate and one with
    /// none and a label nobody shares.
    fn issues() -> Vec<Issue> {
        let mut issues = vec![
            open("NEW-1", "import", Some(2.0)),
            open("NEW-2", "import", Some(2.0)),
            open("NEW-3", "ui", None),
        ];
        for issue in &mut issues {
            issue.approved = true;
            issue.sensitive = false;
        }
        issues
    }

    fn queue(items: &[(&str, Agent)]) -> Queue {
        let items = items.iter().map(|(issue, agent)| Item {
            issue: issue.to_string(),
            agent: *agent,
            note: None,
            started: None,
        });
        Queue {
            items: items.collect(),
        }
    }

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
        // A turn refused since that reading keeps its reset. One refused
        // after a reading that showed room has none.
        let hit = [Hit {
            at: NOW - 30,
            agent: Agent::Antigravity,
        }];
        assert_eq!(of(Agent::Antigravity, &out, &hit, false), until);
        let roomy = read(0.8);
        assert_eq!(of(Agent::Antigravity, &roomy, &hit, false), Allowance::Out);
    }

    #[test]
    fn rows_carry_the_size_and_the_place_of_each_item_in_queue_order() {
        let (open, finished) = (issues(), finished());
        let queue = queue(&[
            ("NEW-1", Agent::Claude),
            ("NEW-3", Agent::Claude),
            ("NEW-2", Agent::Claude),
            ("NEW-2", Agent::Codex),
            ("GONE-1", Agent::Claude),
        ]);
        let room = Allowance::Room { near: false };
        let facts = Facts {
            open: &open,
            finished: &finished,
            available: &AGENTS,
            local: &[Agent::Qwen],
            allowances: &[(Agent::Claude, room)],
            window: NIGHT,
            rules: &Rules::default(),
        };
        let rows = rows(&queue, &facts);
        // Two hours at a median of 1.75 times: three and a half hours.
        assert_eq!(rows[0].minutes(), Some(210));
        let words = |at: usize| placement_words(&rows[at].placement, rows[at].item.agent, clock);
        assert_eq!(words(0), "23:00 to 02:30, fits in this window.");
        assert_eq!(words(1), "Cannot be placed: it has no size to plan with.");
        assert_eq!(
            words(2),
            "02:30 to 06:00, fits in this window. An earlier item has no size, so it starts later than this."
        );
        // Codex has two finished issues: the estimate stands unscaled.
        assert_eq!(rows[3].minutes(), Some(120));
        assert_eq!(
            words(3),
            "Cannot be placed: this agent's allowance is not known. Its CLI prints none."
        );
        assert_eq!(rows[4].state, State::Gone(queue::Why::Closed));
        assert!(rows[4].issue.is_none());
        assert_eq!(words(4), "");
        let totals = totals(&rows);
        assert_eq!(totals.len(), 2);
        assert_eq!(
            totals[0].words(),
            "3 items · about 7 h planned · 1 item with no size · about 420k tokens · 1 item with no token figure · 2 start in this window"
        );
        assert_eq!(
            totals[1].words(),
            "1 item · about 2 h planned · about 210k tokens · 0 start in this window"
        );
    }

    #[test]
    fn each_placement_says_what_it_rests_on() {
        let slot = fit::Slot {
            start: 25 * HOUR,
            end: 32 * HOUR + 1800,
            after_reset: Some(25 * HOUR),
            near: true,
            on_cap_alone: false,
            after_unsized: false,
        };
        let words = |placement| placement_words(&placement, Agent::Codex, clock);
        assert_eq!(
            words(Placement::RunsPast(slot)),
            "Starts after the reset printed for 01:00: 01:00 to 08:30, would run past the window end. Its last reading was near a limit."
        );
        let capped = fit::Slot {
            after_reset: None,
            near: false,
            on_cap_alone: true,
            ..slot
        };
        assert_eq!(
            words(Placement::Fits(capped)),
            "01:00 to 08:30, fits in this window. Placed on your cap alone: Codex prints no allowance."
        );
        let unplaced = [
            (
                Unplaced::OutNoReset,
                "Cannot be placed: the agent is at a usage limit and no reset time was printed.",
            ),
            (
                Unplaced::ResetAfterWindow(33 * HOUR),
                "Cannot be placed: the agent is at a limit that resets at 09:00, after the window ends.",
            ),
            (
                Unplaced::AfterWindow,
                "Not in this window: its turn comes after the window ends.",
            ),
            (
                Unplaced::OverCap(3.0),
                "Not in this window: it would pass your cap of 3 h for Codex.",
            ),
        ];
        for (why, said) in unplaced {
            assert_eq!(words(Placement::Unplaced(why)), said);
        }
        let unknown = Placement::Unplaced(Unplaced::AllowanceUnknown);
        assert_eq!(
            placement_words(&unknown, Agent::Claude, clock),
            "Cannot be placed: this agent's allowance is not known. No reading of it is kept yet."
        );
    }
}
