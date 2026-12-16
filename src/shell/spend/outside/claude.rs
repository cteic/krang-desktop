//! Claude Code's records, `~/.claude/projects/**/*.jsonl`, which Claude
//! Desktop's code sessions are written to as well. A reply is written once
//! for each block of it, so a message id counts once. A helper agent has a
//! file of its own, and names the session it helps.

use serde::Deserialize;

use super::records::{App, Reader, Row, hash, parse, seconds};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeLine {
    r#type: String,
    timestamp: Option<String>,
    session_id: Option<String>,
    prompt_id: Option<String>,
    entrypoint: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    usage: Option<ClaudeUsage>,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

impl Reader {
    pub(super) fn claude(&mut self, line: &[u8]) -> Option<()> {
        let line: ClaudeLine = parse(line)?;
        if line.r#type == "user" {
            self.turn = line.prompt_id.as_deref().map_or(self.turn, hash);
        }
        let message = line.message.as_ref();
        let Some(usage) = message
            .and_then(|message| message.usage.as_ref())
            .filter(|_| line.r#type == "assistant")
        else {
            return Some(());
        };
        let row = Row {
            at: seconds(line.timestamp.as_ref())?,
            id: hash(message?.id.as_deref()?),
            turn: if line.is_sidechain { 0 } else { self.turn },
            input: usage.input_tokens,
            read: usage.cache_read_input_tokens.unwrap_or(0),
            written: usage.cache_creation_input_tokens.unwrap_or(0),
            output: usage.output_tokens,
        };
        self.session = hash(line.session_id.as_deref()?);
        self.add(App::claude(line.entrypoint.as_deref().unwrap_or("")), row);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::records::{Found, Shape, read};
    use super::*;

    fn reply(id: &str, output: u64, entrypoint: &str, side: bool) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-01-01T12:00:00.000Z","sessionId":"s-1","entrypoint":"{entrypoint}","isSidechain":{side},"message":{{"id":"{id}","content":[],"usage":{{"input_tokens":3,"cache_read_input_tokens":100,"cache_creation_input_tokens":20,"output_tokens":{output}}}}}}}"#
        )
    }

    const ASKED: &str = r#"{"type":"user","promptId":"p-1","sessionId":"s-1","message":{"role":"user","content":"made up"}}"#;

    fn found(lines: &[String]) -> Found {
        read(Shape::Claude, "s-1", lines.join("\n").as_bytes(), 0).unwrap()
    }

    #[test]
    fn a_reply_written_on_several_lines_counts_once() {
        let found = found(&[
            ASKED.into(),
            reply("m-1", 5, "cli", false),
            reply("m-1", 40, "cli", false),
            reply("m-2", 7, "cli", false),
            // A failed request has an answer with no tokens in it.
            reply("m-3", 0, "cli", false)
                .replace(":100,", ":0,")
                .replace(":3,", ":0,")
                .replace(":20,", ":0,"),
        ]);
        assert_eq!((found.parts.len(), found.skipped), (1, 0));
        let part = &found.parts[0];
        assert_eq!((part.app, part.session), (App::ClaudeCode, hash("s-1")));
        let row = Row {
            at: 1_767_268_800,
            id: hash("m-1"),
            turn: hash("p-1"),
            input: 3,
            read: 100,
            written: 20,
            output: 40,
        };
        assert_eq!(part.rows[0], row);
        assert_eq!((part.rows.len(), part.rows[1].output), (2, 7));
    }

    #[test]
    fn the_app_is_the_one_the_line_names_and_a_helper_is_no_turn() {
        let found = found(&[
            ASKED.into(),
            reply("m-1", 5, "claude-desktop", false),
            reply("m-2", 5, "sdk-cli", false),
            reply("m-3", 5, "made-up-editor", true),
        ]);
        let apps: Vec<App> = found.parts.iter().map(|part| part.app).collect();
        let named = [App::ClaudeDesktop, App::ClaudeProgram, App::ClaudeOther];
        assert_eq!(apps, named);
        assert_eq!(found.parts[2].rows[0].turn, 0);
    }

    #[test]
    fn a_damaged_or_changed_line_is_skipped_and_counted() {
        let good = reply("m-1", 5, "cli", false);
        let found = found(&[
            good[..60].into(),
            reply("m-2", 5, "cli", false).replace("input_tokens", "tokens_in"),
            reply("m-3", 5, "cli", false).replace("2026-01-01T", "soon "),
            String::from("[]"),
            String::new(),
            good,
            r#"{"type":"made-up-kind","usage":"anything"}"#.into(),
        ]);
        assert_eq!(found.skipped, 4);
        assert_eq!(found.parts[0].rows.len(), 1);
        let late = read(
            Shape::Claude,
            "s-1",
            reply("m-1", 5, "cli", false).as_bytes(),
            u64::MAX,
        );
        assert_eq!(late.unwrap(), Found::default());
    }
}
