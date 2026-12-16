//! The dashboard's scenes for the kept pictures, for the self-test only.

use super::super::{App, Body};
use super::desk::{DeskMessage, Verdict};
use super::*;

/// Whether the tracker is `scripts/fake-krang` over a folder of its own.
/// A scene writes, so it must never run against the owner's tracker.
fn made_up() -> bool {
    let program = std::env::var_os(work::ENV_BIN).map(PathBuf::from);
    program.is_some_and(|program| program.ends_with("fake-krang"))
        && std::env::var_os("FAKE_KRANG_DIR").is_some()
}

/// Poses the first dashboard. `dashboard-stale` selects some stale issues,
/// and `dashboard-done` marks one done and asks about one an agent has.
/// None while the issues have not been read.
pub fn scene(app: &App, show: &str) -> Option<Task<Message>> {
    if !made_up() {
        return Some(Task::none());
    }
    let (id, pane) = app.panes.iter().find_map(|(id, pane)| match &pane.body {
        Body::Dashboard(pane) => Some((*id, pane)),
        _ => None,
    })?;
    pane.issues.value.as_ref()?;
    let close = |issue: &str| DeskMessage::Close(vec![String::from(issue)], Verdict::Done);
    let select = |issue: &str| DeskMessage::Select(String::from(issue));
    let messages = match show {
        "dashboard-done" => vec![
            DashboardMessage::Desk(close("TIDE-8")),
            DashboardMessage::Desk(DeskMessage::Sure),
            DashboardMessage::Desk(close("DEMO-17")),
        ],
        _ => vec![
            DashboardMessage::Filter(Filter::Stale),
            DashboardMessage::Desk(select("DEMO-6")),
            DashboardMessage::Desk(select("DEMO-3")),
            DashboardMessage::Desk(select("TIDE-1")),
        ],
    };
    let mut tasks = Task::none();
    for message in messages {
        tasks = tasks.chain(Task::done(Message::Dashboard(id, message)));
    }
    Some(tasks)
}
