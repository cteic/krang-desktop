//! Which key Claude Code says it used, and what to do about it.

use super::Billing;

/// The values of `apiKeySource` in Claude Code's init event, as its own
/// schema lists them (read from the bundled code of 2.1.348). `none` covers
/// a subscription login, a bearer token and a cloud provider.
pub const KEY_SOURCES: [&str; 3] = ["ANTHROPIC_API_KEY", "apiKeyHelper", "/login managed key"];

/// The `apiKeySource` of a Claude Code init line, when the line is one.
pub fn key_source(line: &str) -> Option<String> {
    if !line.contains("\"init\"") {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let init = value.get("type")?.as_str() == Some("system")
        && value.get("subtype")?.as_str() == Some("init");
    init.then(|| value.get("apiKeySource")?.as_str().map(String::from))
        .flatten()
}

/// What to do about the key source a run reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Fine,
    /// Stop the run now, and say why.
    Stop(String),
    /// Let it run, and keep this line in the chat.
    Note(String),
}

pub fn judge(billing: Billing, source: &str) -> Verdict {
    let known = source == "none" || KEY_SOURCES.contains(&source);
    match (billing, source) {
        (_, source) if !known => Verdict::Note(format!(
            "Claude Code said its key came from \"{source}\", which this app does not know. The turn went on."
        )),
        (Billing::Login, "none") | (Billing::Key, "ANTHROPIC_API_KEY") => Verdict::Fine,
        (Billing::Login, source) => Verdict::Stop(format!(
            "Stopped: Claude Code was about to bill an API key ({source}), and this chat is set to use your login. Remove that key from Claude Code's own settings, or choose API key in Settings, under Billing."
        )),
        (Billing::Key, source) => Verdict::Note(format!(
            "Claude Code used {source}, not the key saved in this app."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_source_is_read_from_the_init_line_only() {
        let init = r#"{"type":"system","subtype":"init","session_id":"s-1","apiKeySource":"none"}"#;
        assert_eq!(key_source(init).as_deref(), Some("none"));
        let other = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"init"}]},"apiKeySource":"x"}"#;
        assert_eq!(key_source(other), None);
        assert_eq!(key_source(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(key_source("not json \"init\""), None);
    }

    #[test]
    fn a_key_reported_in_login_mode_stops_the_run() {
        assert_eq!(judge(Billing::Login, "none"), Verdict::Fine);
        assert_eq!(judge(Billing::Key, "ANTHROPIC_API_KEY"), Verdict::Fine);
        for source in KEY_SOURCES {
            assert!(
                matches!(judge(Billing::Login, source), Verdict::Stop(why) if why.contains(source)),
                "{source}"
            );
        }
        assert!(matches!(judge(Billing::Key, "none"), Verdict::Note(_)));
        // A value this app does not know is kept and the turn goes on.
        let unknown = judge(Billing::Login, "keyring");
        assert!(matches!(unknown, Verdict::Note(why) if why.contains("keyring")));
    }
}
