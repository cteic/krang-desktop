//! The plan, laid out without a window by iced's test simulator, with
//! made-up issues and a made-up history. Nothing here reads a clock, a
//! file or the tracker.

use iced_test::simulator;

use super::plan::{Plan, PlanMessage, TEST_NOW};
use super::*;
use crate::work::checkin::{Chat, Commits};
use crate::work::estimate::fixtures::finished;
use crate::work::fit::Allowance;
use crate::work::queue::Started;

const PANE: u64 = 7;
const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Qwen];

const LISTING: &str = r#"[
  {"id":"DEMO-12","title":"Keep rows with a blank date","status":"todo","project":"demo-api",
   "priority":"high","sensitivity":"normal","approved":true,"labels":["import"],
   "estimate_agent_hours":2},
  {"id":"DEMO-13","title":"Count the kept rows","status":"todo","project":"demo-api",
   "priority":"medium","sensitivity":"normal","approved":true,"labels":["import"]},
  {"id":"DEMO-14","title":"Reconcile the payroll export","status":"todo","project":"demo-api",
   "priority":"urgent","sensitivity":"sensitive","approved":true,"estimate_agent_hours":1},
  {"id":"DEMO-16","title":"Try a column diff view","status":"backlog","project":"demo-api",
   "priority":"low","sensitivity":"normal","approved":false},
  {"id":"TIDE-3","title":"Show the next low tide","status":"todo","project":"tide-times",
   "priority":"medium","sensitivity":"normal","approved":true,"estimate_agent_hours":1}
]"#;

/// A pane with made-up issues, six finished issues Claude Code ran and
/// two Codex ran, a reading with room for Claude Code, and Qwen Code on
/// this Mac. It is 13:00 UTC, so the window is tonight, 23:00 to 07:00.
fn pane() -> WorkPane {
    let mut plan = Plan::for_test();
    plan.loaded.finished = finished();
    plan.loaded.local = vec![Agent::Qwen];
    plan.loaded.allowances = vec![
        (Agent::Claude, Allowance::Room { near: false }),
        (Agent::Qwen, Allowance::Local),
    ];
    plan.loaded.standings = vec![(Agent::Codex, String::from("Its CLI prints no allowance."))];
    WorkPane {
        directory: Some(String::from("/Users/demo/src/demo-api")),
        everything: false,
        issues: work::parse(LISTING).unwrap_or_default(),
        error: None,
        loading: false,
        selected: None,
        starting: None,
        plan,
    }
}

fn shows(pane: &WorkPane, words: &str) -> bool {
    simulator(pane.view(PANE, &AGENTS, &[])).find(words).is_ok()
}

/// Clicks the first text that reads `words`, gives the pane every message
/// the click sent, and returns them.
fn click(pane: &mut WorkPane, words: &str) -> Vec<WorkMessage> {
    let mut ui = simulator(pane.view(PANE, &AGENTS, &[]));
    let clicked = ui.click(words);
    assert!(clicked.is_ok(), "nothing to click reads {words:?}");
    let sent: Vec<WorkMessage> = ui
        .into_messages()
        .filter_map(|message| match message {
            Message::Work(PANE, sent) => Some(sent),
            _ => None,
        })
        .collect();
    for message in &sent {
        let _ = pane.update(PANE, message.clone());
    }
    sent
}

fn add(pane: &mut WorkPane, issue: &str, agent: Agent) {
    let add = PlanMessage::Add(String::from(issue), agent);
    let _ = pane.update(PANE, WorkMessage::Plan(add));
}

fn order(pane: &WorkPane) -> Vec<&str> {
    let items = pane.plan.queue.items.iter();
    items.map(|item| item.issue.as_str()).collect()
}

#[test]
fn a_ready_issue_offers_queue_for_each_agent_and_a_click_queues_it_once() {
    let mut pane = pane();
    let _ = click(&mut pane, "DEMO-12");
    for agent in AGENTS {
        assert!(shows(&pane, &format!("Queue for {}", agent.label())));
    }
    let sent = click(&mut pane, "Queue for Codex");
    assert!(matches!(
        sent.as_slice(),
        [WorkMessage::Plan(PlanMessage::Add(id, Agent::Codex))] if id == "DEMO-12"
    ));
    assert_eq!(order(&pane), ["DEMO-12"]);
    assert!(shows(&pane, "In the plan queue for Codex."));
    assert!(!shows(&pane, "Queue for Codex"));
    assert!(shows(&pane, "Plan · 1"));
    // The manual start is still there, and it is the only way to begin.
    assert!(shows(&pane, "Start with Codex"));
    // An issue that is not approved offers no queue at all.
    let _ = click(&mut pane, "DEMO-16");
    assert!(!shows(&pane, "Queue for Claude Code"));
}

