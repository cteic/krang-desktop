//! Handing a chat to another agent.
//!
//! Krang owns the context. Models and coding harnesses are interchangeable
//! workers. Two moves look alike and are not:
//!
//! - A model switch keeps the agent and its session. The provider still
//!   holds the whole conversation, so nothing has to be carried.
//! - A handoff starts a new session on another agent. That agent knows
//!   only what this app types into its first message.
//!
//! Nothing here touches the window or starts a process. The window asks
//! `targets` who a chat may go to, opens a new chat, and puts the brief in
//! its message box, not sent, so the person reads it first.

use super::Agent;
use super::transcript::{Item, Status, Transcript};

/// What moving a chat from one agent to another means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The same agent on another model. The provider keeps the session.
    ModelSwitch,
    /// A new session on another agent, which starts with no memory.
    Handoff,
}

impl Kind {
    /// A short name for a button or a menu row.
    pub fn label(self) -> &'static str {
        match self {
            Kind::ModelSwitch => "Switch model",
            Kind::Handoff => "Hand off",
        }
    }

    /// One line that says what the other side will know.
    pub fn explain(self, from: Agent, to: Agent) -> String {
        match self {
            Kind::ModelSwitch => format!(
                "{} keeps this session. The new model sees the whole conversation.",
                from.label()
            ),
            Kind::Handoff => format!(
                "{} starts a new session. It knows only the summary Krang types in, which you can read and edit before you send it.",
                to.label()
            ),
        }
    }
}

/// A move to the same agent can only be a change of model. A move to any
/// other agent is a handoff, even when both run the same model.
pub fn kind(from: Agent, to: Agent) -> Kind {
    if from == to {
        Kind::ModelSwitch
    } else {
        Kind::Handoff
    }
}

/// The agents a chat may be handed to, in the order `available` lists them.
/// Never the agent the chat is on. A local-only chat, one opened on a
/// sensitive issue, goes only to an agent `is_local` accepts: its
/// transcript must not be offered to a hosted agent, whatever is installed.
pub fn targets(
    from: Agent,
    available: &[Agent],
    local_only: bool,
    is_local: impl Fn(Agent) -> bool,
) -> Vec<Agent> {
    let mut targets = Vec::new();
    for agent in available.iter().copied() {
        let allowed = !local_only || is_local(agent);
        if agent != from && allowed && !targets.contains(&agent) {
            targets.push(agent);
        }
    }
    targets
}

/// Whether `to` is still a target. The window checks this again when the
/// person clicks, since the list a button came from may be stale.
pub fn allowed(
    from: Agent,
    to: Agent,
    available: &[Agent],
    local_only: bool,
    is_local: impl Fn(Agent) -> bool,
) -> bool {
    targets(from, available, local_only, is_local).contains(&to)
}

/// The title of the new chat, such as `DEMO-12 · Codex (from Claude Code)`.
/// The old title's subject is kept and its agent is replaced, so a chat
/// handed on twice names only the last hop.
pub fn title(from: Agent, to: Agent, old_title: Option<&str>) -> String {
    let hop = format!("{} (from {})", to.label(), from.label());
    match old_title.and_then(subject) {
        Some(subject) => format!("{subject} · {hop}"),
        None => hop,
    }
}

/// What a title is about, with any agent name and earlier hop taken off.
fn subject(title: &str) -> Option<&str> {
    let mut rest = title.trim();
    for agent in Agent::ALL {
        if let Some(cut) = rest.strip_suffix(&format!(" (from {})", agent.label())) {
            rest = cut.trim_end();
            break;
        }
    }
    for agent in Agent::ALL {
        if rest == agent.label() {
            return None;
        }
        if let Some(cut) = rest.strip_suffix(&format!(" · {}", agent.label())) {
            rest = cut.trim_end();
            break;
        }
    }
    (!rest.is_empty()).then_some(rest)
}

/// A brief this long holds a long session's record and is still a small
/// first message: about 3,000 tokens at four characters a token.
pub const DEFAULT_LIMIT: usize = 12_000;

/// The most of one message from the person that is carried.
const REQUEST_CAP: usize = 1_200;
/// The most of one reply that is carried. A reply's end holds its result.
const REPLY_CAP: usize = 600;
const ERROR_CAP: usize = 600;
const TARGET_CAP: usize = 160;
const FILES_CAP: usize = 40;

