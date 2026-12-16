//! Searching the chat history by what was said: how a query is read, how
//! text is compared, and where in a message the words are.
//!
//! Case and accents do not matter: `Café`, `CAFE` and `cafe` are one word.
//! A query's words may come in any order. Words in double quotes are a
//! phrase and must come together. Everything here runs on this machine and
//! reads only what the app itself saved.

use std::ops::Range;

pub mod index;
pub mod scan;
#[cfg(test)]
mod search_tests;

/// The fewest letters a query must have before it is searched for.
pub const LEAST: usize = 2;

/// The base letter of a letter with an accent, for the Latin letters the
/// app is likely to see. Others are kept as they are.
fn plain(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// A mark that only adds an accent to the letter before it.
fn combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// Text made ready for comparing: lower case, no accents, and each run of
/// spaces and line breaks one space. `from` gives, for each byte of
/// `text`, where its character starts in the text it came from. It is
/// empty when the two are the same length byte for byte.
#[derive(Debug, Default)]
pub struct Folded {
    pub text: String,
    from: Vec<usize>,
}

impl Folded {
    pub fn new(text: &str) -> Self {
        let mut folded = Self::default();
        folded.fill(text);
        folded
    }

    /// Folds `text` into this one's buffers, so a scan of many messages
    /// does not allocate for each.
    pub fn fill(&mut self, text: &str) {
        self.fold(text, true);
    }

    /// [`Folded::fill`] for comparing only: [`Folded::origin`] is not
    /// asked afterwards, so where each byte came from is not kept.
    pub fn fill_plain(&mut self, text: &str) {
        self.fold(text, false);
    }

    fn fold(&mut self, text: &str, map: bool) {
        self.text.clear();
        self.from.clear();
        if text.is_ascii() {
            // Most of what is said: a byte at a time, with no lookups.
            let mut bytes = std::mem::take(&mut self.text).into_bytes();
            let mut space = false;
            for (at, &byte) in text.as_bytes().iter().enumerate() {
                let blank = matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
                if blank && space {
                    continue;
                }
                bytes.push(if blank {
                    b' '
                } else {
                    byte.to_ascii_lowercase()
                });
                space = blank;
                if map {
                    self.from.push(at);
                }
            }
            if bytes.len() == text.len() {
                self.from.clear();
            }
            self.text = String::from_utf8(bytes).unwrap_or_default();
            return;
        }
        let mut space = false;
        for (at, c) in text.char_indices() {
            if c.is_whitespace() {
                if !space {
                    self.text.push(' ');
                    if map {
                        self.from.push(at);
                    }
                }
                space = true;
                continue;
            }
            space = false;
            for lower in c.to_lowercase() {
                if combining(lower) {
                    continue;
                }
                let base = plain(lower);
                self.text.push(base);
                if map {
                    self.from.extend(std::iter::repeat_n(at, base.len_utf8()));
                }
            }
        }
    }

    /// Where bytes `range` of the folded text came from in `original`.
    pub fn origin(&self, original: &str, range: Range<usize>) -> Range<usize> {
        if self.from.is_empty() {
            return range;
        }
        let start = self
            .from
            .get(range.start)
            .copied()
            .unwrap_or(original.len());
        let end = match range
            .end
            .checked_sub(1)
            .and_then(|last| self.from.get(last))
        {
            Some(&last) => last + original[last..].chars().next().map_or(0, char::len_utf8),
            None => start,
        };
        start..end.max(start)
    }
}

/// Folds a short piece of text, such as a query word.
pub fn fold(text: &str) -> String {
    Folded::new(text).text
}

/// One part of a query: a word, or words that must come together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// Folded, see [`Folded`].
    pub text: String,
    pub phrase: bool,
}

/// A query as the search reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pub terms: Vec<Term>,
}

/// Why a query is not searched for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    Empty,
    /// Fewer than [`LEAST`] letters.
    TooShort,
}

impl Query {
    /// Reads what was typed. A word of one letter beside longer ones is
    /// left out, since it is in nearly every message. Quotes may be plain
    /// or curly. A quote left open runs to the end.
    pub fn parse(typed: &str) -> Result<Self, Unread> {
        let mut terms: Vec<Term> = Vec::new();
        let mut add = |part: &str, phrase: bool| {
            let text = fold(part.trim());
            let text = text.trim();
            let known = terms.iter().any(|term| term.text == text);
            if !text.is_empty() && !known {
                terms.push(Term {
                    text: String::from(text),
                    phrase: phrase && text.contains(' '),
                });
            }
        };
        let quote = |c: char| matches!(c, '"' | '“' | '”');
        for (index, part) in typed.split(quote).enumerate() {
            if index % 2 == 1 {
                add(part, true);
            } else {
                part.split_whitespace().for_each(|word| add(word, false));
            }
        }
        if terms.is_empty() {
            return Err(Unread::Empty);
        }
        let longest = terms.iter().map(|term| term.text.chars().count()).max();
        if longest.unwrap_or_default() < LEAST {
            return Err(Unread::TooShort);
        }
        if terms.len() > 1 {
            terms.retain(|term| term.text.chars().count() >= LEAST);
        }
        Ok(Self { terms })
    }

