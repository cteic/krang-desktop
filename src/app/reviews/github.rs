//! The GitHub section of the reviews pane: each project's open pull
//! requests, by stack, and the details of the open one.

use iced::widget::{Column, Space, button, column, container, row, text};
use iced::{Element, Length, Padding};

use crate::chat::Agent;
use crate::review::Pull;
use crate::review::gh::Listing;
use crate::review::marks::Subject;
use crate::review::repo::Source;
use crate::review::rules::{self, Ci, Placed};
use crate::style::{self, Step, Tone, measure, size, space};

use super::{
    Message, Project, ReviewsMessage, ReviewsPane, Selected, heading, label, press, project_line,
    quiet, read_button, starts, well,
};

/// The most rows listed for one repository. The pane says when it stops.
pub const MAX_ROWS: usize = 150;

/// What a row says after the title, each with the colour of its meaning.
pub fn notes(pull: &Pull) -> Vec<(String, Tone)> {
    let mut notes = vec![(
        String::from(if pull.draft { "draft" } else { "ready" }),
        Tone::Muted,
    )];
    notes.push(match rules::ci(pull) {
        Ci::None => (String::from("no checks"), Tone::Muted),
        Ci::Passed => (String::from("checks passed"), Tone::Muted),
        Ci::Pending => (String::from("checks running"), Tone::Wait),
        Ci::Failed(names) => (format!("failed: {}", names.join(", ")), Tone::Bad),
    });
    let people = |count: usize| {
        if count == 1 {
            "1 person".to_string()
        } else {
            format!("{count} people")
        }
    };
    match rules::open_counts(pull) {
        (0, 0) => {}
        (rabbit, 0) => notes.push((format!("{rabbit} CodeRabbit"), Tone::Wait)),
        (0, humans) => notes.push((people(humans), Tone::Wait)),
        (rabbit, humans) => notes.push((
            format!("{rabbit} CodeRabbit, {}", people(humans)),
            Tone::Wait,
        )),
    }
    let lines = rules::changed(pull);
    notes.push(match rules::large(pull) {
        true => (format!("{lines} lines, over {}", rules::LARGE), Tone::Bad),
        false => (format!("{lines} lines"), Tone::Muted),
    });
    let flags = [
        (pull.conflicting, "conflicts", Tone::Bad),
        (pull.behind, "behind base", Tone::Wait),
        (
            rules::awaits_first_review(pull),
            "awaits first review",
            Tone::Muted,
        ),
        (rules::rereview_due(pull), "re-review due", Tone::Wait),
    ];
    notes.extend(
        flags
            .iter()
            .filter(|flag| flag.0)
            .map(|flag| (flag.1.to_string(), flag.2)),
    );
    notes
}

fn row_of<'a>(
    id: u64,
    slug: &str,
    placed: &Placed<'a>,
    selected: bool,
    progress: Option<(String, Tone)>,
) -> Element<'a, Message> {
    let pull = placed.pull;
    let step = match rules::ci(pull) {
        Ci::None => Step::Quiet,
        Ci::Passed => Step::Done,
        Ci::Pending => Step::Running,
        Ci::Failed(_) => Step::Failed,
    };
    let mut line = row![].spacing(space::L).align_y(iced::Alignment::Center);
    if placed.depth > 0 {
        line = line.push(Space::new().width(measure::INDENT));
    }
    line = line.push(style::dot(step)).push(
        text(format!("#{}", pull.number))
            .size(size::MONO)
            .font(style::mono())
            .style(style::muted),
    );
    line = line.push(
        label(pull.title.as_str())
            .width(Length::Fill)
            .wrapping(text::Wrapping::None),
    );
    for (note, tone) in notes(pull).into_iter().chain(progress) {
        line = line.push(text(note).size(size::META).style(style::toned(tone)));
    }
    let this = Selected::Pull(slug.to_string(), pull.number);
    let select = ReviewsMessage::Select(this.clone());
    let open = button(line)
        .width(Length::Fill)
        .padding(Padding::from([space::S, space::M]))
        .style(style::list_row(selected))
        .on_press(Message::Reviews(id, select));
    row![open, read_button(id, this)]
        .spacing(space::S)
        .align_y(iced::Alignment::Center)
        .into()
}

