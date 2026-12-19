//! How the list of worktrees looks: a row for each folder, and under the one
//! that was asked about, what would go or why it may not.

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

use crate::shell::worktree::State;
use crate::shell::worktree::removal::{InUse, Row, Size, space_words};
use crate::style::{self, size, space};

use super::{Message, Plan, Stage, WorktreesMessage, WorktreesPane, now};

/// How many of the person's own files the question names.
const NAMED: usize = 8;

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn meta<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

type Look = fn(&iced::Theme, button::Status) -> button::Style;

fn press<'a>(
    words: impl text::IntoFragment<'a>,
    look: Look,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(
        label(words)
            .style(style::inherit)
            .wrapping(text::Wrapping::None),
    )
    .padding(Padding::from([space::XS, space::L]))
    .style(look)
    .on_press_maybe(message)
    .into()
}

pub(super) fn size_of(size: Size) -> String {
    match size.partial {
        true => format!("at least {}", space_words(size.used)),
        false => space_words(size.used),
    }
}

fn many(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {more}"),
    }
}

/// How long ago something was, to the nearest whole unit under it.
pub(super) fn ago(then: u64, now: u64) -> String {
    let minutes = now.saturating_sub(then) / 60;
    match (minutes, minutes / 60, minutes / (24 * 60)) {
        (0, _, _) => String::from("just now"),
        (minutes, 0, _) => format!("{minutes} min ago"),
        (_, hours, 0) => format!("{hours} h ago"),
        (_, _, days) => format!("{} ago", many(days as usize, "day", "days")),
    }
}

/// What is known of a worktree in one line.
pub(super) fn facts(state: &State, now: u64) -> String {
    let mut facts = Vec::new();
    facts.push(match (state.unmerged, &state.base) {
        (Some(0), Some(base)) => format!("everything merged into {base}"),
        (Some(count), Some(base)) => {
            format!(
                "{} not merged into {base}",
                many(count, "commit", "commits")
            )
        }
        _ => String::from("no base branch to compare with"),
    });
    facts.push(match state.unsaved() {
        0 => String::from("no unsaved files"),
        count => many(count, "unsaved file", "unsaved files"),
    });
    facts.push(match (state.unpushed_commits, state.unmerged) {
        (0, Some(0)) => String::from("nothing to push"),
        (0, _) => String::from("pushed"),
        (count, _) => format!("{} not pushed", many(count, "commit", "commits")),
    });
    facts.extend(
        state
            .changed
            .map(|then| format!("changed {}", ago(then, now))),
    );
    facts.join(" · ")
}

