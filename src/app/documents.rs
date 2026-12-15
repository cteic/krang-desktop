//! Keeping the open files of the editor panes in step with the disk.

use crate::shell::store;

use super::editor::EditorPane;
use super::{App, Body};

impl App {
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
}
