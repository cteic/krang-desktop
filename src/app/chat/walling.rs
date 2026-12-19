//! Which turns are kept out of the private folders: the ones that can edit,
//! on an agent whose model is not shown to run on this Mac.

use std::path::Path;

use super::ChatPane;
use crate::chat::harness::Endpoints;
use crate::chat::wall::Wall;
use crate::chat::{Mode, stay};

impl ChatPane {
    /// The wall for this turn, or why it cannot start. A chat that stays on
    /// this Mac has none: it is checked before its agent starts. A read-only
    /// chat is held by `chat::guard`.
    pub(in crate::app) fn wall(
        &self,
        model: Option<&str>,
        folder: Option<&Path>,
        endpoints: &Endpoints,
    ) -> Result<Option<Wall>, String> {
        if self.local_only || self.mode == Mode::ReadOnly {
            return Ok(None);
        }
        let home = dirs::home_dir().unwrap_or_default();
        let folder = folder.unwrap_or(&home);
        let hosted = model.is_some_and(|tag| self.hosted_tag(tag))
            || stay::refusal_in(self.agent, model, endpoints, folder).is_some();
        if !hosted {
            return Ok(None);
        }
        let wall = Wall::around(self.private.iter().cloned());
        if wall.covers(folder) {
            return Err(format!(
                "{} does not run on this Mac, and this folder is kept from agents that do not. \
                 Pick a local agent. Nothing was sent.",
                self.agent.label()
            ));
        }
        Ok((!wall.paths().is_empty()).then_some(wall))
    }
}
