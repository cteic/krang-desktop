//! The token counts in other apps' own session records, one file at a time.
//!
//! Only numbers, times and ids are taken from a line, and an id is kept as
//! a hash. What was said, where and in which project is never kept. The
//! shapes were read from records on one Mac on 16 December 2026. None of
//! them is a documented format, so a line that does not fit is skipped and
//! counted.

use std::collections::HashMap;
use std::io::{BufRead, Result};
use std::sync::LazyLock;

use crate::chat::Agent;
use crate::shell::spend::history::{Meter, utc_seconds};
use regex::bytes::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The app a turn ran in, as its record names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    ClaudeDesktop,
    ClaudeCode,
    ClaudeProgram,
    ClaudeOther,
    CodexDesktop,
    CodexCli,
    CodexProgram,
    CodexOther,
    QwenCode,
    Antigravity,
    AntigravityCli,
}

impl App {
    pub fn label(self) -> &'static str {
        match self {
            App::ClaudeDesktop => "Claude Desktop, code sessions",
            App::ClaudeCode => "Claude Code",
            App::ClaudeProgram => "Claude Code, run by a program",
            App::ClaudeOther => "Claude Code, another app",
            App::CodexDesktop => "Codex Desktop",
            App::CodexCli => "Codex",
            App::CodexProgram => "Codex, run by a program",
            App::CodexOther => "Codex, another app",
            App::QwenCode => "Qwen Code",
            App::Antigravity => "Antigravity",
            App::AntigravityCli => "Antigravity CLI",
        }
    }

    /// The agent whose colour the app's bar has.
    pub fn agent(self) -> Agent {
        match self {
            App::ClaudeDesktop | App::ClaudeCode | App::ClaudeProgram | App::ClaudeOther => {
                Agent::Claude
            }
            App::CodexDesktop | App::CodexCli | App::CodexProgram | App::CodexOther => Agent::Codex,
            App::QwenCode => Agent::Qwen,
            App::Antigravity | App::AntigravityCli => Agent::Antigravity,
        }
    }

    pub(super) fn claude(entrypoint: &str) -> Self {
        match entrypoint {
            "claude-desktop" => App::ClaudeDesktop,
            "cli" => App::ClaudeCode,
            "sdk-cli" => App::ClaudeProgram,
            _ => App::ClaudeOther,
        }
    }

    pub(super) fn codex(originator: &str) -> Self {
        match originator {
            "Codex Desktop" | "codex_work_desktop" => App::CodexDesktop,
            "codex-tui" => App::CodexCli,
            "codex_exec" => App::CodexProgram,
            _ => App::CodexOther,
        }
    }
}

/// Which shape a file has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Claude,
    Codex,
    Qwen,
    /// The app, or its command line when true.
    Antigravity(bool),
}

/// One model reply. The four counts never overlap: `input` is what was
/// sent fresh, and the two cached counts are beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "[u64; 7]", into = "[u64; 7]")]
pub struct Row {
    /// Seconds since 1970.
    pub at: u64,
    /// The reply's own id, hashed. The same reply written twice has one id.
    pub id: u64,
    /// The message it answers, hashed. Zero for a helper agent's reply,
    /// whose tokens count and which is no turn of its own.
    pub turn: u64,
    pub input: u64,
    pub read: u64,
    pub written: u64,
    pub output: u64,
}

impl From<[u64; 7]> for Row {
    fn from([at, id, turn, input, read, written, output]: [u64; 7]) -> Self {
        Self {
            at,
            id,
            turn,
            input,
            read,
            written,
            output,
        }
    }
}

impl From<Row> for [u64; 7] {
    fn from(row: Row) -> Self {
        [
            row.at,
            row.id,
            row.turn,
            row.input,
            row.read,
            row.written,
            row.output,
        ]
    }
}

/// The replies of one session in one app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub app: App,
    /// The session's id, hashed.
    pub session: u64,
    pub rows: Vec<Row>,
}

/// What one file held.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Found {
    pub parts: Vec<Part>,
    /// Lines that are damaged or of a shape this build does not know.
    pub skipped: u64,
    /// The newest allowance Codex wrote, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<(u64, Vec<Meter>)>,
}

