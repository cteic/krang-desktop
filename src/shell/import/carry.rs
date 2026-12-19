//! The draft that carries an imported chat on in a new chat: a short
//! summary built from the text, with a link to the original. No model is
//! asked, and the whole history is never sent.

use super::{Origin, day_month_year, imported_from};
use crate::chat::transcript::{Item, Transcript};

/// How much of the first question the draft quotes, in characters.
pub const FIRST_LIMIT: usize = 400;
/// How much of the last answer the draft quotes, in characters.
pub const LAST_LIMIT: usize = 600;

/// The link that opens a chat in the history by its id.
pub const LINK_SCHEME: &str = "krang-chat:";

/// The draft for a new chat that carries on from `transcript`, an
/// imported chat kept in the history as `chat`.
pub fn summary(
    title: &str,
    chat: &str,
    origin: &Origin,
    created: u64,
    updated: u64,
    transcript: &Transcript,
) -> String {
    let said = |want_user: bool| {
        transcript.items.iter().filter_map(move |item| match item {
            Item::User { text } if want_user => Some(text.as_str()),
            Item::Assistant { text, .. } if !want_user => Some(text.as_str()),
            _ => None,
        })
    };
    let first = said(true).next();
    let last = said(false).next_back();
    let messages = transcript
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                Item::User { .. } | Item::Assistant { .. } | Item::Note { .. }
            )
        })
        .count();
    let dates = match (day_month_year(created), day_month_year(updated)) {
        (from, to) if from == to => from,
        (from, to) => format!("{from} to {to}"),
    };
    let mut draft = format!(
        "Carrying on from an earlier chat: [{title}]({LINK_SCHEME}{chat}). {}, {dates}, {messages} {}.\n",
        imported_from(origin.source, created),
        if messages == 1 { "message" } else { "messages" },
    );
    if let Some(first) = first {
        draft.push_str(&format!(
            "\nWhat I asked first:\n{}\n",
            quote(first, FIRST_LIMIT)
        ));
    }
    if let Some(last) = last {
        draft.push_str(&format!(
            "\nThe last answer:\n{}\n",
            quote(last, LAST_LIMIT)
        ));
    }
    draft.push('\n');
    draft
}

/// Text as a Markdown quote, cut at a word to about `limit` characters.
fn quote(text: &str, limit: usize) -> String {
    let text = text.trim();
    let cut = match text.char_indices().nth(limit) {
        None => text.to_string(),
        Some((at, _)) => {
            let head = &text[..at];
            let head = match head.rfind(char::is_whitespace) {
                Some(space) if space >= at / 2 => &head[..space],
                _ => head,
            };
            format!("{}…", head.trim_end())
        }
    };
    cut.lines()
        .map(|line| match line.trim_end() {
            "" => String::from(">"),
            line => format!("> {line}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::import::Source;

    fn transcript(items: Vec<Item>) -> Transcript {
        Transcript {
            items,
            ..Transcript::default()
        }
    }

    fn reply(text: &str) -> Item {
        Item::Assistant {
            text: text.into(),
            streaming: false,
            unconfirmed: false,
            stopped: false,
        }
    }

    #[test]
    fn the_draft_quotes_the_first_question_and_the_last_answer_only() {
        let origin = Origin {
            source: Source::ChatgptPersonal,
            id: String::from("x"),
            path: String::new(),
            noise: false,
            began: 0,
        };
        let chat = transcript(vec![
            Item::User {
                text: String::from("First question?"),
            },
            reply("A middle answer that is never sent."),
            Item::User {
                text: String::from("A middle question that is never sent."),
            },
            reply("Last answer.\n\nWith a second paragraph."),
        ]);
        let draft = summary(
            "Draught",
            "imp-x",
            &origin,
            1_772_650_800,
            1_772_737_200,
            &chat,
        );
        assert_eq!(
            draft,
            "Carrying on from an earlier chat: [Draught](krang-chat:imp-x). Imported from ChatGPT, Mar 2026, 4 Mar 2026 to 5 Mar 2026, 4 messages.\n\
             \nWhat I asked first:\n> First question?\n\
             \nThe last answer:\n> Last answer.\n>\n> With a second paragraph.\n\n"
        );
        assert!(!draft.contains("never sent"));
    }

    #[test]
    fn a_long_message_is_cut_at_a_word() {
        let long = "word ".repeat(200);
        let quoted = quote(&long, FIRST_LIMIT);
        assert!(quoted.chars().count() <= FIRST_LIMIT + 3);
        assert!(quoted.ends_with("word…"));
    }
}
