//! Qwen Code's records, `~/.qwen/**/chats/*.jsonl`.

use serde::Deserialize;

use super::records::{App, Reader, Row, hash, parse, seconds};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QwenLine {
    r#type: String,
    uuid: Option<String>,
    timestamp: Option<String>,
    session_id: Option<String>,
    prompt_id: Option<String>,
    usage_metadata: Option<QwenUsage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QwenUsage {
    prompt_token_count: u64,
    candidates_token_count: u64,
    cached_content_token_count: Option<u64>,
}

impl Reader {
    pub(super) fn qwen(&mut self, line: &[u8]) -> Option<()> {
        let line: QwenLine = parse(line)?;
        if line.r#type == "user" {
            self.turn = line.prompt_id.as_deref().map_or(self.turn, hash);
        }
        let usage = line.usage_metadata.as_ref();
        let Some(usage) = usage.filter(|_| line.r#type == "assistant") else {
            return Some(());
        };
        let cached = usage.cached_content_token_count.unwrap_or(0);
        let row = Row {
            at: seconds(line.timestamp.as_ref())?,
            id: hash(line.uuid.as_deref()?),
            turn: self.turn,
            // Qwen Code counts cached tokens inside its prompt.
            input: usage.prompt_token_count.checked_sub(cached)?,
            read: cached,
            written: 0,
            output: usage.candidates_token_count,
        };
        self.session = hash(line.session_id.as_deref()?);
        self.add(App::QwenCode, row);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::records::{Shape, read};
    use super::*;

    #[test]
    fn cached_tokens_are_taken_out_of_the_prompt() {
        let asked = r#"{"type":"user","promptId":"p-1","sessionId":"s-1"}"#;
        let reply = r#"{"type":"assistant","uuid":"m-1","sessionId":"s-1","timestamp":"2026-01-01T12:00:00.000Z","usageMetadata":{"promptTokenCount":500,"cachedContentTokenCount":400,"candidatesTokenCount":30,"thoughtsTokenCount":10,"totalTokenCount":530}}"#;
        // Its own count of the same reply is in a line of another type.
        let twice = r#"{"type":"system","subtype":"ui_telemetry","usageMetadata":{"promptTokenCount":500}}"#;
        let changed = reply.replace("promptTokenCount", "prompt");
        let lines = [asked, reply, twice, reply, &changed].join("\n");
        let found = read(Shape::Qwen, "", lines.as_bytes(), 0).unwrap();
        assert_eq!(found.skipped, 1);
        assert_eq!(
            (found.parts[0].app, found.parts[0].session),
            (App::QwenCode, hash("s-1"))
        );
        let row = Row {
            at: 1_767_268_800,
            id: hash("m-1"),
            turn: hash("p-1"),
            input: 100,
            read: 400,
            written: 0,
            output: 30,
        };
        assert_eq!(found.parts[0].rows, [row]);
    }
}