/// The open pull request: what failed, each open thread under its file,
/// its stack, and what the person may do.
fn details<'a>(
    id: u64,
    listing: &'a Listing,
    pull: &'a Pull,
    available: &[Agent],
) -> Element<'a, Message> {
    let mut body = column![].spacing(space::M);
    body = body.push(quiet(format!(
        "{} into {} · updated {}",
        pull.head,
        pull.base,
        pull.updated.replace('T', " ").trim_end_matches('Z')
    )));
    let stack = rules::stack_of(&listing.pulls, pull.number);
    if let Some(line) = rules::stack_line(&stack, pull.number) {
        body = body.push(label(line));
    }
    if let Ci::Failed(names) = rules::ci(pull) {
        body = body.push(quiet("Failing checks"));
        for name in names {
            body = body.push(label(format!("•  {name}")).style(style::bad));
        }
    }
    let files = rules::by_file(pull);
    if !files.is_empty() {
        body = body.push(quiet("Unresolved threads, by file"));
    }
    for (path, threads) in files {
        body = body.push(text(path).size(size::MONO).font(style::mono()));
        for thread in threads {
            let line = thread
                .line
                .map_or_else(String::new, |line| format!("line {line} · "));
            let words = thread.excerpt.join(" / ");
            body = body.push(label(format!(
                "•  {line}{}: {words}",
                rules::author(thread)
            )));
        }
    }
    if pull.thread_count > pull.threads.len() {
        body = body.push(quiet(format!(
            "Only the first {} of {} threads were read.",
            pull.threads.len(),
            pull.thread_count
        )));
    }
    if rules::rereview_due(pull) {
        body = body.push(quiet(
            "The newest commit is dated after the newest review, so a re-review is due.",
        ));
    }
    let acts = row![
        press("Open on GitHub", id, ReviewsMessage::Open(pull.url.clone())),
        press(
            "Copy branch name",
            id,
            ReviewsMessage::Copy(pull.head.clone())
        ),
    ]
    .spacing(space::M);
    body = body.push(acts).push(starts(
        id,
        available,
        "The chat opens beside, read only, with the failing checks and threads typed in. You send it. Nothing here writes to GitHub.",
    ));
    well(body)
}

fn project<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    project: &'a Project,
    available: &[Agent],
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let listing = match (&project.source, &project.pulls) {
        (Source::Outside, _) => {
            return body.push(project_line(
                project,
                String::from("not shown: outside your two namespaces"),
            ));
        }
        (Source::NoRemote, _) => {
            return body.push(project_line(
                project,
                String::from("not shown: no origin remote"),
            ));
        }
        (_, None) => return body.push(project_line(project, String::from("reading..."))),
        (_, Some(Err(error))) => {
            body = body.push(project_line(project, String::new()));
            return body.push(
                container(label(format!("GitHub did not answer: {error}")))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        }
        (_, Some(Ok(listing))) => listing,
    };
    let slug = project.repo().map(|repo| repo.slug()).unwrap_or_default();
    let rows: Vec<Placed> = rules::stacked(&listing.pulls)
        .into_iter()
        .filter(|placed| pane.filter.keeps(placed.pull))
        .collect();
    let mut note = format!("{} open", listing.total);
    if listing.total > listing.pulls.len() {
        note = format!(
            "{} open, the oldest {} read",
            listing.total,
            listing.pulls.len()
        );
    }
    body = body.push(project_line(project, note));
    if rows.is_empty() {
        body = body.push(quiet(match listing.pulls.is_empty() {
            true => "No open pull requests.",
            false => "None under this filter.",
        }));
    }
    let hidden = rows.len().saturating_sub(MAX_ROWS);
    for placed in rows.iter().take(MAX_ROWS) {
        let selected = pane.selected == Some(Selected::Pull(slug.clone(), placed.pull.number));
        let subject = Subject::Pull(slug.clone(), placed.pull.number);
        let progress = pane.progress(&subject, &placed.pull.head_commit);
        body = body.push(row_of(id, &slug, placed, selected, progress));
        if selected {
            body = body.push(details(id, listing, placed.pull, available));
        }
    }
    if hidden > 0 {
        body = body.push(quiet(format!(
            "{hidden} more are not listed: the list stops at {MAX_ROWS}. Use a filter."
        )));
    }
    body
}

/// Adds the section to the pane's column.
pub fn section<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    available: &[Agent],
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    if pane.projects.is_empty() {
        return body;
    }
    let waiting = pane
        .pulls()
        .filter(|pull| rules::awaits_first_review(pull))
        .count();
    let due = pane
        .pulls()
        .filter(|pull| rules::rereview_due(pull))
        .count();
    let note = format!("{waiting} ready and waiting for a first review · {due} due a re-review");
    body = body.push(heading("GitHub", note));
    for each in &pane.projects {
        body = project(pane, id, each, available, body);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::tests::pulls;

    #[test]
    fn a_row_says_what_state_the_pull_request_is_in() {
        let pulls = pulls();
        let said =
            |pull: &Pull| -> Vec<String> { notes(pull).into_iter().map(|note| note.0).collect() };
        assert_eq!(
            said(&pulls[0]),
            [
                "ready",
                "failed: lint, deploy preview",
                "1 CodeRabbit, 1 person",
                "134 lines",
                "behind base",
                "re-review due"
            ]
        );
        assert_eq!(
            said(&pulls[1]),
            ["draft", "no checks", "32 lines", "conflicts"]
        );
        let mut large = pulls[1].clone();
        (large.additions, large.draft, large.conflicting) = (500, false, false);
        assert_eq!(
            said(&large),
            [
                "ready",
                "no checks",
                "502 lines, over 400",
                "awaits first review"
            ]
        );
        assert!(notes(&large).contains(&("502 lines, over 400".to_string(), Tone::Bad)));
    }
}