impl WorktreesPane {
    pub fn view<'a>(&'a self, id: u64, in_use: &[InUse]) -> Element<'a, Message> {
        let send = move |message| Message::Worktrees(id, message);
        let refresh = (!self.loading && !self.busy()).then(|| send(WorktreesMessage::Refresh));
        let head = row![
            meta("Each worktree is a second folder of this project on its own branch. Nothing here is removed unless you click twice.")
                .width(Length::Fill),
            press("Refresh", style::quiet, refresh),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let mut body = column![head].spacing(space::M);
        if let Some(outcome) = &self.outcome {
            let mut line = row![label(outcome.words.as_str()).width(Length::Fill)]
                .spacing(space::M)
                .align_y(Alignment::Center);
            if let Some(branch) = &outcome.branch {
                let delete = send(WorktreesMessage::DeleteBranch(branch.clone()));
                line = line
                    .push(press(
                        format!("Delete the branch {}", style::clip_end(branch, 32)),
                        style::secondary,
                        Some(delete),
                    ))
                    .push(press(
                        "Keep the branch",
                        style::quiet,
                        Some(send(WorktreesMessage::KeepBranch)),
                    ));
            }
            let look: fn(&iced::Theme) -> container::Style = match outcome.failed {
                true => style::well_bad,
                false => style::notice,
            };
            body = body.push(
                container(line)
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(look),
            );
        }
        if let Some(error) = &self.error {
            body = body.push(
                container(label(format!("The worktrees could not be read: {error}")))
                    .padding(Padding::from([space::M, space::XL]))
                    .width(Length::Fill)
                    .style(style::well_bad),
            );
        }
        if self.rows.is_empty() && self.loading {
            body = body.push(meta("Reading the worktrees..."));
        }
        let now = now();
        for line in &self.rows {
            body = body.push(self.row(id, line, in_use, now));
        }
        if self.rows.len() == 1 && self.error.is_none() {
            body = body.push(meta(
                "No worktrees yet. Choose \"Its own copy\" in a new chat to make one.",
            ));
        }
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    fn row<'a>(
        &'a self,
        id: u64,
        line: &'a Row,
        in_use: &[InUse],
        now: u64,
    ) -> Element<'a, Message> {
        let path = &line.entry.path;
        let send = |message| (!self.busy()).then_some(Message::Worktrees(id, message));
        let name = match line.main {
            true => String::from("Project folder"),
            false => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let sizes = self.sizes.get(path);
        let sized = match sizes {
            _ if line.entry.prunable => String::new(),
            None => String::from("measuring"),
            Some(parts) => match parts.build {
                Some(build) => format!(
                    "{} build output + {} other",
                    size_of(build),
                    size_of(parts.rest)
                ),
                None => size_of(parts.rest),
            },
        };
        let top = row![
            label(name).font(style::ui_strong()),
            text(line.entry.branch.as_deref().unwrap_or("no branch"))
                .size(size::META)
                .font(style::mono())
                .style(style::muted)
                .width(Length::Fill),
            text(sized).size(size::META).font(style::mono()),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        let mut about = match &line.state {
            Ok(state) => facts(state, now),
            Err(why) => why.clone(),
        };
        if line.entry.locked {
            about.push_str(" · locked");
        }
        let open: Vec<&str> = in_use
            .iter()
            .filter(|used| used.folder.starts_with(path))
            .map(|used| used.what)
            .collect();
        for what in ["chat", "editor", "preview", "terminal"] {
            match open.iter().filter(|open| **open == what).count() {
                0 => {}
                count => {
                    about.push_str(&format!(
                        " · {} open in it",
                        many(count, what, &format!("{what}s"))
                    ));
                }
            }
        }
        let mut actions = row![
            column![
                text(style::tilde(path))
                    .size(size::META)
                    .font(style::mono())
                    .style(style::muted),
                meta(about),
            ]
            .spacing(space::XXS)
            .width(Length::Fill)
        ]
        .spacing(space::S)
        .align_y(Alignment::End);
        if sizes.is_some_and(|parts| parts.build.is_some()) {
            let ask = send(WorktreesMessage::AskClear(path.clone()));
            actions = actions.push(press("Clear build output...", style::quiet, ask));
        }
        if !line.main {
            let ask = send(WorktreesMessage::AskRemove(path.clone()));
            actions = actions.push(press("Remove...", style::secondary, ask));
        }
        container(
            column![top, actions]
                .push(self.asked(id, path))
                .spacing(space::XS),
        )
        .padding(Padding::from([space::M, space::XL]))
        .width(Length::Fill)
        .style(style::well(false))
        .into()
    }

    /// What stands under a row: the look under way, the question, the
    /// refusal, or the work being done.
    fn asked<'a>(&'a self, id: u64, path: &PathBuf) -> Option<Element<'a, Message>> {
        let words = match &self.stage {
            Stage::Looking(at) if at == path => {
                meta("Looking at what would go, and for programs that use it...").into()
            }
            Stage::Working(plan) if plan.path() == path => meta(match plan {
                Plan::Remove(..) => "Removing the worktree...",
                Plan::Clear(_) => "Clearing the build output...",
            })
            .into(),
            Stage::Refused(at, why) if at == path => row![
                style::dot(style::Step::Waiting),
                label(why.as_str()).width(Length::Fill)
            ]
            .spacing(space::M)
            .align_y(Alignment::Center)
            .into(),
            Stage::Asking(plan) if plan.path() == path => self.question(id, plan),
            _ => return None,
        };
        Some(
            column![style::hline(), words]
                .spacing(space::M)
                .padding(Padding::default().top(space::S))
                .into(),
        )
    }

    fn question<'a>(&'a self, id: u64, plan: &'a Plan) -> Element<'a, Message> {
        let mut body = column![].spacing(space::S);
        let back = space_words(plan.freed());
        let yes = match plan {
            Plan::Remove(preview, _) => {
                body = body.push(label(format!(
                    "This deletes the folder and everything in it. About {back} comes back."
                )));
                let own = &preview.ignored.own;
                if !own.is_empty() {
                    let mut names = own
                        .iter()
                        .take(NAMED)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    if own.len() > NAMED {
                        names.push_str(&format!(" and {} more", own.len() - NAMED));
                    }
                    body = body.push(
                        label(format!(
                            "Not in git, and perhaps your own. They go too: {names}"
                        ))
                        .style(style::wait),
                    );
                }
                let kept = match &preview.branch {
                    Some(branch) => format!("The branch {branch} is kept, with its commits."),
                    None => String::from("It is on no branch. Its commits are on another one."),
                };
                body = body.push(meta(kept));
                "Remove this worktree"
            }
            Plan::Clear(output) => {
                body = body.push(label(format!(
                    "This deletes {}. About {back} comes back.",
                    style::tilde(&output.target)
                )));
                body = body.push(meta(
                    "Cargo builds it again when it is next needed. Nothing else in the worktree is touched.",
                ));
                "Delete the build output"
            }
        };
        let confirm = WorktreesMessage::Confirm(plan.path().to_path_buf());
        body.push(
            row![
                press(yes, style::danger, Some(Message::Worktrees(id, confirm))),
                press(
                    "Keep it",
                    style::quiet,
                    Some(Message::Worktrees(id, WorktreesMessage::Cancel))
                ),
                Space::new().width(Length::Fill),
            ]
            .spacing(space::M),
        )
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_says_what_is_unmerged_unsaved_and_not_pushed() {
        let now = 1_772_442_000;
        let mut state = State {
            dirty_files: 1,
            untracked_files: 2,
            unpushed_commits: 1,
            only_here: 1,
            base: Some(String::from("origin/trunk")),
            unmerged: Some(2),
            changed: Some(now - 3 * 3600),
        };
        assert_eq!(
            facts(&state, now),
            "2 commits not merged into origin/trunk · 3 unsaved files · 1 commit not pushed · changed 3 h ago"
        );
        state.unpushed_commits = 0;
        assert!(facts(&state, now).contains("· pushed ·"));
        state.unmerged = Some(0);
        assert!(facts(&state, now).contains("nothing to push"));
        assert!(facts(&State::default(), now).contains("no base branch"));
    }

    #[test]
    fn a_time_ago_is_in_whole_units() {
        assert_eq!(ago(1_000, 1_030), "just now");
        assert_eq!(ago(0, 59 * 60), "59 min ago");
        assert_eq!(ago(0, 23 * 3600), "23 h ago");
        assert_eq!(ago(0, 24 * 3600), "1 day ago");
        assert_eq!(ago(0, 9 * 24 * 3600), "9 days ago");
        assert_eq!(ago(50, 10), "just now");
    }
}
