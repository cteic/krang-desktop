//! Permission requests waiting on the person, for one chat pane.
//!
//! An agent that wants to do something its mode would refuse asks through
//! `kd_permit`. The request waits here until the person answers it in the
//! pane. The rules: only [`Queue::allow_once`] says yes, it answers the one
//! request on show, and every other way out of the queue is a no.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::kd::protocol::Verdict;

/// The most requests one pane holds. A pane asks one at a time, so more
/// than this is a fault, and the extra ones are refused unseen.
pub const MAX_WAITING: usize = 8;

/// How long a request must have been in front of the person before Allow
/// counts. A second click, or one meant for what was there before, lands
/// sooner than anyone can read. Deny always counts.
pub const READ_FIRST: Duration = Duration::from_millis(500);

/// The reasons the agent is given for a no.
pub const SAID_NO: &str = "The person said no.";
pub const STOPPED: &str = "The person stopped the turn before answering.";
pub const ENDED: &str = "The turn ended before the person answered.";
pub const TOO_MANY: &str =
    "Too many requests are waiting on the person, so this one was not shown.";
pub const NO_TURN: &str = "No turn is running in this chat, so nobody was asked.";
pub const TOO_LATE: &str = "The person did not answer in time, so the answer is no.";

/// One tool call an agent wants to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub tool: String,
    pub input: Value,
    /// The agent's id for the tool call. Empty when it gave none.
    pub id: String,
}

/// The input fields a person should read first, most telling first.
const LEAD_KEYS: [&str; 5] = ["command", "file_path", "path", "notebook_path", "url"];

/// Text with nothing hidden in it: every control character but a new line
/// and a tab is written out, and so is every character that reorders or
/// hides text, so what is drawn is what would run.
pub fn visible(text: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        if (c.is_control() && c != '\n' && c != '\t') || hidden(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown
}

impl Ask {
    /// Everything the request holds, as the pane shows it: the command or
    /// path alone first, then every other field under its name. Nothing is
    /// cut or summarised.
    pub fn shown(&self) -> String {
        let Some(fields) = self.input.as_object() else {
            return visible(&self.input.to_string());
        };
        let whole = |value: &Value| match value {
            Value::String(text) => visible(text),
            other => visible(&serde_json::to_string_pretty(other).unwrap_or_default()),
        };
        let lead = LEAD_KEYS.iter().find(|key| fields.contains_key(**key));
        let mut parts: Vec<String> = lead
            .and_then(|key| fields.get(*key))
            .map(whole)
            .into_iter()
            .collect();
        for (key, value) in fields {
            if Some(&key.as_str()) != lead {
                parts.push(format!("{}: {}", visible(key), whole(value)));
            }
        }
        parts.join("\n\n")
    }

    /// One line for the transcript.
    pub fn summary(&self) -> String {
        super::claude::summarise_tool_input(&self.input)
    }
}

/// Where an answer goes. False means it did not arrive, for example
/// because the wait for it had already ended.
pub trait Reply {
    fn send(&self, verdict: &Verdict) -> bool;
}

/// A request that left the queue, and how.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub ask: Ask,
    pub allowed: bool,
}

struct Waiting<R> {
    number: u64,
    ask: Ask,
    /// `ask.shown()`, made once so a frame never builds it.
    shown: String,
    reply: R,
}

/// The requests of one pane, oldest first. The pane shows the first.
pub struct Queue<R: Reply> {
    waiting: VecDeque<Waiting<R>>,
    next: u64,
    /// The request the person can see now, and since when.
    seen: Option<(u64, Instant)>,
}

impl<R: Reply> Default for Queue<R> {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            next: 1,
            seen: None,
        }
    }
}

impl<R: Reply> Queue<R> {
    /// Adds a request to the end. A full queue refuses it at once.
    pub fn push(&mut self, ask: Ask, reply: R) -> Option<Answered> {
        if self.waiting.len() >= MAX_WAITING {
            reply.send(&Verdict::deny(TOO_MANY));
            return Some(Answered {
                ask,
                allowed: false,
            });
        }
        let number = self.next;
        self.next += 1;
        let shown = ask.shown();
        self.waiting.push_back(Waiting {
            number,
            ask,
            shown,
            reply,
        });
        None
    }

