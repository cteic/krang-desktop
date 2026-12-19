//! Past chats from other apps, copied once into the chat history.
//!
//! The archive is a folder another tool builds: `index.csv` with a row for
//! each chat, and the chat itself as Markdown. The importer only reads it.
//! Each chat becomes one file in the app's own `chats/` folder, named from
//! its source and id, so a second import finds the same file and adds
//! nothing. See `docs/imported-chats.md`.

pub mod archive;
pub mod carry;
pub mod place;
pub mod run;
pub mod settings;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

/// The app a past chat was had in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Claude,
    ClaudeCode,
    ChatgptPersonal,
    ChatgptBusiness,
    Codex,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Claude,
        Source::ChatgptPersonal,
        Source::ChatgptBusiness,
        Source::ClaudeCode,
        Source::Codex,
    ];

    /// The name the archive writes in its `source` column.
    pub fn key(self) -> &'static str {
        match self {
            Source::Claude => "claude",
            Source::ClaudeCode => "claude-code",
            Source::ChatgptPersonal => "chatgpt-personal",
            Source::ChatgptBusiness => "chatgpt-business",
            Source::Codex => "codex",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.key() == key.trim())
    }

    /// What the window calls it.
    pub fn label(self) -> &'static str {
        match self {
            Source::Claude => "Claude",
            Source::ClaudeCode => "Claude Code",
            Source::ChatgptPersonal => "ChatGPT personal",
            Source::ChatgptBusiness => "ChatGPT business",
            Source::Codex => "Codex",
        }
    }

    /// The app's name without the account, for "Imported from ...".
    pub fn app(self) -> &'static str {
        match self {
            Source::ChatgptPersonal | Source::ChatgptBusiness => "ChatGPT",
            other => other.label(),
        }
    }
}

/// Where an imported chat came from. A chat with one is read-only: it is
/// never sent to, and a save from its pane leaves the file as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub source: Source,
    /// The chat's id in the archive.
    pub id: String,
    /// The chat's file, relative to the archive folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The archive marked it as noise: a test, a greeting, an empty chat.
    /// Hidden until the person asks to see noise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub noise: bool,
    /// When the chat began in the other app, in seconds since 1970.
    #[serde(default)]
    pub began: u64,
}

/// The name of the place for imported chats that belong to no project.
pub const ARCHIVE: &str = "Archive";

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Imported from Claude, Mar 2026", for a chat that began at `created`
/// seconds since 1970.
pub fn imported_from(source: Source, created: u64) -> String {
    format!("Imported from {}, {}", source.app(), month_year(created))
}

/// A time as "Mar 2026", in UTC.
pub fn month_year(at: u64) -> String {
    let (year, month, _) = civil(at);
    format!("{} {year}", MONTHS[month - 1])
}

/// A time as "4 Mar 2026", in UTC.
pub fn day_month_year(at: u64) -> String {
    let (year, month, day) = civil(at);
    format!("{day} {} {year}", MONTHS[month - 1])
}

/// The year, month (1 to 12) and day of a time in UTC.
fn civil(at: u64) -> (i64, usize, u32) {
    let days = i64::try_from(at / 86_400).unwrap_or(0);
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year,
        usize::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// Seconds since 1970 for a date as the archive writes it:
/// `2026-03-04`, `2026-03-04T19:00:00Z`, `2026-03-04 19:00:00`, or with an
/// offset such as `+01:00`. Anything else is none.
pub fn parse_time(text: &str) -> Option<u64> {
    let text = text.trim();
    let number = |from: usize, len: usize| -> Option<i64> {
        let part = text.get(from..from + len)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let year = number(0, 4)?;
    let month = number(5, 2)?;
    let day = number(8, 2)?;
    if text.get(4..5) != Some("-") || text.get(7..8) != Some("-") {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (mut hour, mut minute, mut second, mut offset) = (0, 0, 0, 0);
    if text.len() > 10 {
        if !matches!(text.get(10..11), Some("T" | " ")) {
            return None;
        }
        hour = number(11, 2)?;
        minute = number(14, 2)?;
        let mut rest = text.get(16..).unwrap_or_default();
        if let Some(seconds) = rest.strip_prefix(':') {
            second = seconds.get(0..2)?.parse().ok()?;
            rest = &seconds[2..];
        }
        // Fractions of a second are dropped.
        if let Some(fraction) = rest.strip_prefix('.') {
            let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
            rest = &fraction[digits..];
        }
        offset = match rest {
            "" | "Z" => 0,
            zone => {
                let sign = match zone.get(0..1)? {
                    "+" => 1,
                    "-" => -1,
                    _ => return None,
                };
                let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
                if digits.len() != 4 {
                    return None;
                }
                let hours: i64 = digits[0..2].parse().ok()?;
                let minutes: i64 = digits[2..4].parse().ok()?;
                sign * (hours * 3600 + minutes * 60)
            }
        };
    }
    // Howard Hinnant's days-from-civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    u64::try_from(seconds).ok()
}