    /// Every place in `text` that one of the terms is, in order and not
    /// overlapping, as byte ranges of `text`.
    pub fn marks(&self, text: &str) -> Vec<Range<usize>> {
        let folded = Folded::new(text);
        let mut found: Vec<Range<usize>> = Vec::new();
        for term in &self.terms {
            let mut from = 0;
            while let Some(at) = folded.text[from..].find(&term.text) {
                let start = from + at;
                found.push(start..start + term.text.len());
                from = start + term.text.len();
            }
        }
        found.sort_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
        let mut marks: Vec<Range<usize>> = Vec::new();
        for range in found {
            match marks.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => marks.push(range),
            }
        }
        marks
            .into_iter()
            .map(|range| folded.origin(text, range))
            .collect()
    }
}

/// Whether the byte `at` of folded text starts a word.
pub fn word_start(folded: &str, at: usize) -> bool {
    folded[..at]
        .chars()
        .next_back()
        .is_none_or(|before| !before.is_alphanumeric())
}

/// Text cut into the parts a view draws: plain, or marked as matching.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Marked {
    pub parts: Vec<(String, bool)>,
}

impl Marked {
    /// `text` with `marks`, byte ranges of it, picked out.
    pub fn new(text: &str, marks: &[Range<usize>]) -> Self {
        let mut parts = Vec::new();
        let mut at = 0;
        for mark in marks {
            let mark = mark.start.max(at)..mark.end.min(text.len());
            if mark.start >= mark.end || !text.is_char_boundary(mark.start) {
                continue;
            }
            if mark.start > at {
                parts.push((String::from(&text[at..mark.start]), false));
            }
            parts.push((String::from(&text[mark.clone()]), true));
            at = mark.end;
        }
        if at < text.len() {
            parts.push((String::from(&text[at..]), false));
        }
        Self { parts }
    }

    /// The whole text, marks and all.
    pub fn plain(&self) -> String {
        self.parts.iter().map(|(part, _)| part.as_str()).collect()
    }

    /// What is marked, in order.
    pub fn marked(&self) -> Vec<&str> {
        let marked = self.parts.iter().filter(|(_, marked)| *marked);
        marked.map(|(part, _)| part.as_str()).collect()
    }
}

/// How many characters a result's line shows before the first match.
const BEFORE: usize = 40;
/// How many characters it shows in all.
const LINE: usize = 160;