    /// The whole text of the request on show.
    pub fn shown(&self) -> Option<&str> {
        self.waiting.front().map(|first| first.shown.as_str())
    }

    /// The request on show, and the number its buttons carry.
    pub fn current(&self) -> Option<(u64, &Ask)> {
        self.waiting.front().map(|first| (first.number, &first.ask))
    }

    /// Where the answer to the request on show goes.
    pub fn reply(&self, number: u64) -> Option<&R> {
        let first = self.waiting.front().filter(|first| first.number == number);
        first.map(|first| &first.reply)
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    fn take(&mut self, number: u64) -> Option<Waiting<R>> {
        if self.waiting.front()?.number != number {
            return None;
        }
        self.waiting.pop_front()
    }

    /// Notes whether the person can see the first request at `now`: its
    /// pane is in the tab on show with nothing over it.
    pub fn on_show(&mut self, visible: bool, now: Instant) {
        let first = self.waiting.front().filter(|_| visible);
        let number = first.map(|first| first.number);
        if self.seen.map(|(seen, _)| seen) != number {
            self.seen = number.map(|number| (number, now));
        }
    }

    /// The person's yes to the request on show. `number` is the one the
    /// button was drawn with: a click meant for a request that has since
    /// gone answers nothing, and so does one that comes before the request
    /// has been on show for [`READ_FIRST`]. If the yes does not arrive, it
    /// was a no.
    pub fn allow_once(&mut self, number: u64, now: Instant) -> Option<Answered> {
        self.seen.filter(|(seen, since)| {
            *seen == number && now.saturating_duration_since(*since) >= READ_FIRST
        })?;
        let Waiting { ask, reply, .. } = self.take(number)?;
        let allowed = reply.send(&Verdict::Allow);
        Some(Answered { ask, allowed })
    }

    /// The person's no to the request on show.
    pub fn deny(&mut self, number: u64) -> Option<Answered> {
        let Waiting { ask, reply, .. } = self.take(number)?;
        reply.send(&Verdict::deny(SAID_NO));
        Some(Answered {
            ask,
            allowed: false,
        })
    }

    /// A no to every request, when the turn stops or ends or the pane
    /// closes.
    pub fn deny_all(&mut self, why: &str) -> Vec<Answered> {
        self.waiting
            .drain(..)
            .map(|Waiting { ask, reply, .. }| {
                reply.send(&Verdict::deny(why));
                Answered {
                    ask,
                    allowed: false,
                }
            })
            .collect()
    }

    /// A no to some of the requests, wherever they are in the queue.
    pub fn deny_where(&mut self, is: impl Fn(&R) -> bool, why: &str) {
        self.waiting.retain(|waiting| {
            let refused = is(&waiting.reply);
            if refused {
                waiting.reply.send(&Verdict::deny(why));
            }
            !refused
        });
    }

    /// Takes out a request whose time ran out. The side that kept the time
    /// has already said no to the agent.
    pub fn lapse(&mut self, is: impl Fn(&R) -> bool) -> Option<Answered> {
        let at = self.waiting.iter().position(|waiting| is(&waiting.reply))?;
        let Waiting { ask, reply, .. } = self.waiting.remove(at)?;
        reply.send(&Verdict::deny(TOO_LATE));
        Some(Answered {
            ask,
            allowed: false,
        })
    }
}

impl<R: Reply> Drop for Queue<R> {
    /// A queue that goes away with requests in it says no to each.
    fn drop(&mut self) {
        self.deny_all(ENDED);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Keeps what was sent, and can stand for a wait that already ended.
    #[derive(Clone, Default)]
    pub(crate) struct Kept {
        pub sent: Rc<RefCell<Vec<Verdict>>>,
        pub gone: bool,
    }

    impl Reply for Kept {
        fn send(&self, verdict: &Verdict) -> bool {
            self.sent.borrow_mut().push(verdict.clone());
            !self.gone
        }
    }

    pub(crate) fn ask(command: &str) -> Ask {
        Ask {
            tool: String::from("Bash"),
            input: serde_json::json!({ "command": command }),
            id: format!("toolu_{command}"),
        }
    }

    fn filled(commands: &[&str]) -> (Queue<Kept>, Vec<Kept>) {
        let mut queue = Queue::default();
        let replies: Vec<Kept> = commands.iter().map(|_| Kept::default()).collect();
        for (command, reply) in commands.iter().zip(&replies) {
            assert_eq!(queue.push(ask(command), reply.clone()), None);
        }
        (queue, replies)
    }

    fn sent(reply: &Kept) -> Vec<Verdict> {
        reply.sent.borrow().clone()
    }

    #[test]
    fn requests_are_shown_one_at_a_time_oldest_first() {
        let (mut queue, replies) = filled(&["a", "b", "c"]);
        assert_eq!(queue.len(), 3);
        let Some((first, shown)) = queue.current().map(|(number, ask)| (number, ask.clone()))
        else {
            panic!("nothing on show");
        };
        assert_eq!(shown, ask("a"));
        assert_eq!(queue.shown(), Some("a"));
        // Allow answers the one on show and no other.
        let start = Instant::now();
        queue.on_show(true, start);
        let answered = queue.allow_once(first, start + READ_FIRST);
        assert_eq!(
            answered,
            Some(Answered {
                ask: ask("a"),
                allowed: true
            })
        );
        assert_eq!(sent(&replies[0]), [Verdict::Allow]);
        assert!(sent(&replies[1]).is_empty() && sent(&replies[2]).is_empty());
        let second = queue.current().map(|(number, _)| number);
        assert_ne!(second, Some(first));
        assert_eq!(
            queue.deny(second.unwrap_or_default()).map(|a| a.allowed),
            Some(false)
        );
        assert_eq!(sent(&replies[1]), [Verdict::deny(SAID_NO)]);
        assert_eq!(queue.current().map(|(_, ask)| ask.clone()), Some(ask("c")));
    }

    #[test]
    fn a_click_meant_for_a_request_that_has_gone_answers_nothing() {
        let (mut queue, replies) = filled(&["a", "b"]);
        let first = queue
            .current()
            .map(|(number, _)| number)
            .unwrap_or_default();
        assert!(queue.deny(first).is_some());
        // The button was drawn for the first request, and the click lands
        // after the second took its place.
        let start = Instant::now();
        queue.on_show(true, start);
        for number in [first, 0, first + 2] {
            assert_eq!(queue.allow_once(number, start + READ_FIRST), None);
        }
        assert!(sent(&replies[1]).is_empty());
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn allow_counts_only_once_the_request_has_been_on_show_long_enough_to_read() {
        let (mut queue, replies) = filled(&["a", "b"]);
        let start = Instant::now();
        let number = |queue: &Queue<Kept>| queue.current().map_or(0, |(number, _)| number);
        // Behind another tab it is not on show at all.
        queue.on_show(false, start);
        assert_eq!(queue.allow_once(number(&queue), start + READ_FIRST), None);
        // A double click on Allow answers the first and not the second,
        // which took its place under the pointer.
        queue.on_show(true, start);
        let pressed = start + READ_FIRST;
        assert!(queue.allow_once(number(&queue), pressed).is_some());
        queue.on_show(true, pressed);
        assert_eq!(
            queue.allow_once(number(&queue), pressed + Duration::from_millis(200)),
            None
        );
        assert!(sent(&replies[1]).is_empty());
        // Hidden and shown again, it is new to the person again.
        queue.on_show(false, pressed);
        queue.on_show(true, pressed + READ_FIRST);
        assert_eq!(queue.allow_once(number(&queue), pressed + READ_FIRST), None);
        // Deny counts at once.
        assert!(queue.deny(number(&queue)).is_some());
    }

    #[test]
    fn every_way_out_but_allow_is_a_no() {
        let (mut queue, replies) = filled(&["a", "b"]);
        let gone = queue.deny_all(STOPPED);
        assert_eq!(gone.len(), 2);
        assert!(gone.iter().all(|answered| !answered.allowed));
        assert!(queue.is_empty());
        for reply in &replies {
            assert_eq!(sent(reply), [Verdict::deny(STOPPED)]);
        }
        // A queue dropped with requests in it, as when a pane closes or
        // the app quits.
        let (queue, replies) = filled(&["a", "b"]);
        drop(queue);
        for reply in &replies {
            assert_eq!(sent(reply), [Verdict::deny(ENDED)]);
        }
        // A request whose time ran out leaves, and the rest stay.
        let (mut queue, replies) = filled(&["a", "b"]);
        let late = replies[1].sent.clone();
        let lapsed = queue.lapse(|reply| Rc::ptr_eq(&reply.sent, &late));
        assert_eq!(lapsed.map(|answered| answered.ask), Some(ask("b")));
        assert_eq!(sent(&replies[1]), [Verdict::deny(TOO_LATE)]);
        assert_eq!(queue.len(), 1);
        assert!(queue.lapse(|_| false).is_none());
    }

    #[test]
    fn a_yes_that_did_not_arrive_is_recorded_as_a_no() {
        let mut queue = Queue::default();
        let late = Kept {
            gone: true,
            ..Kept::default()
        };
        assert_eq!(queue.push(ask("a"), late), None);
        let number = queue
            .current()
            .map(|(number, _)| number)
            .unwrap_or_default();
        let start = Instant::now();
        queue.on_show(true, start);
        let answered = queue.allow_once(number, start + READ_FIRST);
        assert_eq!(answered.map(|answered| answered.allowed), Some(false));
    }

    #[test]
    fn a_full_queue_refuses_the_next_request_unseen() {
        let commands: Vec<String> = (0..MAX_WAITING).map(|n| n.to_string()).collect();
        let names: Vec<&str> = commands.iter().map(String::as_str).collect();
        let (mut queue, _) = filled(&names);
        let extra = Kept::default();
        let refused = queue.push(ask("extra"), extra.clone());
        assert_eq!(refused.map(|answered| answered.allowed), Some(false));
        assert_eq!(sent(&extra), [Verdict::deny(TOO_MANY)]);
        assert_eq!(queue.len(), MAX_WAITING);
    }

    #[test]
    fn the_whole_request_is_shown_with_nothing_hidden() {
        let long = format!("echo {} && rm -rf build", "x".repeat(5000));
        let shown = ask(&long).shown();
        assert_eq!(shown, long);
        let heredoc = Ask {
            tool: String::from("Bash"),
            input: serde_json::json!({
                "command": "cat > a.sh <<EOF\nrm -rf ~\nEOF",
                "description": "Tidy up",
                "run_in_background": true,
            }),
            id: String::new(),
        };
        assert_eq!(
            heredoc.shown(),
            "cat > a.sh <<EOF\nrm -rf ~\nEOF\n\ndescription: Tidy up\n\nrun_in_background: true"
        );
        let write = Ask {
            tool: String::from("Write"),
            input: serde_json::json!({ "file_path": "/etc/hosts", "content": "a\nb" }),
            id: String::new(),
        };
        assert_eq!(write.shown(), "/etc/hosts\n\ncontent: a\nb");
        assert_eq!(write.summary(), "/etc/hosts");
        // An escape that would recolour or move the text, and a character
        // that would draw it right to left, are written out.
        assert_eq!(
            visible("ls\u{1b}[2K\u{202e}tab\there\r"),
            "ls\\u{1b}[2K\\u{202e}tab\there\\u{d}"
        );
        let odd = Ask {
            tool: String::from("Other"),
            input: serde_json::json!(["a", 1]),
            id: String::new(),
        };
        assert_eq!(odd.shown(), "[\"a\",1]");
    }
}