/// The first message of a handed-off chat, and how much of the old chat
/// it carries. A turn is one message from the person and what followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub text: String,
    /// Turns whose record is in the text.
    pub turns_carried: usize,
    /// Turns left out to keep the text within its limit.
    pub turns_dropped: usize,
}

/// The message typed, not sent, into the new chat. Empty when the person
/// has said nothing yet: there is nothing to hand over. See `compose`.
pub fn brief(
    transcript: &Transcript,
    from: Agent,
    to: Agent,
    directory: Option<&str>,
    limit: usize,
) -> String {
    compose(transcript, from, to, directory, limit)
        .map(|brief| brief.text)
        .unwrap_or_default()
}

/// The brief with its counts, or None when the person has said nothing.
///
/// It names both agents, says the new one has none of the earlier session,
/// gives the folder with the home folder written as `~`, the first and the
/// latest request, a record of each turn, the files touched, and the error
/// if the last turn failed. It ends by asking the new agent to look at the
/// folder as it is now. What a turn cost is never included.
///
/// The text stays within `limit` characters. The oldest turns between the
/// first and the last go first, and the text says how many were left out.
/// The same input always gives the same text.
pub fn compose(
    transcript: &Transcript,
    from: Agent,
    to: Agent,
    directory: Option<&str>,
    limit: usize,
) -> Option<Brief> {
    let home = dirs::home_dir().map(|home| home.to_string_lossy().into_owned());
    compose_in(transcript, from, to, directory, limit, home.as_deref())
}

/// One message from the person and the lines that record what followed.
struct Turn {
    request: String,
    lines: Vec<String>,
}

fn compose_in(
    transcript: &Transcript,
    from: Agent,
    to: Agent,
    directory: Option<&str>,
    limit: usize,
    home: Option<&str>,
) -> Option<Brief> {
    let (turns, files) = turns(transcript, from, home);
    if turns.iter().all(|turn| turn.request.is_empty()) {
        return None;
    }
    let first = turns.first()?;
    let last = turns.last()?;

    let mut head = format!(
        "This is a handoff from {} to you, {}. You are starting a new session and have none of the earlier one: no memory of it and none of its tool output. This message is all you know about it.\n\n",
        from.label(),
        to.label()
    );
    let folder = directory.map(str::trim).filter(|folder| !folder.is_empty());
    match folder {
        Some(folder) => head.push_str(&format!("Folder: {}\n\n", tilde(folder, home))),
        None => head.push_str("Folder: none was set for the chat.\n\n"),
    }
    head.push_str(&format!("Original request:\n{}\n\n", first.request));
    if turns.len() == 1 {
        head.push_str("Latest request: the same as the original request.\n\n");
    } else {
        head.push_str(&format!("Latest request:\n{}\n\n", last.request));
    }

    let mut tail = String::new();
    if !files.is_empty() {
        let shown: Vec<&str> = files.iter().take(FILES_CAP).map(String::as_str).collect();
        tail.push_str(&format!("Files touched: {}", shown.join(", ")));
        if files.len() > FILES_CAP {
            tail.push_str(&format!(", and {} more", files.len() - FILES_CAP));
        }
        tail.push_str("\n\n");
    }
    if transcript.status == Status::Error
        && let Some(error) = last_error(transcript)
    {
        tail.push_str(&format!(
            "The last turn failed with this error:\n{}\n\n",
            start_of(&tilde(error.trim(), home), ERROR_CAP)
        ));
    }
    let closing = if to.has_tools() {
        "Before you act, check the current state of the folder, for example with `git status` and `git diff`. Files may have changed since this was written.\n"
    } else {
        "You cannot run commands in this chat. Before you rely on this record, ask the person for the current state of the folder, for example the output of `git status` and `git diff`. Files may have changed since this was written.\n"
    };

    // Leave out the oldest middle turns, one more each time, until it fits.
    let middle = turns.len().saturating_sub(2);
    for dropped in 0..=middle {
        let text = format!("{head}{}{tail}{closing}", record(&turns, dropped));
        if length(&text) <= limit {
            return Some(Brief {
                text,
                turns_carried: turns.len() - dropped,
                turns_dropped: dropped,
            });
        }
    }
    // The first and last turn alone are too long: carry no record at all.
    let note = format!(
        "The record of {} was left out to fit.\n\n",
        count(turns.len())
    );
    let text = format!("{head}{note}{tail}{closing}");
    let text = if length(&text) <= limit {
        text
    } else {
        cut(&format!("{head}{note}{tail}"), closing, limit)
    };
    Some(Brief {
        text,
        turns_carried: 0,
        turns_dropped: turns.len(),
    })
}