/// One line of `text` around its first match, with the matches marked and
/// an ellipsis where it is cut.
pub fn snippet(text: &str, query: &Query) -> Marked {
    let marks = query.marks(text);
    let first = marks.first().map_or(0, |mark| mark.start);
    let before = text[..first].chars().count();
    let start_char = before.saturating_sub(BEFORE);
    let mut start = text
        .char_indices()
        .nth(start_char)
        .map_or(text.len(), |(at, _)| at);
    // A cut line starts at a whole word.
    if start > 0
        && let Some(space) = text[start..first.max(start)].find(char::is_whitespace)
    {
        start += space;
    }
    let end = text[start..]
        .char_indices()
        .nth(LINE)
        .map_or(text.len(), |(at, _)| start + at);
    let shifted: Vec<Range<usize>> = marks
        .iter()
        .filter(|mark| mark.end > start && mark.start < end)
        .map(|mark| mark.start.max(start) - start..mark.end.min(end) - start)
        .collect();
    let mut marked = Marked::new(&text[start..end], &shifted);
    // One line: line breaks and runs of spaces become one space.
    let mut space = false;
    for (part, _) in &mut marked.parts {
        let mut flat = String::with_capacity(part.len());
        for c in part.chars() {
            if c.is_whitespace() {
                if !space {
                    flat.push(' ');
                }
                space = true;
            } else {
                flat.push(c);
                space = false;
            }
        }
        *part = flat;
    }
    marked.parts.retain(|(part, _)| !part.is_empty());
    if let Some((first, _)) = marked.parts.first_mut() {
        let trimmed = first.trim_start().len();
        first.replace_range(..first.len() - trimmed, if start > 0 { "…" } else { "" });
    }
    if let Some((last, _)) = marked.parts.last_mut() {
        last.truncate(last.trim_end().len());
        if end < text.len() {
            last.push('…');
        }
    }
    marked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(typed: &str) -> Vec<(String, bool)> {
        let query = Query::parse(typed).unwrap_or_default();
        query
            .terms
            .into_iter()
            .map(|t| (t.text, t.phrase))
            .collect()
    }

    #[test]
    fn case_accents_and_spaces_do_not_matter() {
        assert_eq!(fold("Café CRÈME"), "cafe creme");
        assert_eq!(fold("Łódź  na\n\tdworcu"), "lodz na dworcu");
        // A letter written as a base and a combining accent.
        assert_eq!(fold("Cafe\u{301}"), "cafe");
        assert_eq!(fold("PLAIN text"), "plain text");
        let text = "Der CAFÉ, then  the café";
        let query = Query::parse("cafe").unwrap_or_default();
        let marks = query.marks(text);
        let found: Vec<&str> = marks.iter().map(|mark| &text[mark.clone()]).collect();
        assert_eq!(found, ["CAFÉ", "café"]);
    }

    #[test]
    fn a_folded_range_maps_back_onto_the_original() {
        let text = "İİ x ÉCOLE\n\nnext";
        let folded = Folded::new(text);
        let at = folded.text.find("ecole").unwrap_or_default();
        let back = folded.origin(text, at..at + "ecole".len());
        assert_eq!(&text[back], "ÉCOLE");
        // Plain text with runs of spaces and line breaks maps back too.
        let text = "One\n\n  THE\tledger";
        let folded = Folded::new(text);
        assert_eq!(folded.text, "one the ledger");
        let back = folded.origin(text, 4..14);
        assert_eq!(&text[back], "THE\tledger");
        let mut plain = Folded::default();
        plain.fill_plain(text);
        assert_eq!(plain.text, folded.text);
    }

    #[test]
    fn words_in_any_order_quotes_for_a_phrase() {
        assert_eq!(
            terms("Ledger  IMPORT"),
            [("ledger".into(), false), ("import".into(), false)]
        );
        assert_eq!(
            terms("\"blank  Date\" rows"),
            [("blank date".into(), true), ("rows".into(), false)]
        );
        assert_eq!(terms("“nightly run”"), [("nightly run".into(), true)]);
        // A quoted single word is a word. A word given twice counts once.
        assert_eq!(terms("\"rows\" rows"), [("rows".into(), false)]);
        // One-letter words beside longer ones are left out.
        assert_eq!(terms("a bug"), [("bug".into(), false)]);
        // An open quote runs to the end.
        assert_eq!(terms("\"open quote"), [("open quote".into(), true)]);
    }

    #[test]
    fn a_short_or_empty_query_is_not_searched() {
        assert_eq!(Query::parse("   "), Err(Unread::Empty));
        assert_eq!(Query::parse("\"\""), Err(Unread::Empty));
        assert_eq!(Query::parse("x"), Err(Unread::TooShort));
        assert_eq!(Query::parse("a b"), Err(Unread::TooShort));
        assert!(Query::parse("ok").is_ok());
        assert!(Query::parse("é1").is_ok());
    }

    #[test]
    fn marks_join_where_terms_overlap() {
        let query = Query::parse("import importer").unwrap_or_default();
        let text = "The Importer imports";
        let marked = Marked::new(text, &query.marks(text));
        assert_eq!(marked.marked(), ["Importer", "import"]);
        assert_eq!(marked.plain(), text);
        let phrase = Query::parse("\"blank date\"").unwrap_or_default();
        let text = "rows with a BLANK\n  date are dropped, a blank is not";
        let marked = Marked::new(text, &phrase.marks(text));
        assert_eq!(marked.marked(), ["BLANK\n  date"]);
    }

    #[test]
    fn a_snippet_is_one_line_around_the_first_match() {
        let query = Query::parse("ledger").unwrap_or_default();
        let text = format!(
            "{}\nThe LEDGER table\nhas no index. {}",
            "word ".repeat(30),
            "tail ".repeat(60)
        );
        let line = snippet(&text, &query);
        let plain = line.plain();
        assert!(plain.starts_with('…') && plain.ends_with('…'), "{plain}");
        assert!(plain.starts_with("…word "), "{plain}");
        assert!(!plain.contains('\n') && !plain.contains("  "));
        assert_eq!(line.marked(), ["LEDGER"]);
        assert!(plain.chars().count() <= LINE + 2);
        let short = snippet("Fix the ledger", &query);
        assert_eq!(short.plain(), "Fix the ledger");
        assert_eq!(short.parts.last(), Some(&("ledger".into(), true)));
    }
}
