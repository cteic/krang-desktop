//! A program in a terminal asking for the person: the escape sequences
//! terminals use for a desktop notification, found in the raw output.
//!
//! `alacritty_terminal` parses everything else, and it reports a plain bell
//! (BEL) itself. It drops the notification sequences unread, so this scans
//! the same bytes for them before the parser sees them:
//!
//! | Sequence | From | Example |
//! | --- | --- | --- |
//! | OSC 9 | iTerm2 | `ESC ] 9 ; Build done BEL` |
//! | OSC 777 | rxvt-unicode | `ESC ] 777 ; notify ; Title ; Body BEL` |
//! | OSC 99 | kitty | `ESC ] 99 ; i=1:d=0 ; Title ESC \` |
//!
//! OSC 9 followed by a number and a semicolon is a ConEmu command, such as
//! `9;4` for progress or `9;9` for the folder, and is not a message.
//!
//! The text is untrusted: any program can print it. It is cleaned to one
//! short line and only ever drawn inside the app, marked as from the
//! terminal. It never reaches a banner, and nothing here answers the
//! program or runs anything.

/// The most bytes of one sequence kept. The rest is read past and dropped.
const MOST_BYTES: usize = 1024;
/// The longest line the app shows from a terminal, in characters.
pub const LINE_CHARS: usize = 80;

const BEL: u8 = 0x07;
const ESC: u8 = 0x1b;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

/// What a terminal asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// A plain bell.
    Bell,
    /// A notification sequence, with its text cleaned to one short line.
    /// The text may be empty.
    Message(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Plain output.
    Ground,
    /// An escape byte, at the end of the last read or before this byte.
    Escape,
    /// `ESC ]` and the digits of the command number so far.
    Number { value: u16, digits: u8 },
    /// Inside a sequence this scanner wants.
    Body(u16),
    /// An escape inside a body: a `\` next ends the sequence.
    BodyEscape(u16),
}

/// Finds notification sequences in output that arrives in pieces. A
/// sequence split across two reads is found all the same.
#[derive(Debug)]
pub struct Scanner {
    step: Step,
    body: Vec<u8>,
    /// A kitty title sent ahead of its body, by its id.
    held: Option<(String, String)>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self {
            step: Step::Ground,
            body: Vec::new(),
            held: None,
        }
    }
}

impl Scanner {
    /// Reads the next piece of output and calls `found` for each complete
    /// sequence in it.
    pub fn feed(&mut self, bytes: &[u8], mut found: impl FnMut(Call)) {
        let mut at = 0;
        while at < bytes.len() {
            match self.step {
                Step::Ground => match bytes[at..].iter().position(|&byte| byte == ESC) {
                    Some(offset) => {
                        at += offset + 1;
                        self.step = Step::Escape;
                    }
                    None => return,
                },
                Step::Escape => {
                    self.step = match bytes[at] {
                        b']' => Step::Number {
                            value: 0,
                            digits: 0,
                        },
                        ESC => Step::Escape,
                        _ => Step::Ground,
                    };
                    at += 1;
                }
                Step::Number { value, digits } => {
                    let byte = bytes[at];
                    at += 1;
                    self.step = match byte {
                        b'0'..=b'9' if digits < 4 => Step::Number {
                            value: value * 10 + u16::from(byte - b'0'),
                            digits: digits + 1,
                        },
                        b';' if digits > 0 && matches!(value, 9 | 99 | 777) => {
                            self.body.clear();
                            Step::Body(value)
                        }
                        ESC => Step::Escape,
                        _ => Step::Ground,
                    };
                }
                Step::Body(number) => {
                    let rest = &bytes[at..];
                    let end = rest
                        .iter()
                        .position(|&byte| matches!(byte, BEL | ESC | CAN | SUB));
                    let taken = &rest[..end.unwrap_or(rest.len())];
                    let room = MOST_BYTES.saturating_sub(self.body.len());
                    self.body.extend_from_slice(&taken[..taken.len().min(room)]);
                    let Some(end) = end else {
                        return;
                    };
                    at += end + 1;
                    match rest[end] {
                        BEL => self.finish(number, &mut found),
                        ESC => self.step = Step::BodyEscape(number),
                        _ => self.step = Step::Ground,
                    }
                }
                Step::BodyEscape(number) => {
                    if bytes[at] == b'\\' {
                        at += 1;
                        self.finish(number, &mut found);
                    } else {
                        // An escape that is not a string terminator ends
                        // the sequence unfinished. The byte starts afresh.
                        self.step = Step::Escape;
                    }
                }
            }
        }
    }

    fn finish(&mut self, number: u16, found: &mut impl FnMut(Call)) {
        self.step = Step::Ground;
        let body = std::mem::take(&mut self.body);
        let text = String::from_utf8_lossy(&body);
        let said = match number {
            9 => iterm(&text),
            777 => rxvt(&text),
            _ => self.kitty(&text),
        };
        if let Some(said) = said {
            found(Call::Message(clean(&said)));
        }
    }

    /// OSC 99: `metadata;payload`. Only a title or a body counts. A chunk
    /// with `d=0` is held until the chunk that completes it.
    fn kitty(&mut self, text: &str) -> Option<String> {
        let (metadata, payload) = text.split_once(';')?;
        let mut id = String::new();
        let (mut done, mut base64, mut kind) = (true, false, "title");
        for pair in metadata.split(':') {
            match pair.split_once('=') {
                Some(("i", value)) => id = value.chars().take(64).collect(),
                Some(("d", value)) => done = value != "0",
                Some(("e", value)) => base64 = value == "1",
                Some(("p", value)) => kind = value,
                _ => {}
            }
        }
        if !matches!(kind, "title" | "body") {
            return None;
        }
        let payload = match base64 {
            true => String::from_utf8_lossy(&decode_base64(payload)?).into_owned(),
            false => payload.to_string(),
        };
        let held = match self.held.take() {
            Some((held_id, held)) if held_id == id => held,
            _ => String::new(),
        };
        let joined = match (held.is_empty(), payload.is_empty()) {
            (true, _) => payload,
            (false, true) => held,
            (false, false) => format!("{held}: {payload}"),
        };
        if done {
            return Some(joined);
        }
        let kept: String = joined.chars().take(MOST_BYTES).collect();
        self.held = Some((id, kept));
        None
    }
}