/// FNV-1a. It is written out here because a hash that is kept in a file
/// must be the same in every build.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The lines worth reading in full. Every other line is only looked at for
/// damage, because most of a record is what was said and what tools gave.
fn wanted(shape: Shape) -> &'static Regex {
    static CLAUDE: LazyLock<Regex> = LazyLock::new(|| words("assistant|user"));
    static CODEX: LazyLock<Regex> =
        LazyLock::new(|| words("session_meta|task_started|token_count"));
    static QWEN: LazyLock<Regex> = LazyLock::new(|| words("assistant|user"));
    static ANTIGRAVITY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""USER_INPUT"|"input_tokens""#).expect("a fixed pattern"));
    match shape {
        Shape::Claude => &CLAUDE,
        Shape::Codex => &CODEX,
        Shape::Qwen => &QWEN,
        Shape::Antigravity(_) => &ANTIGRAVITY,
    }
}

fn words(types: &str) -> Regex {
    Regex::new(&format!(r#""type"\s*:\s*"(?:{types})""#)).expect("a fixed pattern")
}

/// Reads one file. `name` is the session's id where the file's place says
/// it and its lines do not. Replies before `since` are left out.
pub fn read(shape: Shape, name: &str, mut lines: impl BufRead, since: u64) -> Result<Found> {
    let mut reader = Reader {
        since,
        session: hash(name),
        ..Reader::default()
    };
    let mut line = Vec::new();
    while lines.read_until(b'\n', &mut line)? > 0 {
        let said = line.trim_ascii();
        let whole = said.first() == Some(&b'{') && said.last() == Some(&b'}');
        let fits = match (said.is_empty(), whole) {
            (true, _) => true,
            (false, false) => false,
            (false, true) if !wanted(shape).is_match(said) => true,
            (false, true) => reader.take(shape, name, said).is_some(),
        };
        if !fits {
            reader.found.skipped += 1;
        }
        line.clear();
    }
    Ok(reader.found)
}

/// What is known part way through a file.
#[derive(Default)]
pub(super) struct Reader {
    pub(super) found: Found,
    since: u64,
    pub(super) session: u64,
    /// The message being answered, hashed, or zero.
    pub(super) turn: u64,
    pub(super) app: Option<App>,
    /// Whether this whole file is a helper agent's.
    pub(super) helper: bool,
    /// Where each reply is, by its id.
    seen: HashMap<u64, (usize, usize)>,
}

pub(super) fn parse<T: DeserializeOwned>(line: &[u8]) -> Option<T> {
    serde_json::from_slice(line).ok()
}

pub(super) fn seconds(time: Option<&String>) -> Option<u64> {
    u64::try_from(utc_seconds(time?)?).ok()
}

impl Reader {
    /// None is a line that does not fit its shape.
    fn take(&mut self, shape: Shape, name: &str, line: &[u8]) -> Option<()> {
        match shape {
            Shape::Claude => self.claude(line),
            Shape::Codex => self.codex(name, line),
            Shape::Qwen => self.qwen(line),
            Shape::Antigravity(cli) => self.antigravity(cli, name, line),
        }
    }

    /// Adds a reply once. A reply that is still arriving is written again
    /// with more tokens out, so the larger count is the one that stays.
    pub(super) fn add(&mut self, app: App, row: Row) {
        let used = row.input + row.read + row.written + row.output;
        if used == 0 || row.at < self.since {
            return;
        }
        if let Some((part, at)) = self.seen.get(&row.id) {
            let kept = &mut self.found.parts[*part].rows[*at];
            kept.output = kept.output.max(row.output);
            return;
        }
        let parts = &mut self.found.parts;
        let same = |part: &Part| part.app == app && part.session == self.session;
        let part = parts.iter().position(same).unwrap_or_else(|| {
            parts.push(Part {
                app,
                session: self.session,
                rows: Vec::new(),
            });
            parts.len() - 1
        });
        parts[part].rows.push(row);
        self.seen.insert(row.id, (part, parts[part].rows.len() - 1));
    }
}
