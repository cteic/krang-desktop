//! Lays a queue out in a window of time, such as 23:00 to 07:00, one agent
//! at a time.
//!
//! This is a plan from estimates, and it claims little. A provider's limit
//! is in a unit its CLI does not fully state, so nothing here turns tokens
//! or hours into a share of a limit. A placement rests only on: the size
//! planned for the item, the order of the queue, a reset time a CLI
//! printed, a turn that was refused, and the person's own cap on hours.
//! An agent whose CLI prints no allowance is not placed unless the person
//! set a cap for it.

use crate::chat::Agent;

/// What is known of an agent's allowance when the window starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allowance {
    /// Its model runs on this Mac. There is no allowance to spend.
    Local,
    /// A CLI printed a reading and it does not refuse work. `near` is
    /// the reading being close to a limit.
    Room { near: bool },
    /// At a limit, and the CLI printed when the limit resets.
    OutUntil(u64),
    /// At a limit or refused a turn, and no reset time was printed.
    Out,
    /// No CLI printed anything.
    Unknown,
}

/// A span of time, in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start: u64,
    pub end: u64,
}

/// One queued item, as the layout needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    pub agent: Agent,
    /// The planned size in minutes of agent time, when there is one.
    pub minutes: Option<u64>,
    /// False for an item that is started already or no longer runnable.
    pub waiting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub start: u64,
    pub end: u64,
    /// The printed reset the agent waits for before this item.
    pub after_reset: Option<u64>,
    /// The agent's last reading was close to a limit.
    pub near: bool,
    /// Placed on the person's cap alone: the CLI prints no allowance.
    pub on_cap_alone: bool,
    /// An earlier item of this agent has no size, so this starts later
    /// than shown by an unknown amount.
    pub after_unsized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unplaced {
    /// Started already, or no longer runnable.
    NotWaiting,
    NoSize,
    AllowanceUnknown,
    OutNoReset,
    /// The printed reset is at or after the end of the window.
    ResetAfterWindow(u64),
    /// Its turn comes at or after the end of the window.
    AfterWindow,
    /// It would take the agent past the person's cap of this many hours.
    OverCap(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    Fits(Slot),
    /// It starts inside the window and ends after it.
    RunsPast(Slot),
    Unplaced(Unplaced),
}

/// The person's own limits on a window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rules {
    /// The most hours an agent may be planned for in one window.
    pub cap_hours: Vec<(Agent, f64)>,
    /// How many items one agent may run at once. Zero counts as one.
    pub at_once: usize,
}

impl Rules {
    pub fn cap(&self, agent: Agent) -> Option<f64> {
        let found = self.cap_hours.iter().find(|(known, _)| *known == agent);
        found.map(|(_, hours)| *hours)
    }
}

/// One agent's lanes while its items are laid out in order.
struct Lanes {
    free: Vec<u64>,
    after_reset: Option<u64>,
    used_minutes: u64,
    /// Why no later item of this agent can be placed, once one could not.
    stopped: Option<Unplaced>,
    unsized_before: bool,
}

