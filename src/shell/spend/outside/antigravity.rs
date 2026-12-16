//! Antigravity's transcripts, in
//! `~/.gemini/antigravity*/brain/<conversation>/.system_generated/logs`. The
//! app and its command line write the same shape, one step a line, with
//! the tokens of each model reply in plain sight. Its databases are not
//! read.

use serde::Deserialize;

use super::records::{App, Reader, Row, hash, parse, seconds};

#[derive(Deserialize)]
struct AntigravityLine {
    r#type: String,
    step_index: u64,
    created_at: Option<String>,
    input_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

impl Reader {
    pub(super) fn antigravity(&mut self, cli: bool, name: &str, line: &[u8]) -> Option<()> {
        let line: AntigravityLine = parse(line)?;
        let step = hash(&format!("{name}/{}", line.step_index));
        if line.r#type == "USER_INPUT" {
            self.turn = step;
        }
        let Some(input) = line.input_tokens else {
            return Some(());
        };
        let row = Row {
            at: seconds(line.created_at.as_ref())?,
            id: step,
            turn: self.turn,
            input,
            read: line.cache_read_tokens.unwrap_or(0),
            written: 0,
            output: line.output_tokens?,
        };
        let app = match cli {
            true => App::AntigravityCli,
            false => App::Antigravity,
        };
        self.add(app, row);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::records::{Shape, read};
    use super::*;

    #[test]
    fn each_step_counts_once_under_the_message_before_it() {
        let step = |index: u64, rest: &str| {
            format!(r#"{{"step_index":{index},"created_at":"2026-01-01T12:00:00Z",{rest}}}"#)
        };
        let tokens =
            r#""type":"GENERIC","input_tokens":50,"cache_read_tokens":900,"output_tokens":6"#;
        let lines = [
            step(0, r#""type":"USER_INPUT","content":"made up""#),
            step(1, tokens),
            step(1, tokens),
            step(2, r#""type":"GENERIC","content":"a tool ran""#),
            step(3, tokens),
            step(4, &tokens.replace(":6", ":null")),
        ];
        let said = lines.join("\n");
        let found = read(Shape::Antigravity(true), "c-1", said.as_bytes(), 0).unwrap();
        assert_eq!((found.parts.len(), found.skipped), (1, 1));
        let part = &found.parts[0];
        assert_eq!((part.app, part.session), (App::AntigravityCli, hash("c-1")));
        assert_eq!(part.rows.len(), 2);
        assert!(part.rows.iter().all(|row| row.turn == hash("c-1/0")));
        let row = part.rows[0];
        // Cached tokens are beside the input here, not inside it.
        assert_eq!((row.input, row.read, row.output), (50, 900, 6));
    }
}
