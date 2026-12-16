//! What a chat is doing, as one of five states.
//!
//! One function, [`of`], gives a chat its state from a few facts. The rail,
//! the dashboard and the `kd` tools all ask it, so they never disagree.
//! Nothing here touches the window or a process.

use super::transcript::{Item, Status, Transcript};

/// A chat's state. The order is the priority: the first is the most urgent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    /// A permission request waits, or the agent asked a question and stopped.
    NeedsInput,
    /// The last turn failed or reached a limit.
    Blocked,
    /// A turn ended and the person has not looked at the chat since.
    Ready,
    /// A turn is running.
    Running,
    /// Nothing to report.
    Idle,
}

/// What [`of`] needs to know about a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Facts {
    /// A permission request waits on the person.
    pub permit_waiting: bool,
    pub running: bool,
    /// The last turn ended in an error.
    pub failed: bool,
    /// The last turn ended on a question from the agent.
    pub asked: bool,
    /// A turn ended, or a note arrived, while the person looked elsewhere.
    pub unread: bool,
}

/// The one state of a chat. A waiting permission request comes first: it
/// exists only while a turn runs, and the turn cannot go on without it.
pub fn of(facts: Facts) -> State {
    match facts {
        Facts {
            permit_waiting: true,
            ..
        } => State::NeedsInput,
        Facts { running: true, .. } => State::Running,
        Facts { failed: true, .. } => State::Blocked,
        Facts { asked: true, .. } => State::NeedsInput,
        Facts { unread: true, .. } => State::Ready,
        _ => State::Idle,
    }
}

impl State {
    /// Every state, most urgent first.
    pub const ALL: [State; 5] = [
        State::NeedsInput,
        State::Blocked,
        State::Ready,
        State::Running,
        State::Idle,
    ];

    /// The words the person reads.
    pub fn label(self) -> &'static str {
        match self {
            State::NeedsInput => "Needs you",
            State::Blocked => "Blocked",
            State::Ready => "Ready",
            State::Running => "Running",
            State::Idle => "Idle",
        }
    }

    /// The word a `kd` tool answers with.
    pub fn word(self) -> &'static str {
        match self {
            State::NeedsInput => "needs_input",
            State::Blocked => "blocked",
            State::Ready => "ready",
            State::Running => "running",
            State::Idle => "idle",
        }
    }
}

/// The most urgent of several states. `Idle` when there are none.
pub fn most_urgent(states: impl IntoIterator<Item = State>) -> State {
    states.into_iter().min().unwrap_or(State::Idle)
}

/// The agent's last message of the last turn, when the turn ended cleanly
/// and was not stopped.
fn closing(transcript: &Transcript) -> Option<&str> {
    if transcript.status != Status::Idle {
        return None;
    }
    for item in transcript.items.iter().rev() {
        match item {
            Item::User { .. } | Item::Assistant { stopped: true, .. } => return None,
            Item::Assistant { text, .. } if !text.trim().is_empty() => return Some(text.trim()),
            _ => {}
        }
    }
    None
}

/// Whether the last turn ended on a question: the agent's last message
/// closes with a question mark. This is a guess from the text. An agent
/// that asks without one is missed, and one that ends on a rhetorical
/// question counts.
pub fn asked(transcript: &Transcript) -> bool {
    closing(transcript).is_some_and(|text| text.ends_with('?') || text.ends_with('？'))
}

/// The last line of the agent's last message, on one line and at most
/// `limit` characters. None when the agent has said nothing.
pub fn last_line(transcript: &Transcript, limit: usize) -> Option<String> {
    let said = transcript.items.iter().rev().find_map(|item| match item {
        Item::Assistant { text, .. } if !text.trim().is_empty() => Some(text.as_str()),
        _ => None,
    })?;
    let line = said.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= limit {
        return Some(line);
    }
    let cut: String = line.chars().take(limit.saturating_sub(1)).collect();
    Some(format!("{}…", cut.trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::event::AgentEvent;

    fn turn(reply: &str) -> Transcript {
        let mut transcript = Transcript::default();
        transcript.send(String::from("Tidy the import"));
        transcript.apply(AgentEvent::Text(reply.to_string()));
        transcript.exit(Some(0), "");
        transcript
    }

    #[test]
    fn every_chat_has_exactly_one_state_and_the_urgent_fact_wins() {
        let none = Facts::default();
        assert_eq!(of(none), State::Idle);
        let unread = Facts {
            unread: true,
            ..none
        };
        assert_eq!(of(unread), State::Ready);
        let asked = Facts {
            asked: true,
            ..unread
        };
        assert_eq!(of(asked), State::NeedsInput);
        let failed = Facts {
            failed: true,
            ..asked
        };
        assert_eq!(of(failed), State::Blocked);
        // A new turn hides what the last one left.
        let running = Facts {
            running: true,
            ..failed
        };
        assert_eq!(of(running), State::Running);
        let waiting = Facts {
            permit_waiting: true,
            ..running
        };
        assert_eq!(of(waiting), State::NeedsInput);
    }

    #[test]
    fn the_priority_is_needs_input_blocked_ready_running_idle() {
        let mut shuffled = [
            State::Running,
            State::Idle,
            State::Ready,
            State::NeedsInput,
            State::Blocked,
        ];
        shuffled.sort();
        assert_eq!(shuffled, State::ALL);
        assert_eq!(most_urgent([State::Running, State::Ready]), State::Ready);
        assert_eq!(most_urgent([State::Blocked, State::Ready]), State::Blocked);
        assert_eq!(most_urgent([State::Idle, State::Running]), State::Running);
        assert_eq!(most_urgent([]), State::Idle);
        let words: Vec<_> = State::ALL.iter().map(|state| state.word()).collect();
        assert_eq!(
            words,
            ["needs_input", "blocked", "ready", "running", "idle"]
        );
    }

    #[test]
    fn a_turn_that_ends_on_a_question_asked_and_others_did_not() {
        assert!(asked(&turn("Two ways to do it.\n\nWhich do you want?")));
        assert!(!asked(&turn("Done. Is it right? Yes: the tests pass.")));
        // Still running, failed, or stopped by the person: not a question.
        let mut running = Transcript::default();
        running.send(String::from("go"));
        running.apply(AgentEvent::Text(String::from("Shall I?")));
        assert!(!asked(&running));
        let mut failed = turn("Shall I?");
        failed.apply(AgentEvent::Error(String::from("usage limit reached")));
        assert!(!asked(&failed));
        let mut stopped = running.clone();
        stopped.stop();
        assert!(!asked(&stopped));
        // The person has answered: the question is behind them.
        let mut answered = turn("Shall I?");
        answered.items.push(Item::User {
            text: String::from("yes"),
        });
        answered.status = Status::Idle;
        assert!(!asked(&answered));
        assert!(!asked(&Transcript::default()));
    }

    #[test]
    fn the_last_line_is_one_clipped_line_of_the_last_reply() {
        let transcript = turn("# Plan\n\nFirst the parser.\nThen   the   tests.\n\n");
        assert_eq!(
            last_line(&transcript, 80).as_deref(),
            Some("Then the tests.")
        );
        assert_eq!(last_line(&transcript, 9).as_deref(), Some("Then the…"));
        assert_eq!(last_line(&Transcript::default(), 80), None);
    }
}
