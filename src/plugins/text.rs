//! Untrusted text made safe to show, and to pass to a CLI.

/// A count with commas, as `2,599`.
pub fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Characters that draw nothing or turn text around: each is shown as its
/// code, so nothing in a name or description is hidden.
fn is_hidden(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F
        | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB | 0xE0000..=0xE007F | 0xE0100..=0xE01EF)
}

/// Untrusted text as one plain line: hidden characters shown as their
/// code, control characters and runs of space as one space, and no more
/// than `most` characters, the cut marked with an ellipsis.
pub fn plain(text: &str, most: usize) -> String {
    let mut shown = String::new();
    for c in text.chars() {
        if is_hidden(c) {
            shown.push_str(&format!("[U+{:04X}]", c as u32));
        } else if c.is_control() || c.is_whitespace() {
            if !shown.ends_with(' ') {
                shown.push(' ');
            }
        } else {
            shown.push(c);
        }
    }
    let shown = shown.trim();
    match shown.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &shown[..at]),
        None => shown.to_string(),
    }
}

/// A plugin id as one argument to a CLI, or why it may not be one. It must
/// start with a letter or digit, so no CLI reads it as a flag, and hold
/// only letters, digits and `. _ - @ / : +`.
pub fn argument(id: &str) -> Result<&str, String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "._-@/:+".contains(c);
    let starts = id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if id.len() > 128 || !starts || !id.chars().all(allowed) || id.contains("..") {
        return Err(format!(
            "The name {} cannot be passed to a CLI safely, so this page will not act on it.",
            plain(id, super::NAME_MOST)
        ));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_shown_and_long_text_is_cut() {
        assert_eq!(plain("tidy\u{200B}up", 80), "tidy[U+200B]up");
        // A right-to-left override would turn the rest of the line around.
        assert_eq!(plain("a\u{202E}gpj.exe", 80), "a[U+202E]gpj.exe");
        assert_eq!(plain("tag\u{E0041}", 80), "tag[U+E0041]");
        assert_eq!(plain("  two\n\tlines\u{7}  here ", 80), "two lines here");
        assert_eq!(plain("abcdef", 3), "abc…");
        assert_eq!(plain("héllo", 5), "héllo");
        assert_eq!(plain("", 5), "");
    }

    #[test]
    fn only_a_plain_name_may_be_passed_to_a_cli() {
        for safe in ["tidy", "demo-kit@demo-market", "app_2.0", "scope/name:1+x"] {
            assert_eq!(argument(safe), Ok(safe), "{safe}");
        }
        let long = "a".repeat(129);
        for unsafe_ in [
            "",
            "-rf",
            "--all",
            "--help",
            "@market",
            ".hidden",
            "two words",
            "a;b",
            "a$(x)",
            "a\nb",
            "a\u{202E}b",
            "../up",
            "a..b",
            "ünï",
            long.as_str(),
        ] {
            assert!(argument(unsafe_).is_err(), "{unsafe_:?}");
        }
        // The refusal shows the name plainly.
        let said = argument("-x\u{200B}").unwrap_err();
        assert!(said.contains("-x[U+200B]"), "{said}");
    }

    #[test]
    fn counts_have_commas() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(2599), "2,599");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