/// The transcript as turns, and the files its tool steps named, each once
/// and in the order first touched. Anything before the person's first
/// message is not part of a turn.
fn turns(transcript: &Transcript, from: Agent, home: Option<&str>) -> (Vec<Turn>, Vec<String>) {
    let mut turns: Vec<Turn> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for item in &transcript.items {
        if let Item::User { text } = item {
            turns.push(Turn {
                request: start_of(&tilde(text.trim(), home), REQUEST_CAP),
                lines: Vec::new(),
            });
            continue;
        }
        let Some(turn) = turns.last_mut() else {
            continue;
        };
        let line = match item {
            Item::Assistant { text, stopped, .. } => {
                let said = end_of(&tilde(text.trim(), home), REPLY_CAP);
                match (said.is_empty(), stopped) {
                    (true, false) => continue,
                    (true, true) => {
                        format!("{}: stopped by the person before a reply.", from.label())
                    }
                    (false, false) => format!("{}: {said}", from.label()),
                    (false, true) => format!(
                        "{}: {said}\n(Stopped by the person before it finished.)",
                        from.label()
                    ),
                }
            }
            Item::Tool { name, summary, .. } => {
                let target = start_of(&one_line(&tilde(summary, home)), TARGET_CAP);
                if touches_files(name) {
                    for file in target.split(", ").filter(|file| is_path(file)) {
                        if !files.iter().any(|known| known == file) {
                            files.push(file.to_string());
                        }
                    }
                }
                if target.is_empty() {
                    format!("Tool {name}")
                } else {
                    format!("Tool {name}: {target}")
                }
            }
            // The next agent should know what the person or the sandbox
            // said no to. What was let through is in the tool line.
            Item::Permission {
                tool,
                target,
                outcome: crate::chat::event::Outcome::Denied,
                ..
            } => {
                let target = start_of(&one_line(&tilde(target, home)), TARGET_CAP);
                format!("Refused: {tool} {target}").trim_end().to_string()
            }
            Item::Permission { .. } => continue,
            Item::Error { text } => {
                format!(
                    "Error: {}",
                    start_of(&one_line(&tilde(text, home)), TARGET_CAP)
                )
            }
            // A note is an output line nobody could read, and a usage item
            // is what a turn cost. Neither helps the next agent.
            Item::User { .. } | Item::Note { .. } | Item::Usage { .. } => continue,
        };
        if turn.lines.last() != Some(&line) {
            turn.lines.push(line);
        }
    }
    (turns, files)
}

/// The record of every turn but the `dropped` oldest ones after the first.
fn record(turns: &[Turn], dropped: usize) -> String {
    let mut text = format!("Conversation so far, oldest first: {}", count(turns.len()));
    if dropped > 0 {
        text.push_str(&format!(", {dropped} left out to fit"));
    }
    text.push_str(".\n\n");
    for (index, turn) in turns.iter().enumerate() {
        let number = index + 1;
        if (1..=dropped).contains(&index) {
            if index == 1 {
                let which = if dropped == 1 {
                    String::from("turn 2")
                } else {
                    format!("turns 2 to {}", dropped + 1)
                };
                text.push_str(&format!(
                    "[{} left out to fit: {which}]\n\n",
                    count(dropped)
                ));
            }
            continue;
        }
        text.push_str(&format!("Turn {number}\n"));
        // The first and the latest request are given in full above.
        if index == 0 {
            text.push_str("Person: the original request, above.\n");
        } else if number == turns.len() {
            text.push_str("Person: the latest request, above.\n");
        } else {
            text.push_str(&format!("Person: {}\n", turn.request));
        }
        for line in &turn.lines {
            text.push_str(line);
            text.push('\n');
        }
        text.push('\n');
    }
    text
}

fn last_error(transcript: &Transcript) -> Option<&str> {
    transcript.items.iter().rev().find_map(|item| match item {
        Item::Error { text } => Some(text.as_str()),
        _ => None,
    })
}

fn count(turns: usize) -> String {
    if turns == 1 {
        String::from("1 turn")
    } else {
        format!("{turns} turns")
    }
}

/// Whether a tool with this name reads or changes the files it names.
fn touches_files(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["read", "edit", "write", "patch", "replace"]
        .iter()
        .any(|word| name.contains(word))
}

fn is_path(target: &str) -> bool {
    !target.is_empty() && !target.contains(char::is_whitespace)
}

