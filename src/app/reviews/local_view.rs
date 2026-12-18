//! The Local section of the reviews pane: branches with no pull request
//! yet, the checks to pass before one is opened, and a CodeRabbit review
//! of a branch that runs only when the person asks for it.

use std::path::Path;

use iced::widget::{Column, button, column, row, text};
use iced::{Element, Length, Padding};

use crate::chat::Agent;
use crate::review::checks::{Outcome, counted_lines};
use crate::review::local::Branch;
use crate::review::marks::Subject;
use crate::review::rabbit;
use crate::review::repo::Repo;
use crate::review::rules::LARGE;
use crate::shell::layout::expand_home;
use crate::style::{self, Step, Tone, size, space};

use super::github::MAX_ROWS;
use super::{
    Message, Project, ReviewsMessage, ReviewsPane, Selected, heading, label, press, project_line,
    quiet, read_button, starts, well,
};

/// The most lines of a diff that are drawn.
const DIFF_LINES: usize = 400;

/// What sending a branch for review does, said before the first one in a
/// project.
pub const SENDS: &str = "This sends the branch's diff to CodeRabbit's service and uses one review. Nothing else leaves this Mac.";

/// What a row says after the branch, each with the colour of its meaning.
pub fn notes(branch: &Branch) -> Vec<(String, Tone)> {
    let mut notes = vec![(format!("{} ahead", branch.ahead), Tone::Muted)];
    if branch.behind > 0 {
        notes.push((format!("{} behind", branch.behind), Tone::Wait));
    }
    let files = branch.files.len();
    notes.push((
        format!("{files} {}", if files == 1 { "file" } else { "files" }),
        Tone::Muted,
    ));
    notes.push((
        format!("+{} -{}", branch.added(), branch.removed()),
        Tone::Muted,
    ));
    let counted = counted_lines(&branch.files);
    if counted > LARGE {
        notes.push((format!("{counted} lines, over {LARGE}"), Tone::Bad));
    }
    match branch.dirty {
        Some(0) => {}
        Some(paths) => notes.push((format!("{paths} unsaved"), Tone::Wait)),
        None => notes.push((String::from("not checked out"), Tone::Muted)),
    }
    notes
}

fn row_of<'a>(
    id: u64,
    folder: &str,
    branch: &'a Branch,
    selected: bool,
    progress: Option<(String, Tone)>,
) -> Element<'a, Message> {
    let place = branch
        .worktree
        .as_deref()
        .map(|tree| style::tilde(Path::new(tree)));
    let mut line = row![
        text(branch.name.as_str())
            .size(size::MONO)
            .font(style::mono()),
        quiet(place.unwrap_or_default())
            .width(Length::Fill)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(space::L)
    .align_y(iced::Alignment::Center);
    for (note, tone) in notes(branch).into_iter().chain(progress) {
        line = line.push(text(note).size(size::META).style(style::toned(tone)));
    }
    let this = Selected::Branch(folder.to_string(), branch.name.clone());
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

/// The checks to pass before a pull request, each with what failed it.
pub fn outcomes<'a>(checks: &'a [Outcome], mut body: Column<'a, Message>) -> Column<'a, Message> {
    body = body.push(quiet("Before a pull request"));
    for outcome in checks {
        let (step, word) = if outcome.passed {
            (Step::Done, "passed")
        } else {
            (Step::Failed, "failed")
        };
        let line = row![style::dot(step), label(outcome.name), quiet(word)]
            .spacing(space::M)
            .align_y(iced::Alignment::Center);
        body = body.push(line);
        for note in outcome
            .notes
            .iter()
            .filter(|_| !outcome.passed || outcome.name == "Size")
        {
            body = body.push(quiet(format!("     {note}")));
        }
    }
    body
}

/// The changed files, each with a way to read its diff here.
fn files<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    branch: &'a Branch,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    body = body.push(quiet(format!("Changed files, against {}", branch.base)));
    for file in &branch.files {
        let shown = pane.diff.as_ref().filter(|(path, _)| *path == file.path);
        let counts = match file.lines {
            Some((added, removed)) => format!("+{added} -{removed}"),
            None => String::from("binary"),
        };
        let toggle = button(
            quiet(if shown.is_some() {
                "Hide diff"
            } else {
                "Open diff"
            })
            .style(style::inherit),
        )
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::quiet)
        .on_press(Message::Reviews(
            id,
            ReviewsMessage::ShowDiff(file.path.clone()),
        ));
        let line = row![
            text(file.path.as_str())
                .size(size::MONO)
                .font(style::mono())
                .width(Length::Fill),
            quiet(counts),
            toggle
        ]
        .spacing(space::L)
        .align_y(iced::Alignment::Center);
        body = body.push(line);
        match shown.map(|(_, diff)| diff) {
            Some(Some(Ok(diff))) => {
                let total = diff.lines().count();
                if total > DIFF_LINES {
                    body = body.push(quiet(format!("The first {DIFF_LINES} of {total} lines.")));
                }
                let end = diff
                    .match_indices('\n')
                    .nth(DIFF_LINES - 1)
                    .map_or(diff.len(), |(at, _)| at);
                body = body.push(style::code_block(&diff[..end], false));
            }
            Some(Some(Err(error))) => {
                body = body.push(label(format!("git did not show it: {error}")).style(style::bad))
            }
            Some(None) | None => {}
        }
    }
    body
}

