//! Codex's records, `~/.codex/sessions/**/*.jsonl`. A `token_count` event
//! has the last reply's tokens, a running total and the plan's limits.

use serde::Deserialize;
use serde_json::Value;

use super::records::{App, Reader, Row, hash, parse, seconds};
use crate::chat::quota::codex_limits;
use crate::shell::spend::history::Meter;

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    payload: CodexPayload,
}

#[derive(Deserialize)]
struct CodexPayload {
    r#type: Option<String>,
    id: Option<String>,
    session_id: Option<String>,
    originator: Option<String>,
    source: Option<Value>,
    turn_id: Option<String>,
    info: Option<CodexInfo>,
    rate_limits: Option<Value>,
}

#[derive(Deserialize)]
struct CodexInfo {
    last_token_usage: CodexUsage,
    total_token_usage: CodexUsage,
}

#[derive(Deserialize)]
struct CodexUsage {
    input_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: Option<u64>,
    output_tokens: u64,
}

impl Reader {
    pub(super) fn codex(&mut self, name: &str, line: &[u8]) -> Option<()> {
        let line: CodexLine = parse(line)?;
        let payload = &line.payload;
        if let Some(originator) = &payload.originator {
            // A helper agent's record names the session it helps.
            let session = payload.session_id.as_ref().or(payload.id.as_ref())?;
            self.session = hash(session);
            self.app = Some(App::codex(originator));
            self.helper = payload.source.as_ref().is_some_and(Value::is_object);
        }
        match payload.r#type.as_deref() {
            Some("task_started") if !self.helper => {
                self.turn = payload.turn_id.as_deref().map_or(0, hash);
            }
            Some("token_count") => {
                let at = seconds(line.timestamp.as_ref())?;
                let quota = payload.rate_limits.as_ref().and_then(codex_limits);
                let newest = self
                    .found
                    .limits
                    .as_ref()
                    .is_none_or(|(last, _)| *last <= at);
                if let Some(quota) = quota.filter(|_| newest) {
                    let meters = quota.limits.iter().map(Meter::from);
                    self.found.limits = Some((at, meters.collect()));
                }
                let Some(info) = &payload.info else {
                    return Some(());
                };
                // The running total names the reply: Codex writes a count
                // again when only its limits changed, with the same total.
                let (total, last) = (&info.total_token_usage, &info.last_token_usage);
                let id = format!(
                    "{name}/{}/{}/{}",
                    total.input_tokens, total.cached_input_tokens, total.output_tokens
                );
                let written = last.cache_write_input_tokens.unwrap_or(0);
                let row = Row {
                    at,
                    id: hash(&id),
                    turn: self.turn,
                    // Codex counts cached tokens inside its input.
                    input: last
                        .input_tokens
                        .checked_sub(last.cached_input_tokens + written)?,
                    read: last.cached_input_tokens,
                    written,
                    output: last.output_tokens,
                };
                self.add(self.app.unwrap_or(App::CodexOther), row);
            }
            _ => {}
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::records::{Found, Shape, read};
    use super::*;

    const META: &str = r#"{"type":"session_meta","payload":{"id":"t-1","session_id":"t-1","originator":"Codex Desktop","source":"vscode"}}"#;
    const ASKED: &str = r#"{"type":"event_msg","payload":{"type":"task_started","turn_id":"u-1"}}"#;

    fn count(total: u64, limits: &str) -> String {
        format!(
            r#"{{"type":"event_msg","timestamp":"2026-01-01T12:00:00.000Z","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{total},"cached_input_tokens":0,"output_tokens":9}},"last_token_usage":{{"input_tokens":100,"cached_input_tokens":80,"cache_write_input_tokens":5,"output_tokens":7}}}},"rate_limits":{limits}}}}}"#
        )
    }

    fn found(lines: &[&str]) -> Found {
        read(Shape::Codex, "t-1", lines.join("\n").as_bytes(), 0).unwrap()
    }

    #[test]
    fn a_count_is_the_last_reply_and_a_repeat_is_not_a_second_one() {
        let limits = r#"{"limit_id":"codex","primary":{"used_percent":4.0,"window_minutes":10080,"resets_at":1767855600},"secondary":null}"#;
        let found = found(&[
            META,
            ASKED,
            &count(100, "null"),
            &count(100, limits),
            &count(200, "null"),
        ]);
        assert_eq!((found.parts.len(), found.skipped), (1, 0));
        let part = &found.parts[0];
        assert_eq!((part.app, part.session), (App::CodexDesktop, hash("t-1")));
        // Two replies. The running total is never added up.
        assert_eq!(part.rows.len(), 2);
        let row = part.rows[1];
        assert_eq!(
            (row.input, row.read, row.written, row.output),
            (15, 80, 5, 7)
        );
        assert_eq!(row.turn, hash("u-1"));
        let (at, meters) = found.limits.unwrap();
        assert_eq!((at, meters.len()), (1_767_268_800, 1));
        assert_eq!(meters[0].used_percent, Some(4.0));
    }

    #[test]
    fn a_helper_counts_for_the_session_it_helps_and_is_no_turn() {
        let meta = META
            .replace(r#""id":"t-1""#, r#""id":"t-2""#)
            .replace(r#""vscode""#, r#"{"subagent":{}}"#);
        let found = found(&[&meta, ASKED, &count(100, "null")]);
        assert_eq!(found.parts[0].session, hash("t-1"));
        assert_eq!(found.parts[0].rows[0].turn, 0);
    }

    #[test]
    fn a_count_that_does_not_add_up_is_skipped() {
        // More cached than sent: not the shape this build knows.
        let odd = count(100, "null").replace(r#":80,"#, ":800,");
        let found = found(&[META, ASKED, &odd, &count(200, "null")[..90]]);
        assert_eq!((found.parts.len(), found.skipped), (0, 2));
    }
}