#[test]
fn a_sensitive_issue_is_never_queued_for_a_hosted_agent() {
    let mut pane = pane();
    add(&mut pane, "DEMO-14", Agent::Claude);
    assert_eq!(order(&pane), Vec::<&str>::new());
    let _ = click(&mut pane, "Plan");
    assert!(shows(
        &pane,
        "DEMO-14 was not queued: it is sensitive and Claude Code does not run on this Mac."
    ));
    add(&mut pane, "DEMO-14", Agent::Qwen);
    assert_eq!(order(&pane), ["DEMO-14"]);
    // The plan offers no hosted agent for it either.
    let choose = PlanMessage::Choose(String::from("DEMO-14"));
    let _ = pane.update(PANE, WorkMessage::Plan(choose));
    assert!(!shows(&pane, "Use Claude Code"));
    assert!(!shows(&pane, "Use Codex"));
    let give = PlanMessage::Give(String::from("DEMO-14"), Agent::Codex);
    let _ = pane.update(PANE, WorkMessage::Plan(give));
    assert_eq!(pane.plan.queue.items[0].agent, Agent::Qwen);
    assert!(shows(
        &pane,
        "DEMO-14 stays with its agent: it is sensitive and Codex does not run on this Mac."
    ));
    // Not approved: refused whoever asks.
    add(&mut pane, "DEMO-16", Agent::Qwen);
    assert!(shows(&pane, "DEMO-16 was not queued: it is not approved."));
}

#[test]
fn the_plan_shows_each_items_size_and_place_and_what_it_does_not_claim() {
    let mut pane = pane();
    add(&mut pane, "DEMO-12", Agent::Claude);
    add(&mut pane, "DEMO-13", Agent::Claude);
    add(&mut pane, "TIDE-3", Agent::Codex);
    let sent = click(&mut pane, "Plan · 3");
    assert!(matches!(
        sent.as_slice(),
        [WorkMessage::Plan(PlanMessage::Show(true))]
    ));
    assert!(shows(&pane, plan_view::WHAT));
    assert!(shows(&pane, plan_view::UNITS));
    assert!(shows(
        &pane,
        "Window 23:00 to 07:00 · one item at a time for each agent · no cap on hours set · this plan: 23:00 to 07:00"
    ));
    assert!(shows(
        &pane,
        "Time: estimate 2 h; past issues on Claude Code took 1.5 to 2.0 times their estimate (median 1.8, 6 issues): plan for about 3 h 30 min"
    ));
    assert!(shows(&pane, "23:00 to 02:30, fits in this window."));
    // No estimate: only what finished issues with its label took.
    assert!(shows(
        &pane,
        "Time: no estimate; 6 finished issues labelled import took 3 h to 4 h (median 3 h 30 min)"
    ));
    assert!(shows(&pane, "02:30 to 06:00, fits in this window."));
    // Two finished issues are too few to scale by, and Codex prints no
    // allowance, so its item has no place.
    assert!(shows(
        &pane,
        "Time: estimate 1 h; not enough history on Codex to scale it (2 issues with an estimate and runs, 5 needed)"
    ));
    assert!(shows(
        &pane,
        "Cannot be placed: this agent's allowance is not known. Its CLI prints none."
    ));
    assert!(shows(
        &pane,
        "Claude Code: 2 items · about 7 h planned · about 420k tokens · 2 start in this window"
    ));
    assert!(shows(&pane, "Allowance: Its CLI prints no allowance."));
    // The issues list is not drawn under the plan, and its name goes back.
    assert!(!shows(&pane, "Ready to start"));
    let _ = click(&mut pane, "demo-api");
    assert!(shows(&pane, "Ready to start"));
    assert!(!shows(&pane, plan_view::WHAT));
}

#[test]
fn up_down_use_and_remove_change_the_queue_and_start_stays_manual() {
    let mut pane = pane();
    for issue in ["DEMO-12", "DEMO-13", "TIDE-3"] {
        add(&mut pane, issue, Agent::Claude);
    }
    let _ = click(&mut pane, "Plan · 3");
    let sent = click(&mut pane, "Down");
    assert!(matches!(
        sent.as_slice(),
        [WorkMessage::Plan(PlanMessage::Down(id))] if id == "DEMO-12"
    ));
    assert_eq!(order(&pane), ["DEMO-13", "DEMO-12", "TIDE-3"]);
    // The first item cannot go higher: the click changes nothing.
    let _ = click(&mut pane, "Up");
    assert_eq!(order(&pane), ["DEMO-13", "DEMO-12", "TIDE-3"]);
    // The other agents stay behind one button, and go away once one is used.
    assert!(!shows(&pane, "Use Codex"));
    let _ = click(&mut pane, "Change agent");
    let sent = click(&mut pane, "Use Codex");
    assert!(matches!(
        sent.as_slice(),
        [WorkMessage::Plan(PlanMessage::Give(id, Agent::Codex))] if id == "DEMO-13"
    ));
    assert_eq!(pane.plan.queue.items[0].agent, Agent::Codex);
    assert!(!shows(&pane, "Use Claude Code"));
    // Start is the pane's own manual start, for the item's agent.
    let sent = click(&mut pane, "Start with Codex");
    assert!(matches!(
        sent.as_slice(),
        [WorkMessage::Start(id, Agent::Codex)] if id == "DEMO-13"
    ));
    pane.starting = None;
    // Another project's item is planned here and started from its own pane.
    assert!(shows(&pane, "Start it from a work pane of tide-times."));
    let _ = click(&mut pane, "Remove");
    assert_eq!(order(&pane), ["DEMO-12", "TIDE-3"]);
    assert!(shows(&pane, "Plan · 2"));
}