/// The local CodeRabbit review: what is left, the button, and what the
/// last review found.
fn review<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    branch: &'a Branch,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    body = body.push(quiet("CodeRabbit, before a pull request"));
    let usage = match &pane.usage {
        Some((Ok(line), at)) => format!("{line} · read at {at}"),
        Some((Err(error), _)) => format!("Reviews left: not read ({error})"),
        None => String::from("Reviews left: reading..."),
    };
    let running = pane
        .reviewing
        .as_ref()
        .is_some_and(|(of, _)| pane.selected.as_ref() == Some(of));
    let act = if running {
        press("Stop", id, ReviewsMessage::Stop)
    } else if pane.confirming {
        press(
            "Send the diff and review",
            id,
            ReviewsMessage::ConfirmReview,
        )
    } else if pane.reviewing.is_some() || branch.ahead == 0 || branch.worktree.is_none() {
        button(label("Review locally").style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::secondary)
    } else {
        press("Review locally", id, ReviewsMessage::Review)
    };
    body = body.push(
        row![act, quiet(usage)]
            .spacing(space::L)
            .align_y(iced::Alignment::Center),
    );
    if pane.confirming {
        body = body.push(label(SENDS));
    }
    if branch.worktree.is_none() {
        body = body.push(quiet("Check the branch out in a worktree to review it: the tool reviews a folder's own branch."));
    }
    if running {
        body = body.push(quiet(
            "Reviewing. It usually takes 2 to 6 minutes and can take 15.",
        ));
    }
    if let Some(why) = pane.refused.as_ref().or(pane.review_error.as_ref()) {
        body = body.push(label(why.as_str()).style(style::bad));
    }
    let Some(stored) = pane.stored() else {
        return body;
    };
    let short: String = stored.head.chars().take(7).collect();
    let stale = stored.head != branch.head;
    let mut said = format!(
        "{} found at {} on commit {short}",
        rabbit::count(stored.findings.len()),
        stored.at
    );
    if stale {
        said.push_str(" · stale: the branch has moved since");
    }
    body = body.push(label(said).style(style::toned(if stale { Tone::Wait } else { Tone::Muted })));
    for (path, findings) in rabbit::by_file(&stored.findings) {
        body = body.push(text(path).size(size::MONO).font(style::mono()));
        for finding in findings {
            let line = finding
                .line
                .map_or_else(String::new, |line| format!("line {line} · "));
            body = body.push(label(format!(
                "•  {line}{}: {}",
                finding.severity, finding.text
            )));
        }
    }
    body
}

