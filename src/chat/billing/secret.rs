//! A key in memory, and the filter that keeps it out of text the app
//! shows or saves.

use std::borrow::Cow;

/// A key held in memory. It prints as hidden, so no log, error or saved
/// state can show it by accident, and its bytes are wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// A pasted key, trimmed. None when nothing usable is left.
    pub fn new(text: &str) -> Option<Self> {
        let key = text.trim();
        let usable = !key.is_empty() && !key.chars().any(char::is_whitespace);
        usable.then(|| Self(key.to_string()))
    }

    /// The key itself. Only the child environment, the Keychain and the
    /// key check may ask for it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The last four characters, the only part ever shown.
    pub fn ending(&self) -> String {
        let chars: Vec<char> = self.0.chars().collect();
        chars[chars.len().saturating_sub(4)..].iter().collect()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        let bytes = std::mem::take(&mut self.0).into_bytes();
        let mut bytes = std::mem::ManuallyDrop::new(bytes);
        for byte in bytes.iter_mut() {
            // SAFETY: the pointer comes from a live `&mut u8`.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        // SAFETY: the vector is the one taken above, dropped once here.
        unsafe { std::mem::ManuallyDrop::drop(&mut bytes) };
    }
}

/// What replaces a key, or a long piece of one, in text the app shows.
pub const HIDDEN: &str = "[API key hidden]";

/// The shortest run of a key's characters that counts as the key showing.
const SHOWN_RUN: usize = 8;

/// Text with every word that holds a run of the key's characters replaced.
/// A CLI may echo the key whole, cut or with a prefix of its own.
pub fn scrub<'a>(text: &'a str, key: &str) -> Cow<'a, str> {
    let key: Vec<char> = key.chars().collect();
    if key.len() < SHOWN_RUN {
        return Cow::Borrowed(text);
    }
    let runs: Vec<String> = key
        .windows(SHOWN_RUN)
        .map(|run| run.iter().collect())
        .collect();
    let shows = |word: &str| runs.iter().any(|run| word.contains(run.as_str()));
    let part_of_key = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if !shows(text) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        out.push_str(if shows(word) { HIDDEN } else { word });
        word.clear();
    };
    for c in text.chars() {
        if part_of_key(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "sk-test-0000-made-up-key-1234";

    #[test]
    fn a_key_never_prints() {
        let secret = Secret::new(&format!("  {KEY}\n")).unwrap();
        assert_eq!(secret.expose(), KEY);
        assert_eq!(format!("{secret:?}"), "Secret(hidden)");
        assert_eq!(secret.ending(), "1234");
        assert_eq!(
            Secret::new("ab").map(|key| key.ending()).as_deref(),
            Some("ab")
        );
        assert!(Secret::new("   ").is_none());
        assert!(Secret::new("two words").is_none());
    }

    #[test]
    fn echoed_keys_are_scrubbed_whole_or_cut() {
        let said = format!("Invalid API key: {KEY}. Check it.");
        assert_eq!(
            scrub(&said, KEY),
            format!("Invalid API key: {HIDDEN}. Check it.")
        );
        let cut = "key sk-test-0000-made-up... was refused";
        assert_eq!(scrub(cut, KEY), format!("key {HIDDEN}... was refused"));
        let json = format!(r#"{{"error":"bad key \"{KEY}\""}}"#);
        assert!(!scrub(&json, KEY).contains("made-up-key"));
        assert!(matches!(scrub("nothing here", KEY), Cow::Borrowed(_)));
        // The last four alone are not the key.
        assert_eq!(scrub("ends in 1234", KEY), "ends in 1234");
    }
}
