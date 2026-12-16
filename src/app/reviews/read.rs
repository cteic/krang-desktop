//! The reads behind the reviews pane. Each runs off the window's thread
//! and comes back as one message.

use std::path::Path;
use std::sync::Arc;

use iced::Task;

use crate::review::gh;
use crate::review::local::{self, Branch};
use crate::review::repo::{self, Repo, Source};
use crate::review::{checks, rabbit};
use crate::shell::layout::expand_home;

use super::{Detail, LocalRead, Message, ReviewsMessage, Selected};

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    fallback: impl FnOnce(String) -> T + Send + 'static,
) -> T {
    let asked = tokio::task::spawn_blocking(work);
    asked
        .await
        .unwrap_or_else(|error| fallback(error.to_string()))
}

/// Reads each project's remote and local branches, off the window's
/// thread. Only a project whose repository may be read has its branches
/// listed.
pub(super) fn read_local(id: u64, folders: Vec<String>) -> Task<Message> {
    let read = move || {
        let sources = repo::sources(&folders, |folder| {
            repo::origin(&expand_home(&folder.to_string_lossy()))
        });
        let each = sources.into_iter().map(|(folder, source)| LocalRead {
            branches: match &source {
                Source::Read(_) => local::branches(&expand_home(&folder)),
                _ => Ok(Vec::new()),
            },
            folder,
            source,
        });
        each.collect::<Vec<_>>()
    };
    Task::perform(blocking(read, |_| Vec::new()), move |read| {
        Message::Reviews(id, ReviewsMessage::Local(Arc::new(read)))
    })
}

/// Reads how far each review that was begun is read.
pub(super) fn read_marks(id: u64, state: Option<std::path::PathBuf>) -> Task<Message> {
    let read = move || state.map_or_else(Vec::new, |dir| crate::review::marks::all(&dir));
    Task::perform(blocking(read, |_| Vec::new()), move |records| {
        Message::Reviews(id, ReviewsMessage::Marks(Arc::new(records)))
    })
}

/// The `gh` program, when there is one, and the search path it runs with.
pub(super) fn gh_program() -> (Option<std::path::PathBuf>, String) {
    let path = crate::chat::runner::agent_path(
        dirs::home_dir().as_deref(),
        std::env::var("PATH").ok().as_deref(),
    );
    let named = std::env::var_os(crate::review::ENV_BIN).filter(|value| !value.is_empty());
    (gh::program(named.map(Into::into), &path), path)
}

/// Asks `gh` for each repository's pull requests, one after another.
pub(super) fn read_github(id: u64, repos: Vec<(String, Repo)>) -> Task<Message> {
    Task::perform(
        async move {
            let (program, path) = gh_program();
            let mut read = Vec::new();
            for (folder, repo) in repos {
                let listing = match &program {
                    Some(program) => gh::fetch(program, &path, &repo).await,
                    None => Err(String::from("the gh command was not found")),
                };
                read.push((folder, listing));
            }
            read
        },
        move |read| Message::Reviews(id, ReviewsMessage::Github(Arc::new(read))),
    )
}

pub(super) fn read_detail(
    id: u64,
    state: Option<std::path::PathBuf>,
    project: String,
    branch: Branch,
) -> Task<Message> {
    let of = Selected::Branch(project.clone(), branch.name.clone());
    let read = move || {
        let folder = expand_home(&project);
        let commits = local::commits(&folder, &branch.base, &branch.name)?;
        let checks = checks::run(&branch.files, &commits, &local::identity(&folder));
        let stored = rabbit::kept(state.as_deref(), &project, &branch.name);
        Ok(Detail {
            commits,
            checks,
            stored,
        })
    };
    Task::perform(blocking(read, Err), move |detail| {
        Message::Reviews(id, ReviewsMessage::Detail(of.clone(), Arc::new(detail)))
    })
}

pub(super) fn read_diff(id: u64, project: &str, branch: &Branch, path: &str) -> Task<Message> {
    let (folder, base, name, path) = (
        expand_home(project),
        branch.base.clone(),
        branch.name.clone(),
        path.to_string(),
    );
    let shown = path.clone();
    let read = move || local::diff(Path::new(&folder), &base, &name, &path);
    Task::perform(blocking(read, Err), move |diff| {
        Message::Reviews(id, ReviewsMessage::Diff(shown.clone(), Arc::new(diff)))
    })
}

/// Asks `coderabbit usage` how many reviews are left for this folder's
/// repository. It spends no review and sends no code.
pub(super) fn read_usage(id: u64, project: &str, branch: &Branch) -> Task<Message> {
    let folder = expand_home(branch.folder(project));
    Task::perform(
        async move {
            let program = rabbit::found()
                .ok_or_else(|| String::from("the coderabbit command was not found"))?;
            rabbit::usage(&program, &folder).await
        },
        move |usage| Message::Reviews(id, ReviewsMessage::Usage(Arc::new(usage))),
    )
}