/// OSC 9. A number then a semicolon, or a number alone, is a ConEmu
/// command such as progress, not a message.
fn iterm(text: &str) -> Option<String> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let command = digits > 0 && matches!(text.as_bytes().get(digits), None | Some(b';'));
    (!command).then(|| text.to_string())
}

/// OSC 777: only `notify;title;body` is a message.
fn rxvt(text: &str) -> Option<String> {
    let mut parts = text.splitn(3, ';');
    if parts.next() != Some("notify") {
        return None;
    }
    let title = parts.next().unwrap_or_default().trim();
    let body = parts.next().unwrap_or_default().trim();
    Some(match (title.is_empty(), body.is_empty()) {
        (_, true) => title.to_string(),
        (true, false) => body.to_string(),
        (false, false) => format!("{title}: {body}"),
    })
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |byte: u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0u8);
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            break;
        }
        bits = (bits << 6) | u32::from(value(byte)?);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

/// Characters that are not drawn but change how text reads: controls,
/// marks that reorder text, and invisible joiners and tags.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{FEFF}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}')
}

/// One short line that is safe to draw: no control or hidden characters,
/// one space between words, at most [`LINE_CHARS`] characters.
pub fn clean(text: &str) -> String {
    let shown: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden(*c))
        .collect();
    let line = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LINE_CHARS {
        return line;
    }
    let cut: String = line.chars().take(LINE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls(pieces: &[&[u8]]) -> Vec<Call> {
        let mut scanner = Scanner::default();
        let mut found = Vec::new();
        for piece in pieces {
            scanner.feed(piece, |call| found.push(call));
        }
        found
    }

    fn said(text: &str) -> Call {
        Call::Message(String::from(text))
    }

    #[test]
    fn each_notification_sequence_is_found() {
        assert_eq!(calls(&[b"ok\x1b]9;Build done\x07$ "]), [said("Build done")]);
        assert_eq!(
            calls(&[b"\x1b]777;notify;Claude Code;Waiting for input\x1b\\"]),
            [said("Claude Code: Waiting for input")]
        );
        assert_eq!(
            calls(&[b"\x1b]99;;Tests passed\x1b\\"]),
            [said("Tests passed")]
        );
        // kitty: a title held for its body, then base64.
        assert_eq!(
            calls(&[
                b"\x1b]99;i=7:d=0;Deploy\x1b\\",
                b"\x1b]99;i=7:p=body;needs a yes\x1b\\"
            ]),
            [said("Deploy: needs a yes")]
        );
        assert_eq!(calls(&[b"\x1b]99;e=1;SGVsbG8=\x07"]), [said("Hello")]);
    }

    #[test]
    fn a_sequence_split_across_reads_is_found_once() {
        let whole: &[u8] = b"x\x1b]777;notify;Codex;Approve the patch\x1b\\y";
        for cut in 0..=whole.len() {
            let (first, second) = whole.split_at(cut);
            assert_eq!(
                calls(&[first, second]),
                [said("Codex: Approve the patch")],
                "cut at {cut}"
            );
        }
        // One byte at a time.
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(calls(&bytes).len(), 1);
    }

    #[test]
    fn other_sequences_and_progress_are_not_messages() {
        for quiet in [
            &b"\x1b]0;my title\x07"[..],
            b"\x1b]2;vim\x1b\\",
            b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\",
            b"\x1b]9;4;1;50\x07",
            b"\x1b]9;9;/Users/demo\x07",
            b"\x1b]9;4\x07",
            b"\x1b]777;preexec\x07",
            b"\x1b]99;p=close;\x1b\\",
            b"\x1b]99;p=?;\x1b\\",
            b"\x1b[31mred\x1b[0m\x07",
            b"\x1b]99;e=1;***\x07",
        ] {
            assert_eq!(calls(&[quiet]), [], "{quiet:?}");
        }
        // A message that starts with a number is still a message.
        assert_eq!(
            calls(&[b"\x1b]9;3 tests failed\x07"]),
            [said("3 tests failed")]
        );
    }

    #[test]
    fn an_unfinished_sequence_is_dropped_and_the_next_one_found() {
        assert_eq!(
            calls(&[b"\x1b]9;half", b"\x18 then \x1b]9;whole\x07"]),
            [said("whole")]
        );
        assert_eq!(calls(&[b"\x1b]9;half\x1b]9;next\x07"]), [said("next")]);
    }

    #[test]
    fn a_long_sequence_is_kept_short() {
        let mut long = b"\x1b]9;".to_vec();
        long.extend(std::iter::repeat_n(b'a', 1_000_000));
        long.push(BEL);
        let found = calls(&[&long]);
        let [Call::Message(text)] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(text.chars().count(), LINE_CHARS);
    }

    #[test]
    fn text_that_hides_or_reorders_is_cleaned() {
        assert_eq!(
            clean("ok\u{202E}gnp.exe\u{200B}\n\tdone\x1b[31m"),
            "okgnp.exe done[31m"
        );
        assert_eq!(clean("  two\r\nlines  "), "two lines");
        assert_eq!(clean("tag\u{E0041}s"), "tags");
    }
}