/// Where each item falls, in the order given. Items of one agent run one
/// after another, or `rules.at_once` side by side.
pub fn lay_out(
    asks: &[Ask],
    allowance: impl Fn(Agent) -> Allowance,
    window: Window,
    rules: &Rules,
) -> Vec<Placement> {
    let mut lanes: Vec<(Agent, Lanes)> = Vec::new();
    let mut placed = Vec::new();
    for ask in asks {
        if !ask.waiting {
            placed.push(Placement::Unplaced(Unplaced::NotWaiting));
            continue;
        }
        let known = allowance(ask.agent);
        let cap = rules.cap(ask.agent);
        if !lanes.iter().any(|(agent, _)| *agent == ask.agent) {
            let (from, after_reset, stopped) = match known {
                Allowance::OutUntil(reset) if reset >= window.end => {
                    (window.start, None, Some(Unplaced::ResetAfterWindow(reset)))
                }
                Allowance::OutUntil(reset) if reset > window.start => (reset, Some(reset), None),
                Allowance::Out => (window.start, None, Some(Unplaced::OutNoReset)),
                Allowance::Unknown if cap.is_none() => {
                    (window.start, None, Some(Unplaced::AllowanceUnknown))
                }
                _ => (window.start, None, None),
            };
            let lane = Lanes {
                free: vec![from; rules.at_once.max(1)],
                after_reset,
                used_minutes: 0,
                stopped,
                unsized_before: false,
            };
            lanes.push((ask.agent, lane));
        }
        let Some((_, lane)) = lanes.iter_mut().find(|(agent, _)| *agent == ask.agent) else {
            continue;
        };
        if let Some(why) = lane.stopped {
            placed.push(Placement::Unplaced(why));
            continue;
        }
        let Some(minutes) = ask.minutes else {
            lane.unsized_before = true;
            placed.push(Placement::Unplaced(Unplaced::NoSize));
            continue;
        };
        if let Some(cap) = cap.filter(|cap| (lane.used_minutes + minutes) as f64 > cap * 60.0) {
            // The queue runs in order, so what follows waits as well.
            lane.stopped = Some(Unplaced::OverCap(cap));
            placed.push(Placement::Unplaced(Unplaced::OverCap(cap)));
            continue;
        }
        let at = (0..lane.free.len())
            .min_by_key(|at| lane.free[*at])
            .unwrap_or_default();
        let start = lane.free[at];
        if start >= window.end {
            lane.stopped = Some(Unplaced::AfterWindow);
            placed.push(Placement::Unplaced(Unplaced::AfterWindow));
            continue;
        }
        let slot = Slot {
            start,
            end: start + minutes * 60,
            after_reset: lane.after_reset.filter(|reset| *reset == start),
            near: known == Allowance::Room { near: true },
            on_cap_alone: known == Allowance::Unknown,
            after_unsized: lane.unsized_before,
        };
        lane.free[at] = slot.end;
        lane.used_minutes += minutes;
        placed.push(if slot.end > window.end {
            Placement::RunsPast(slot)
        } else {
            Placement::Fits(slot)
        });
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3600;
    /// 23:00 on some day, and 07:00 the next morning.
    const NIGHT: Window = Window {
        start: 100 * HOUR,
        end: 108 * HOUR,
    };

    fn ask(agent: Agent, minutes: u64) -> Ask {
        Ask {
            agent,
            minutes: Some(minutes),
            waiting: true,
        }
    }

    fn room(_: Agent) -> Allowance {
        Allowance::Room { near: false }
    }

    fn slot(placement: &Placement) -> Slot {
        match placement {
            Placement::Fits(slot) | Placement::RunsPast(slot) => *slot,
            Placement::Unplaced(why) => unreachable!("not placed: {why:?}"),
        }
    }

    #[test]
    fn items_of_one_agent_follow_each_other_and_agents_run_side_by_side() {
        let asks = [
            ask(Agent::Claude, 180),
            ask(Agent::Qwen, 60),
            ask(Agent::Claude, 240),
            ask(Agent::Claude, 120),
        ];
        let placed = lay_out(&asks, room, NIGHT, &Rules::default());
        let spans: Vec<(u64, u64)> = placed
            .iter()
            .map(|placement| (slot(placement).start / HOUR, slot(placement).end / HOUR))
            .collect();
        assert_eq!(spans, [(100, 103), (100, 101), (103, 107), (107, 109)]);
        assert!(matches!(placed[2], Placement::Fits(_)));
        // The last starts inside the window and ends an hour after it.
        assert!(matches!(placed[3], Placement::RunsPast(_)));
    }

    #[test]
    fn an_item_whose_turn_comes_after_the_window_is_not_placed_nor_what_follows() {
        let asks = [
            ask(Agent::Claude, 480),
            ask(Agent::Claude, 30),
            ask(Agent::Claude, 10),
        ];
        let placed = lay_out(&asks, room, NIGHT, &Rules::default());
        assert!(matches!(placed[0], Placement::Fits(_)));
        assert_eq!(placed[1], Placement::Unplaced(Unplaced::AfterWindow));
        assert_eq!(placed[2], Placement::Unplaced(Unplaced::AfterWindow));
    }

    #[test]
    fn an_agent_at_a_limit_starts_after_the_printed_reset_or_is_not_placed() {
        let asks = [ask(Agent::Claude, 60), ask(Agent::Claude, 60)];
        let reset = 102 * HOUR;
        let placed = lay_out(
            &asks,
            |_| Allowance::OutUntil(reset),
            NIGHT,
            &Rules::default(),
        );
        let (first, second) = (slot(&placed[0]), slot(&placed[1]));
        assert_eq!((first.start, first.after_reset), (reset, Some(reset)));
        // Only the item that waits for the reset says so.
        assert_eq!((second.start, second.after_reset), (103 * HOUR, None));
        // A reset before the window is no wait at all.
        let early = lay_out(
            &asks,
            |_| Allowance::OutUntil(99 * HOUR),
            NIGHT,
            &Rules::default(),
        );
        assert_eq!(
            (slot(&early[0]).start, slot(&early[0]).after_reset),
            (NIGHT.start, None)
        );
        let late = lay_out(
            &asks,
            |_| Allowance::OutUntil(NIGHT.end),
            NIGHT,
            &Rules::default(),
        );
        assert_eq!(
            late[0],
            Placement::Unplaced(Unplaced::ResetAfterWindow(NIGHT.end))
        );
        // Refused, with no reset printed: nothing to plan on.
        let refused = lay_out(&asks, |_| Allowance::Out, NIGHT, &Rules::default());
        assert_eq!(refused, [Placement::Unplaced(Unplaced::OutNoReset); 2]);
    }

    #[test]
    fn an_agent_that_prints_no_allowance_is_placed_only_on_the_persons_cap() {
        let asks = [ask(Agent::Codex, 60), ask(Agent::Local, 60)];
        let known = |agent: Agent| match agent {
            Agent::Local => Allowance::Local,
            _ => Allowance::Unknown,
        };
        let placed = lay_out(&asks, known, NIGHT, &Rules::default());
        assert_eq!(placed[0], Placement::Unplaced(Unplaced::AllowanceUnknown));
        assert!(matches!(placed[1], Placement::Fits(slot) if !slot.on_cap_alone));
        let capped = Rules {
            cap_hours: vec![(Agent::Codex, 4.0)],
            at_once: 1,
        };
        let placed = lay_out(&asks, known, NIGHT, &capped);
        assert!(matches!(placed[0], Placement::Fits(slot) if slot.on_cap_alone));
    }

    #[test]
    fn the_persons_cap_stops_an_agent_and_everything_after_it_in_the_queue() {
        let asks = [
            ask(Agent::Claude, 120),
            ask(Agent::Claude, 90),
            ask(Agent::Claude, 30),
            ask(Agent::Qwen, 300),
        ];
        let rules = Rules {
            cap_hours: vec![(Agent::Claude, 3.0)],
            at_once: 1,
        };
        let placed = lay_out(&asks, room, NIGHT, &rules);
        assert!(matches!(placed[0], Placement::Fits(_)));
        assert_eq!(placed[1], Placement::Unplaced(Unplaced::OverCap(3.0)));
        // It would fit under the cap, but the queue runs in order.
        assert_eq!(placed[2], Placement::Unplaced(Unplaced::OverCap(3.0)));
        assert!(matches!(placed[3], Placement::Fits(_)));
        assert_eq!(rules.cap(Agent::Qwen), None);
    }

    #[test]
    fn an_item_with_no_size_is_not_placed_and_marks_what_follows() {
        let mut asks = [
            ask(Agent::Claude, 60),
            ask(Agent::Claude, 60),
            ask(Agent::Claude, 60),
        ];
        asks[1].minutes = None;
        asks[0].waiting = false;
        let near = |_| Allowance::Room { near: true };
        let placed = lay_out(&asks, near, NIGHT, &Rules::default());
        assert_eq!(placed[0], Placement::Unplaced(Unplaced::NotWaiting));
        assert_eq!(placed[1], Placement::Unplaced(Unplaced::NoSize));
        let last = slot(&placed[2]);
        // A started item takes no room, and the reading was near a limit.
        assert_eq!(
            (last.start, last.after_unsized, last.near),
            (NIGHT.start, true, true)
        );
    }

    #[test]
    fn two_at_once_fills_the_lane_that_frees_first() {
        let asks = [
            ask(Agent::Claude, 120),
            ask(Agent::Claude, 60),
            ask(Agent::Claude, 60),
        ];
        let rules = Rules {
            cap_hours: Vec::new(),
            at_once: 2,
        };
        let placed = lay_out(&asks, room, NIGHT, &rules);
        let starts: Vec<u64> = placed.iter().map(|p| slot(p).start / HOUR).collect();
        assert_eq!(starts, [100, 100, 101]);
    }
}
