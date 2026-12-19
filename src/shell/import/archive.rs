//! Reading the archive: `index.csv` and the Markdown file of each chat.
//! Nothing here opens a file for writing.

use std::path::{Component, Path};

use super::{Source, parse_time};
use crate::chat::transcript::Item;

/// One row of `index.csv`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    pub created: u64,
    pub updated: u64,
    pub source: Option<Source>,
    pub title: String,
    pub folder: String,
    /// `personal`, `cteic`, `client`, `noise` or `unsure`.
    pub scope: String,
    pub domain: String,
    pub id: String,
    /// The chat's file, relative to the archive folder.
    pub path: String,
}

/// A chat read from the archive.
#[derive(Debug, Clone, PartialEq)]
pub struct Chat {
    pub row: Row,
    pub source: Source,
    pub items: Vec<Item>,
}

/// What a read of the archive found.
#[derive(Debug, Default)]
pub struct Read {
    pub chats: Vec<Chat>,
    /// One line for each row that was left out, and why.
    pub skipped: Vec<String>,
}

/// The columns `index.csv` must have. Others are ignored.
const COLUMNS: [&str; 9] = [
    "created", "updated", "source", "title", "folder", "scope", "domain", "id", "path",
];

/// Every chat in the archive at `root`. A row whose file is missing or
/// unreadable is skipped with a reason, and the rest are still read.
/// `Err` only when `index.csv` itself cannot be used.
pub fn read(root: &Path) -> Result<Read, String> {
    let text = std::fs::read_to_string(root.join("index.csv"))
        .map_err(|error| format!("index.csv could not be read: {error}"))?;
    let records = parse_csv(&text);
    let Some((header, rows)) = records.split_first() else {
        return Err(String::from("index.csv is empty"));
    };
    let column = |name: &str| header.iter().position(|cell| cell.trim() == name);
    let mut places = Vec::new();
    for name in COLUMNS {
        places.push(column(name).ok_or_else(|| format!("index.csv has no {name} column"))?);
    }
    let mut found = Read::default();
    for (number, record) in rows.iter().enumerate() {
        if record.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let cell = |at: usize| record.get(places[at]).map_or("", |cell| cell.trim());
        let row = Row {
            created: parse_time(cell(0)).unwrap_or(0),
            updated: parse_time(cell(1)).unwrap_or(0),
            source: Source::from_key(cell(2)),
            title: cell(3).to_string(),
            folder: cell(4).to_string(),
            scope: cell(5).to_lowercase(),
            domain: cell(6).to_lowercase(),
            id: cell(7).to_string(),
            path: cell(8).to_string(),
        };
        let line = number + 2;
        match chat(root, row) {
            Ok(chat) => found.chats.push(chat),
            Err(why) => found.skipped.push(format!("index.csv line {line}: {why}")),
        }
    }
    Ok(found)
}

fn chat(root: &Path, row: Row) -> Result<Chat, String> {
    let source = row
        .source
        .ok_or_else(|| String::from("the source is not one the app knows"))?;
    if row.id.is_empty() {
        return Err(String::from("no id"));
    }
    let file = inside(root, &row.path)
        .ok_or_else(|| format!("{:?} is not a file inside the archive", row.path))?;
    let text = std::fs::read_to_string(&file).map_err(|error| format!("{}: {error}", row.path))?;
    let items = messages(&text);
    if items.is_empty() {
        return Err(format!("{}: no messages", row.path));
    }
    Ok(Chat { row, source, items })
}

/// The path of a file the index names, when it stays inside the archive:
/// relative, with no `..`.
fn inside(root: &Path, relative: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(relative);
    let plain = path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    (!relative.is_empty() && plain).then(|| root.join(path))
}

/// The roles a section heading may name.
const ROLES: [&str; 3] = ["user", "assistant", "speaker-unknown"];

/// The messages of a chat file: after the front matter, each `## <role>
/// <date>` heading starts one. A `##` heading inside a message, such as
/// "## What changed", names no role and stays part of the message.
pub fn messages(text: &str) -> Vec<Item> {
    let body = strip_front_matter(text);
    let mut items = Vec::new();
    let mut current: Option<(&str, Vec<&str>)> = None;
    for line in body.lines() {
        if let Some(role) = heading_role(line) {
            if let Some((role, lines)) = current.take() {
                items.extend(item(role, &lines));
            }
            current = Some((role, Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((role, lines)) = current {
        items.extend(item(role, &lines));
    }
    items
}

fn strip_front_matter(text: &str) -> &str {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return text;
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        if line.trim_end() == "---" {
            return &rest[at..];
        }
    }
    text
}

/// The role a line starts a message as, if it is a section heading.
fn heading_role(line: &str) -> Option<&'static str> {
    let rest = line.strip_prefix("## ")?;
    let mut words = rest.split_whitespace();
    let role = words.next()?;
    let role = ROLES.into_iter().find(|known| *known == role)?;
    // The date is what tells a heading from a line that starts with a
    // role's word. A heading with no date is still taken.
    match words.next() {
        None => Some(role),
        Some(date)
            if parse_time(date).is_some()
                || date.len() >= 10 && parse_time(&date[..10]).is_some() =>
        {
            Some(role)
        }
        Some(_) => None,
    }
}

fn item(role: &str, lines: &[&str]) -> Option<Item> {
    let text = lines.join("\n").trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some(match role {
        "user" => Item::User { text },
        "assistant" => Item::Assistant {
            text,
            streaming: false,
            unconfirmed: false,
            stopped: false,
        },
        _ => Item::Note {
            text: format!("{}\n\n{text}", super::run::SPEAKER_UNKNOWN),
        },
    })
}

/// Rows of a CSV file as RFC 4180 writes them: commas between cells,
/// quotes around a cell with a comma, quote or line break in it, and a
/// quote doubled inside quotes.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .chars()
        .peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, c) => cell.push(c),
            (false, '"') if cell.is_empty() => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut cell)),
            (false, '\r') if chars.peek() == Some(&'\n') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (false, c) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}