fn details<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    (branch, repo): (&'a Branch, Option<&Repo>),
    available: &[Agent],
) -> Element<'a, Message> {
    let mut body = column![].spacing(space::M);
    match &pane.detail {
        None => body = body.push(quiet("Reading the branch...")),
        Some(Err(error)) => {
            body = body.push(label(format!("git did not answer: {error}")).style(style::bad))
        }
        Some(Ok(detail)) => {
            body = body.push(quiet("Commits, newest first"));
            for commit in &detail.commits {
                let short: String = commit.hash.chars().take(7).collect();
                let line = row![
                    text(short)
                        .size(size::MONO)
                        .font(style::mono())
                        .style(style::muted),
                    label(commit.subject.as_str())
                ];
                body = body.push(line.spacing(space::L));
            }
            body = outcomes(&detail.checks, body);
        }
    }
    body = super::ship_view::steps(id, branch, repo, body);
    body = files(pane, id, branch, body);
    body = review(pane, id, branch, body);
    body = body.push(press(
        "Copy branch name",
        id,
        ReviewsMessage::Copy(branch.name.clone()),
    ));
    if pane
        .stored()
        .is_some_and(|stored| !stored.findings.is_empty())
    {
        body = body.push(starts(
            id,
            available,
            "The chat opens beside in this branch's folder, read only, with the findings typed in. You send it.",
        ));
    }
    well(body)
}

fn project<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    project: &'a Project,
    available: &[Agent],
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let branches = match &project.branches {
        Ok(branches) => branches,
        Err(error) => {
            body = body.push(project_line(project, String::new()));
            return body.push(label(format!("git did not answer: {error}")).style(style::bad));
        }
    };
    let home = style::tilde(&expand_home(&project.folder));
    body = body.push(project_line(project, home));
    // Once GitHub has answered, a branch that an open pull request comes
    // from is that pull request's row below, not local work.
    let listing = project.pulls.as_ref().and_then(|pulls| pulls.as_ref().ok());
    let number_of = |branch: &Branch| {
        let pulls = listing.map(|listing| listing.pulls.iter());
        pulls?
            .find(|pull| pull.head == branch.name)
            .map(|pull| pull.number)
    };
    let local: Vec<&Branch> = branches
        .iter()
        .filter(|branch| number_of(branch).is_none())
        .collect();
    if local.is_empty() {
        body = body.push(quiet(
            "No branch without a pull request is ahead of its base.",
        ));
    }
    for branch in local.iter().take(MAX_ROWS) {
        let selected = pane.selected
            == Some(Selected::Branch(
                project.folder.clone(),
                branch.name.clone(),
            ));
        let subject = Subject::Branch(project.folder.clone(), branch.name.clone());
        let progress = pane.progress(&subject, &branch.head);
        body = body.push(row_of(id, &project.folder, branch, selected, progress));
        if selected {
            body = body.push(details(pane, id, (branch, project.repo()), available));
        }
    }
    let (opened, hidden) = (
        branches.len() - local.len(),
        local.len().saturating_sub(MAX_ROWS),
    );
    if hidden > 0 {
        body = body.push(quiet(format!(
            "{hidden} more are not listed: the list stops at {MAX_ROWS}."
        )));
    }
    if opened > 0 {
        body = body.push(quiet(match opened {
            1 => String::from("1 more branch has an open pull request and is listed below."),
            _ => format!("{opened} more branches have an open pull request and are listed below."),
        }));
    }
    body
}

/// Adds the section to the pane's column. Only a project whose
/// repository may be read is listed here.
pub fn section<'a>(
    pane: &'a ReviewsPane,
    id: u64,
    available: &[Agent],
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    let read: Vec<&Project> = pane
        .projects
        .iter()
        .filter(|project| project.repo().is_some())
        .collect();
    if read.is_empty() {
        return body;
    }
    body = body.push(heading(
        "Local",
        String::from("ahead of its base, no network"),
    ));
    for each in read {
        body = project(pane, id, each, available, body);
    }
    body
}
