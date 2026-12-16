//! The reads behind the review screen: a diff, the colours of a file and a
//! whole file. Each runs off the window's thread and comes back as one
//! message.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;

use crate::review::source::{self, Reading};
use crate::shell::layout::expand_home;

use super::super::read::{blocking, gh_program};
use super::super::{Message, ReviewsMessage};
use super::sheet::Sheet;
use super::{Screen, ScreenMessage, Work, paint};

/// Names the screen a message is for, so an answer that comes after the
/// person went on to another review is dropped.
pub fn wrap(id: u64, serial: u64) -> impl Fn(ScreenMessage) -> Message + Clone + Send + 'static {
    move |message| Message::Reviews(id, ReviewsMessage::Screen(serial, message))
}

/// Reads the whole diff: from git here when it has the commits, or else
/// from GitHub.
pub fn read(id: u64, screen: &Screen) -> Task<Message> {
    let target = screen.target.clone();
    let reading = async move {
        let folder = expand_home(&target.folder);
        let (repo, change) = (target.repo, target.change);
        match change {
            Work::Branch(branch) => {
                let read = move || source::branch(&folder, &branch.base, &branch.name);
                blocking(read, Err).await
            }
            Work::Pull(pull) => {
                let asked = pull.clone();
                let here = blocking(move || source::pull_here(&folder, &asked), |_| None);
                if let Some(here) = here.await {
                    return Ok(here);
                }
                let repo = repo.ok_or("the project has no repository on GitHub")?;
                let (program, path) = gh_program();
                let program = program.ok_or("the gh command was not found")?;
                source::pull_remote(&program, &path, &repo, &pull).await
            }
        }
    };
    let send = wrap(id, screen.serial);
    Task::perform(reading, move |read: Result<Reading, String>| {
        send(ScreenMessage::Read(Arc::new(read)))
    })
}

impl Screen {
    /// Reads a whole file, for the lines its diff leaves out.
    pub(super) fn fetch(&self, id: u64, path: String) -> Task<Message> {
        let (target, head) = (self.target.clone(), self.record.head.clone());
        let named = path.clone();
        let read = async move {
            let folder: PathBuf = expand_home(&target.folder);
            let (commit, file) = (head.clone(), path.clone());
            let here = blocking(move || source::whole_here(&folder, &commit, &file), Err);
            let text = match (here.await, target.repo) {
                (Ok(text), _) => Ok(text),
                (Err(error), None) => Err(error),
                (Err(error), Some(repo)) => match gh_program() {
                    (Some(program), environment) => {
                        source::whole_remote(&program, &environment, &repo, &head, &path).await
                    }
                    _ => Err(error),
                },
            };
            text.map(|text| text.lines().map(super::sheet::shown).collect())
        };
        let send = wrap(id, self.serial);
        Task::perform(read, move |whole| {
            send(ScreenMessage::Whole(named.clone(), Arc::new(whole)))
        })
    }

    /// Works out the colours of a file.
    pub(super) fn colour(&self, id: u64, sheet: Sheet, path: String) -> Task<Message> {
        let (send, named) = (wrap(id, self.serial), path.clone());
        let work = move || paint::paint(&sheet, &crate::files::kind::syntax(&path));
        Task::perform(blocking(work, |_| Vec::new()), move |paints| {
            send(ScreenMessage::Painted(named.clone(), Arc::new(paints)))
        })
    }
}
