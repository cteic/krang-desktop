//! Posting a review to GitHub. It takes two presses: the first asks GitHub
//! how the pull request stands and shows exactly what would be posted,
//! where and as whom. Only that page has the button that posts, and no key
//! presses it.

use iced::Length;
use iced::widget::{Column, Space, container, row, text};

use crate::review::post::{Preview, Verdict};
use crate::style::diff::NOTE;
use crate::style::{self, size, space};

use super::super::{Message, label, quiet};

/// What the button that posts says it does.
fn post_words(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Comment => "Post this comment to GitHub",
        Verdict::Approve => "Approve on GitHub",
        Verdict::RequestChanges => "Request changes on GitHub",
    }
}

/// Exactly what will be posted, where, and as whom.
fn shown<'a>(preview: &'a Preview, mut body: Column<'a, Message>) -> Column<'a, Message> {
    let draft = preview.draft();
    let short: String = draft.head.chars().take(12).collect();
    body = body.push(
        text("This is what will be posted")
            .size(size::SUBTITLE)
            .font(style::ui_strong()),
    );
    let facts = [
        ("As", preview.viewer().to_string()),
        ("Kind", draft.verdict.label().to_string()),
        (
            "On",
            format!(
                "{} #{} {}",
                draft.repo.slug(),
                draft.number,
                preview.title()
            ),
        ),
        ("Commit", short),
    ];
    for (name, value) in facts {
        body = body.push(
            row![
                container(quiet(name)).width(NOTE),
                label(value).width(Length::Fill)
            ]
            .spacing(space::M),
        );
    }
    let quoted = |words: &'a str| {
        container(text(words).size(size::BODY))
            .padding(space::L)
            .width(Length::Fill)
            .style(style::well(false))
    };
    body = match draft.body.is_empty() {
        true => body.push(quiet("With no words of its own.")),
        false => body.push(quoted(&draft.body)),
    };
    for note in &draft.notes {
        let side = if note.old { "old line" } else { "line" };
        body = body.push(quiet(format!("{}, {side} {}", note.path, note.line)).font(style::mono()));
        body = body.push(quoted(&note.text));
    }
    body.push(Space::new().height(space::S))
}
