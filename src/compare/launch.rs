//! Starting one agent on one prompt for a comparison, the way the chat
//! pane starts a turn: read only, in an empty folder, with the agent's own
//! login or the key the person chose for it, and through the same check a
//! chat held to this Mac uses. A comparison never resumes a session and
//! never hands an agent the `kd` tools.

use std::path::{Path, PathBuf};

use tokio::sync::mpsc::UnboundedSender;

use crate::chat::billing::{self, Billing};
use crate::chat::harness::Endpoints;
use crate::chat::runner::{self, RunEvent};
use crate::chat::{Agent, Mode, RunRequest, guard};

/// What one start needs beside the prompt.
#[derive(Debug, Clone)]
pub struct Start {
    pub agent: Agent,
    pub model: Option<String>,
    pub local_only: bool,
    /// The empty folder the agent answers in.
    pub folder: Option<PathBuf>,
    /// A program that stands in for the agent, for tests. It is started on
    /// the login, with no check in front of it.
    pub stand_in: Option<PathBuf>,
}

/// A started agent: its process group, and who pays for the run.
#[derive(Debug, Clone, Copy)]
pub struct Started {
    pub group: i32,
    pub billing: Billing,
}

/// Starts the agent, or says why nothing was sent.
pub fn start(
    start: Start,
    prompt: &str,
    pane: u64,
    run: u64,
    sender: &UnboundedSender<RunEvent>,
) -> Result<Started, String> {
    let Start {
        agent,
        model,
        local_only,
        folder,
        stand_in,
    } = start;
    // Asked again here, with the settings as they are now: the list the
    // person ticked from may be stale.
    if let Some(why) = super::kept_out(agent, model.as_deref(), local_only, &Endpoints::read()) {
        return Err(format!("{why} Nothing was sent."));
    }
    let pay = match stand_in {
        Some(_) => billing::Pay::default(),
        None => billing::pay_now(agent, local_only)?,
    };
    let folder = folder.and_then(|folder| std::fs::canonicalize(folder).ok());
    let request = RunRequest {
        mode: Mode::ReadOnly,
        directory: folder
            .as_deref()
            .map(|folder| folder.to_string_lossy().into_owned()),
        session_id: None,
        trusted: false,
        kd: None,
        model: model.clone(),
    };
    let mut args = agent.args(&request);
    args = guard::confine(agent, args, &place(agent, folder.clone()));
    let typed = match agent.prompt_arg(prompt) {
        Some(arg) => {
            args.push(arg);
            String::new()
        }
        None => String::from(prompt),
    };
    let billing = pay.billing;
    let launch = runner::Launch {
        args,
        env: agent.env(&request),
        // The same check a chat held to this Mac starts through: it asks
        // Ollama, then becomes the agent.
        stay: (local_only && stand_in.is_none()).then_some(model),
        pay,
        program: stand_in,
        // It is read only, in an empty folder: `guard::confine` holds it.
        wall: None,
    };
    let started = runner::start(
        agent,
        launch,
        folder.as_deref(),
        typed,
        pane,
        run,
        sender.clone(),
    )?;
    Ok(Started {
        group: started.group,
        billing,
    })
}

/// What a read-only agent may read: the empty folder and nothing more.
fn place(agent: Agent, folder: Option<PathBuf>) -> guard::Place {
    let home = dirs::home_dir().unwrap_or_default();
    let inherited = std::env::var("PATH").ok();
    let path = runner::agent_path(Some(&home), inherited.as_deref());
    guard::Place {
        program: runner::find_agent(agent, &path),
        home: std::fs::canonicalize(&home).unwrap_or(home),
        folder,
        attached: Vec::new(),
        trusted: false,
    }
}

/// The folder a run answers in, under the state folder.
pub fn folder(state: Option<&Path>) -> Option<PathBuf> {
    super::store::folder(state?).ok()
}
