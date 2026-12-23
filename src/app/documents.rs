//! A project's documents in the window: opening the list, following a link
//! from one to another, and keeping open files in step with the disk. The
//! pane itself is the editor pane, rooted at the project's folder.

use std::path::{Path, PathBuf};

use iced::widget::pane_grid;
use iced::{Task, widget::operation};

use crate::documents::{link, link::Leaving, link::Link, shelf, shelf::Refusal};
use crate::shell::layout::{EditorMode, PaneKind, PaneSpec};
use crate::shell::{paths, store};
use crate::vault::index::{Index, relative};

use super::editor::{self, EditorMessage, EditorPane};
use super::web::WebMessage;
use super::{App, Body, Message, Pane, leaf_ids};

/// Reads a folder's notes off the window's thread: a project's documents,
/// or every note of a vault.
pub(super) fn read_folder(root: PathBuf, project: bool) -> Task<Message> {
    let reading = root.clone();
    let read = move || {
        if !project {
            return Index::open(&reading);
        }
        let settings = store::state_dir()
            .map(|dir| dir.join(crate::chat::harness::SETTINGS_FILE))
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        Index::open_project(&reading, &settings)
    };
    Task::perform(
        async move {
            let index = tokio::task::spawn_blocking(read).await.ok();
            std::sync::Arc::new(std::sync::Mutex::new(index))
        },
        move |slot| Message::VaultOpened(root.clone(), slot),
    )
}

impl App {
    /// Whether a folder opens as a list of documents. A project that is an
    /// Obsidian vault stays a vault, with every note in its tree.
    pub(super) fn is_project(&self, folder: &Path) -> bool {
        let known = self.projects.list.iter().map(|project| &project.path);
        let open = self.tabs.iter().filter_map(|tab| tab.project.as_ref());
        known.chain(open).any(|path| Path::new(path) == folder)
            && !folder.join(".obsidian").is_dir()
    }

    /// The folder a file is opened under: the nearest one above it that is
    /// a vault or a project, or else the file's own folder.
    pub(super) fn vault_root_for(&self, path: &Path) -> Option<PathBuf> {
        let parent = path.parent()?;
        parent
            .ancestors()
            .find(|dir| dir.join(".obsidian").is_dir() || self.is_project(dir))
            .or(Some(parent))
            .map(PathBuf::from)
    }

    /// Shows the documents of the tab's project, in the editor pane the tab
    /// has on that folder or in a new one. `typing` also opens the list
    /// that finds one by name.
    pub(super) fn open_documents(&mut self, typing: bool) -> Task<Message> {
        let Some(project) = self.tab().project.clone() else {
            let how = "This tab has no project. Open one with Cmd+Shift+O.";
            return self.say(String::from(how));
        };
        let root = std::fs::canonicalize(&project).unwrap_or_else(|_| PathBuf::from(&project));
        let on_project =
            |pane: &Pane| matches!(&pane.body, Body::Editor(editor) if editor.root == root);
        let grid = &self.tab().grid;
        let ids = leaf_ids(grid, grid.layout());
        let known = ids
            .iter()
            .copied()
            .find(|id| self.panes.get(id).is_some_and(on_project));
        let beside = self.focused_id().or(ids.first().copied());
        let (id, opened) = match (known, beside) {
            (Some(id), _) => (id, read_folder(root.clone(), self.is_project(&root))),
            (None, Some(beside)) => {
                let kind = PaneKind::Editor {
                    vault: Some(root.to_string_lossy().into_owned()),
                    path: None,
                    mode: EditorMode::Preview,
                };
                let id = self.next_id;
                let spec = PaneSpec { title: None, kind };
                (id, self.split_beside(beside, spec, false, false))
            }
            (None, None) => return Task::none(),
        };
        if let Some((_, pane)) = self.locate(id) {
            let tab = self.tab_mut();
            if tab.grid.maximized().is_some_and(|shown| shown != pane) {
                tab.grid.restore();
            }
            tab.focus = Some(pane);
        }
        self.save();
        let keyboard = if typing {
            self.with_editor(|editor, id, index| editor.open_switcher(id, index))
        } else {
            self.focus_task()
        };
        Task::batch([opened, keyboard])
    }

    /// Follows a link pressed in a rendered document. A file opens in the
    /// app when it is inside the document's folder, and only then.
    pub(super) fn document_link(&mut self, id: u64, url: &str) -> Task<Message> {
        if let Some(target) = editor::wiki_target(url) {
            return self.follow(id, &target);
        }
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get(&id)
        else {
            return Task::none();
        };
        let root = editor.root.clone();
        let document = editor.path.clone().unwrap_or_default();
        let outside = format!("{url} leads out of {}", editor.title_of_vault());
        let refused = match link::read(&root, &document, url) {
            Link::Address(url) | Link::LocalApp(url) => return self.open_address(id, &url),
            Link::File(path) => match shelf::resolve(&root, &path) {
                Ok(real) => return self.open_document(id, &root, real),
                Err(Refusal::Missing) => format!("No file at {path}"),
                Err(Refusal::Outside) => outside,
                Err(Refusal::Private) => {
                    format!("{path} is private by its name, so a link does not open it")
                }
            },
            Link::Outside => outside,
            Link::Heading => String::from("A link to a heading is not followed yet"),
            Link::Unknown => format!("A link of this kind is not opened: {url}"),
        };
        self.say(refused)
    }