#[test]
fn an_item_that_is_no_longer_runnable_stays_listed_with_its_reason() {
    let mut pane = pane();
    add(&mut pane, "DEMO-12", Agent::Claude);
    add(&mut pane, "DEMO-13", Agent::Claude);
    let _ = click(&mut pane, "Plan · 2");
    assert!(!shows(&pane, "No longer runnable"));
    // The tracker is read again: one lost its approval, one was closed.
    pane.issues[0].approved = false;
    pane.issues.remove(1);
    assert_eq!(order(&pane), ["DEMO-12", "DEMO-13"]);
    assert!(shows(&pane, "No longer runnable"));
    assert!(shows(&pane, "No longer runnable: it is not approved."));
    assert!(shows(&pane, "No longer runnable: it is done or cancelled."));
    assert!(shows(
        &pane,
        "Nothing waits in the queue. Open an approved issue under Issues and press Queue."
    ));
    assert!(!shows(&pane, "Start with Claude Code"));
    let _ = click(&mut pane, "Remove");
    assert_eq!(order(&pane), ["DEMO-13"]);
}

#[test]
fn a_started_item_shows_its_commits_and_its_chat_and_takes_no_place() {
    let mut pane = pane();
    add(&mut pane, "DEMO-12", Agent::Claude);
    let folder = "/Users/demo/src/demo-api-worktrees/demo-12";
    let started = Started {
        at: TEST_NOW - 6 * 3600,
        path: String::from(folder),
        branch: Some(String::from("demo-12-keep-rows")),
    };
    pane.plan.queue.mark_started("DEMO-12", started);
    let commits = Commits {
        count: 3,
        last: Some(String::from("fix: keep blank dates")),
    };
    pane.plan.loaded.commits = vec![(String::from("DEMO-12"), Ok(commits))];
    pane.plan.showing = true;
    let sessions = [Session {
        directory: String::from(folder),
        chat: Chat::Waiting,
    }];
    let shows = |pane: &WorkPane, sessions: &[Session], words: &str| {
        let view = pane.view(PANE, &AGENTS, sessions);
        simulator(view).find(words).is_ok()
    };
    assert!(shows(&pane, &sessions, "Started by you"));
    assert!(shows(
        &pane,
        &sessions,
        "Started 6 h ago on branch demo-12-keep-rows. 3 commits since, the last: fix: keep blank dates. The chat waits on you."
    ));
    assert!(!shows(
        &pane,
        &sessions,
        "23:00 to 02:30, fits in this window."
    ));
    // With the chat closed and the issue submitted, it says so.
    pane.issues[0].status = String::from("in_review");
    assert!(shows(
        &pane,
        &[],
        "Started 6 h ago on branch demo-12-keep-rows. 3 commits since, the last: fix: keep blank dates. Submitted for your review. No chat is open on its folder."
    ));
}

#[test]
fn what_could_not_be_read_is_said_at_the_head_of_the_plan() {
    let mut pane = pane();
    pane.plan.loaded.problems = vec![String::from("plan-queue.json does not parse: EOF")];
    pane.plan.loaded.finished.clear();
    add(&mut pane, "DEMO-12", Agent::Claude);
    let _ = click(&mut pane, "Plan · 1");
    assert!(shows(&pane, "plan-queue.json does not parse: EOF"));
    // No history: the estimate stands as written, and says why.
    assert!(shows(
        &pane,
        "Time: estimate 2 h; not enough history on Claude Code to scale it (0 issues with an estimate and runs, 5 needed)"
    ));
    assert!(shows(&pane, "23:00 to 01:00, fits in this window."));
}

#[test]
fn a_change_in_one_pane_keeps_what_another_pane_changed() {
    let dir = std::env::temp_dir().join(format!("krang-two-plans-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut one, mut two) = (pane(), pane());
    for pane in [&mut one, &mut two] {
        pane.plan.dir = Some(dir.clone());
    }
    let add = |id: &str| WorkMessage::Plan(PlanMessage::Add(id.into(), Agent::Claude));
    let _ = one.update(PANE, add("DEMO-12"));
    // The second pane has not read the queue, or read it before that.
    let _ = two.update(PANE, add("DEMO-13"));
    let _ = one.update(PANE, WorkMessage::Plan(PlanMessage::Up("DEMO-13".into())));
    let saved = || -> Vec<String> {
        let queue = crate::work::queue::load(&dir).unwrap_or_default();
        queue.items.into_iter().map(|item| item.issue).collect()
    };
    assert_eq!(saved(), ["DEMO-13", "DEMO-12"]);
    let _ = two.update(
        PANE,
        WorkMessage::Plan(PlanMessage::Remove("DEMO-12".into())),
    );
    assert_eq!(saved(), ["DEMO-13"]);
    let _ = std::fs::remove_dir_all(&dir);
}