fn length(text: &str) -> usize {
    text.chars().count()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first `cap` characters, with a mark when some were left off.
fn start_of(text: &str, cap: usize) -> String {
    let total = length(text);
    if total <= cap {
        return text.to_string();
    }
    let kept: String = text.chars().take(cap).collect();
    format!("{} [cut: {} more characters]", kept.trim_end(), total - cap)
}

/// The last `cap` characters, with a mark when some were left off.
fn end_of(text: &str, cap: usize) -> String {
    let total = length(text);
    if total <= cap {
        return text.to_string();
    }
    let kept: String = text.chars().skip(total - cap).collect();
    format!(
        "[cut: {} earlier characters] {}",
        total - cap,
        kept.trim_start()
    )
}

/// `body` cut short so that it and `closing` fit in `limit` characters.
/// The closing line is kept whole whenever the limit has room for it.
fn cut(body: &str, closing: &str, limit: usize) -> String {
    const MARK: &str = "\n[cut to fit]\n\n";
    let fixed = length(MARK) + length(closing);
    if limit < fixed {
        return closing.chars().take(limit).collect();
    }
    let kept: String = body.chars().take(limit - fixed).collect();
    format!("{kept}{MARK}{closing}")
}

/// `text` with the home folder written as `~`, wherever a path starts
/// with it. A longer name that only begins the same way is left alone.
fn tilde(text: &str, home: Option<&str>) -> String {
    let home = home.map(|home| home.trim_end_matches('/')).unwrap_or("");
    if home.is_empty() {
        return text.to_string();
    }
    let part_of_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        shown.push_str(&rest[..at]);
        let starts_path = !shown.ends_with(|c: char| part_of_name(c) || c == '/');
        let ends_name = !after.starts_with(part_of_name);
        shown.push_str(if starts_path && ends_name { "~" } else { home });
        rest = after;
    }
    shown.push_str(rest);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(agent: Agent) -> bool {
        agent.runs_locally()
    }

    #[test]
    fn the_same_agent_is_a_model_switch_and_any_other_is_a_handoff() {
        for from in Agent::ALL {
            for to in Agent::ALL {
                let expected = if from == to {
                    Kind::ModelSwitch
                } else {
                    Kind::Handoff
                };
                assert_eq!(kind(from, to), expected);
            }
        }
        // Qwen Code and Local can run the same Ollama model. The session
        // still does not carry over, so it is a handoff.
        assert_eq!(kind(Agent::Qwen, Agent::Local), Kind::Handoff);
    }

    #[test]
    fn each_kind_says_what_the_other_side_knows() {
        let switch = Kind::ModelSwitch.explain(Agent::Claude, Agent::Claude);
        assert!(switch.contains("Claude Code keeps this session"));
        let handoff = Kind::Handoff.explain(Agent::Claude, Agent::Codex);
        assert!(handoff.contains("Codex starts a new session"));
        assert!(handoff.contains("only the summary"));
        assert_ne!(Kind::ModelSwitch.label(), Kind::Handoff.label());
    }

    #[test]
    fn a_chat_is_never_handed_to_its_own_agent() {
        for from in Agent::ALL {
            for local_only in [false, true] {
                let offered = targets(from, &Agent::ALL, local_only, local);
                assert!(!offered.contains(&from), "{from:?} offered to itself");
            }
        }
        assert_eq!(targets(Agent::Claude, &[Agent::Claude], false, local), []);
        assert_eq!(targets(Agent::Claude, &[], false, local), []);
    }

    #[test]
    fn an_open_chat_goes_to_every_other_installed_agent_in_order() {
        let installed = [Agent::Local, Agent::Claude, Agent::Codex, Agent::Claude];
        assert_eq!(
            targets(Agent::Claude, &installed, false, local),
            [Agent::Local, Agent::Codex]
        );
        assert_eq!(
            targets(Agent::Gemini, &installed, false, local),
            [Agent::Local, Agent::Claude, Agent::Codex]
        );
    }

    #[test]
    fn a_local_only_chat_is_never_offered_to_a_hosted_agent() {
        // Every agent the chat could be on, against every set of installed
        // agents: 6 agents and 64 sets.
        for from in Agent::ALL {
            for mask in 0u32..(1 << Agent::ALL.len()) {
                let installed: Vec<Agent> = Agent::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(bit, _)| mask & (1 << bit) != 0)
                    .map(|(_, agent)| agent)
                    .collect();
                let offered = targets(from, &installed, true, local);
                for agent in &offered {
                    assert!(agent.runs_locally(), "{agent:?} is hosted");
                    assert!(installed.contains(agent));
                }
                for hosted in Agent::ALL.into_iter().filter(|agent| !local(*agent)) {
                    assert!(!allowed(from, hosted, &installed, true, local));
                }
            }
        }
    }

    #[test]
    fn a_local_only_chat_with_no_local_agent_has_no_target() {
        let hosted = [
            Agent::Claude,
            Agent::Codex,
            Agent::Gemini,
            Agent::Antigravity,
        ];
        assert_eq!(targets(Agent::Local, &hosted, true, local), []);
        assert_eq!(targets(Agent::Qwen, &hosted, true, local), []);
        // Local is the only local agent installed, and the chat is on it.
        assert_eq!(
            targets(Agent::Local, &[Agent::Claude, Agent::Local], true, local),
            []
        );
    }

    #[test]
    fn a_local_only_chat_moves_between_local_agents() {
        assert_eq!(
            targets(Agent::Qwen, &Agent::ALL, true, local),
            [Agent::Local]
        );
        assert_eq!(
            targets(Agent::Local, &Agent::ALL, true, local),
            [Agent::Qwen]
        );
    }

    #[test]
    fn the_caller_decides_what_counts_as_local() {
        // If the check says nothing is local, a local-only chat goes nowhere.
        assert_eq!(targets(Agent::Local, &Agent::ALL, true, |_| false), []);
        // The check is not asked at all for a chat that is not local-only.
        assert_eq!(
            targets(Agent::Local, &[Agent::Claude], false, |_| false),
            [Agent::Claude]
        );
        assert!(allowed(
            Agent::Claude,
            Agent::Codex,
            &Agent::ALL,
            false,
            local
        ));
        assert!(!allowed(
            Agent::Claude,
            Agent::Claude,
            &Agent::ALL,
            false,
            local
        ));
        assert!(!allowed(
            Agent::Claude,
            Agent::Codex,
            &[Agent::Claude],
            false,
            local
        ));
    }

    #[test]
    fn the_new_title_keeps_the_subject_and_names_the_last_hop() {
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("DEMO-12 · Claude Code")),
            "DEMO-12 · Codex (from Claude Code)"
        );
        assert_eq!(
            title(
                Agent::Codex,
                Agent::Local,
                Some("DEMO-12 · Codex (from Claude Code)")
            ),
            "DEMO-12 · Local (text only) (from Codex)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, None),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("Claude Code")),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Codex, Some("  ")),
            "Codex (from Claude Code)"
        );
        assert_eq!(
            title(Agent::Claude, Agent::Qwen, Some("Import fix")),
            "Import fix · Qwen Code (local) (from Claude Code)"
        );
        // A subject that only ends in an agent's name is left whole.
        assert_eq!(
            title(Agent::Claude, Agent::Local, Some("Compare with Codex")),
            "Compare with Codex · Local (text only) (from Claude Code)"
        );
    }

    const HOME: &str = "/Users/demo";

    fn said(text: &str) -> Item {
        Item::Assistant {
            text: text.into(),
            streaming: false,
            unconfirmed: false,
            stopped: false,
        }
    }

    fn chat(items: Vec<Item>) -> Transcript {
        Transcript {
            items,
            ..Transcript::default()
        }
    }

    fn made(transcript: &Transcript, limit: usize) -> Option<Brief> {
        let folder = Some("/Users/demo/src/demo-api");
        compose_in(
            transcript,
            Agent::Claude,
            Agent::Codex,
            folder,
            limit,
            Some(HOME),
        )
    }

    #[test]
    fn a_brief_names_both_agents_the_folder_the_request_and_the_check() {
        let transcript = chat(vec![
            Item::User {
                text: "Fix the blank dates".into(),
            },
            said("Rows with a blank date are dropped in parse_row."),
        ]);
        let brief = made(&transcript, DEFAULT_LIMIT).unwrap();
        let text = &brief.text;
        assert!(text.starts_with("This is a handoff from Claude Code to you, Codex."));
        assert!(text.contains("Folder: ~/src/demo-api\n"));
        assert!(text.contains("Original request:\nFix the blank dates\n"));
        assert!(text.contains("Claude Code: Rows with a blank date are dropped in parse_row."));
        assert!(
            text.trim_end()
                .ends_with("Files may have changed since this was written.")
        );
        assert_eq!((brief.turns_carried, brief.turns_dropped), (1, 0));
    }
}