    /// Opens a checked file from the document in pane `id`: text in the
    /// same pane, anything else where a path from a terminal opens.
    fn open_document(&mut self, id: u64, root: &Path, real: PathBuf) -> Task<Message> {
        let found = paths::Found {
            range: 0..0,
            text: real.to_string_lossy().into_owned(),
            line_no: None,
            column: None,
        };
        let opens = paths::resolve(&found, root).map(|known| paths::how_to_open(known.kind));
        match (opens, relative(root, &real)) {
            (Some(paths::Open::InEditorPreview | paths::Open::InEditor), Some(path)) => {
                self.editor(id, EditorMessage::Open(path))
            }
            _ => self.open_found(id, &found),
        }
    }

    /// Opens an address: a page served on this Mac in a web pane of the
    /// same tab, and any other in the system's browser. Only a web or mail
    /// address goes to the system. A `file://` address opens as a path
    /// does, and any other scheme is refused.
    pub(super) fn open_address(&mut self, from: u64, url: &str) -> Task<Message> {
        match link::leaving(url) {
            Leaving::LocalApp if self.locate(from).is_some() => {
                self.show_page(from, url.trim().to_string())
            }
            Leaving::LocalApp | Leaving::Address => {
                let _ = open::that_detached(url.trim());
                Task::none()
            }
            Leaving::File(path) => {
                let found = paths::Found {
                    range: 0..0,
                    text: path,
                    line_no: None,
                    column: None,
                };
                self.open_found(from, &found)
            }
            Leaving::Refused => self.say(format!("A link of this kind is not opened: {url}")),
        }
    }

    /// Shows a page in the web pane of the same tab, or in a new one
    /// beside. `address` is a URL or a path to an HTML file.
    pub(super) fn show_page(&mut self, from: u64, address: String) -> Task<Message> {
        let Some((tab, _)) = self.locate(from) else {
            return Task::none();
        };
        let grid: &pane_grid::State<u64> = &self.tabs[tab].grid;
        let web = leaf_ids(grid, grid.layout()).into_iter().find(|id| {
            let body = self.panes.get(id).map(|pane| &pane.body);
            matches!(body, Some(Body::Web(_)))
        });
        match web {
            Some(id) => Task::batch([
                self.web_message(id, WebMessage::Address(address)),
                self.web_message(id, WebMessage::Go),
                self.focus_id(id),
            ]),
            None => {
                let kind = PaneKind::Web { url: address };
                self.split_beside(from, PaneSpec { title: None, kind }, false, true)
            }
        }
    }

    /// Takes what changed on disk into every open editor. There is no
    /// watcher, so this runs when the person comes back, when a reply ends
    /// and on Cmd+R. Unsaved edits are never replaced.
    pub(super) fn catch_up(&mut self) {
        let mut taken = Vec::new();
        for pane in self.panes.values_mut() {
            if let Body::Editor(editor) = &mut pane.body {
                taken.push((editor.root.clone(), editor.catch_up()));
            }
        }
        for (root, saved) in taken {
            self.store_saved(&root, saved);
        }
    }

    /// Reads the focused project's list again.
    pub(super) fn refresh_documents(&mut self) -> Task<Message> {
        let root = self
            .focused_id()
            .and_then(|id| match &self.panes.get(&id)?.body {
                Body::Editor(editor) => Some(editor.root.clone()),
                _ => None,
            })
            .filter(|root| self.is_project(root));
        root.map_or_else(Task::none, |root| read_folder(root, true))
    }

    /// Whether an editor has edits that its save refused, so nothing may
    /// take the pane from them.
    pub(super) fn holds_edits(&self, id: u64) -> bool {
        let body = self.panes.get(&id).map(|pane| &pane.body);
        matches!(body, Some(Body::Editor(editor)) if editor.dirty)
    }

    /// Saves an editor that is closing. Edits the save refused are written
    /// to a file of their own in the state folder, so closing loses nothing.
    pub(super) fn close_editor(&mut self, editor: &mut EditorPane) {
        if editor.dirty {
            let saved = editor.save_now();
            self.store_saved(&editor.root.clone(), saved);
        }
        let (Some((path, text)), Some(dir)) = (editor.unsaved(), &self.state_dir) else {
            return;
        };
        self.notices += 1;
        let said = match store::keep_unsaved(dir, path, &text) {
            Ok(copy) => format!(
                "Unsaved edits to {path} are in {}",
                crate::style::tilde(&copy)
            ),
            Err(error) => format!("Unsaved edits to {path} could not be kept: {error}"),
        };
        eprintln!("krang-desktop: {said}");
        self.notice = Some((self.notices, said));
    }

    /// Opens the web page that was chosen from a list of documents.
    pub(super) fn document_chosen(&mut self, id: u64, path: &str) -> Task<Message> {
        let Some(Pane {
            body: Body::Editor(editor),
            ..
        }) = self.panes.get_mut(&id)
        else {
            return Task::none();
        };
        editor.escape();
        let root = editor.root.clone();
        match shelf::resolve(&root, path) {
            Ok(page) => self.show_page(id, page.to_string_lossy().into_owned()),
            Err(_) => Task::batch([
                self.say(format!("No page at {path}")),
                operation::focus(EditorPane::editor_id(id)),
            ]),
        }
    }
}

#[cfg(test)]
#[path = "documents_tests.rs"]
mod tests;
