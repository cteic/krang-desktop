//! Sums over the token ledger for the usage pane: by day, agent, model and
//! project, and how much ran on this Mac.
//!
//! Everything here is counted from ledger lines. A cost is the sum of what
//! the CLIs printed for their own turns, and stays empty when none printed
//! one. Nothing is estimated.

pub mod advice;
pub mod history;
pub mod outside;
pub mod plans;
pub mod standing;

use std::path::Path;

use crate::chat::Agent;
use crate::chat::billing::{Billing, KEY_LABEL};

use super::ledger::Entry;

pub const DAY: u64 = 24 * 60 * 60;

/// The time now and how far local time is from UTC, both in seconds. Days
/// and hours are local, so "today" starts at the person's own midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub now: u64,
    pub offset: i64,
}

impl Clock {
    /// The local day a moment falls in, counted from 1 January 1970.
    pub fn day(self, at: u64) -> i64 {
        (at as i64 + self.offset).div_euclid(DAY as i64)
    }

    pub fn today(self) -> i64 {
        self.day(self.now)
    }

    /// The local hour of the day, from 0 to 23.
    pub fn hour(self, at: u64) -> usize {
        ((at as i64 + self.offset).rem_euclid(DAY as i64) / 3600) as usize
    }
}

/// The year, month and day of a day counted from 1 January 1970.
pub fn date(day: i64) -> (i64, u32, u32) {
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day_of_month = (of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day_of_month)
}

/// The day count of a date, the reverse of [`date`].
pub fn day_of(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (i64::from(month) + 9) % 12;
    let of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
    era * 146_097 + of_era - 719_468
}

/// The whole local days the pane can sum over. Each ends with today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Span {
    Today,
    #[default]
    Week,
    Month,
}

impl Span {
    pub const ALL: [Span; 3] = [Span::Today, Span::Week, Span::Month];

    pub fn label(self) -> &'static str {
        match self {
            Span::Today => "Today",
            Span::Week => "7 days",
            Span::Month => "30 days",
        }
    }

    pub fn days(self) -> i64 {
        match self {
            Span::Today => 1,
            Span::Week => 7,
            Span::Month => 30,
        }
    }

    pub fn contains(self, clock: Clock, at: u64) -> bool {
        let age = clock.today() - clock.day(at);
        (0..self.days()).contains(&age)
    }
}

/// The turns of a span, oldest first.
pub fn within(entries: &[Entry], span: Span, clock: Clock) -> Vec<&Entry> {
    entries
        .iter()
        .filter(|entry| span.contains(clock, entry.at))
        .collect()
}

/// What a set of turns used.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tally {
    pub turns: u64,
    pub input: u64,
    pub output: u64,
    /// The sum of the costs the CLIs printed. None when no turn had one.
    pub cost: Option<f64>,
    /// How many of the turns had a printed cost.
    pub priced: u64,
}

impl Tally {
    pub fn of<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Self {
        let mut tally = Self::default();
        for entry in entries {
            tally.add(entry);
        }
        tally
    }

    fn add(&mut self, entry: &Entry) {
        self.turns += 1;
        self.input += entry.usage.input_tokens.unwrap_or(0);
        self.output += entry.usage.output_tokens.unwrap_or(0);
        if let Some(cost) = entry.usage.cost_usd {
            self.cost = Some(self.cost.unwrap_or(0.0) + cost);
            self.priced += 1;
        }
    }

    pub fn tokens(&self) -> u64 {
        self.input + self.output
    }
}

/// One row of a breakdown: an agent, a model or a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub name: String,
    /// The agent the row belongs to. A project row has none.
    pub agent: Option<Agent>,
    pub tally: Tally,
}

fn grouped(entries: &[&Entry], key: impl Fn(&Entry) -> (String, Option<Agent>)) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for entry in entries {
        let (name, agent) = key(entry);
        let at = lines
            .iter()
            .position(|line| line.name == name && line.agent == agent);
        let at = at.unwrap_or_else(|| {
            lines.push(Line {
                name,
                agent,
                tally: Tally::default(),
            });
            lines.len() - 1
        });
        lines[at].tally.add(entry);
    }
    // Most tokens first. Equal rows stay in name order so a redraw is stable.
    lines.sort_by(|a, b| {
        (b.tally.tokens(), &a.name, a.agent.map(Agent::name)).cmp(&(
            a.tally.tokens(),
            &b.name,
            b.agent.map(Agent::name),
        ))
    });
    lines
}

/// A turn billed to an API key is a line of its own, never summed with
/// the same agent's turns on a subscription.
pub fn by_agent(entries: &[&Entry]) -> Vec<Line> {
    grouped(entries, |entry| {
        let name = match entry.billing {
            Billing::Key => String::from(KEY_LABEL),
            Billing::Login => entry.agent.label().to_string(),
        };
        (name, Some(entry.agent))
    })
}

/// By the model the chat asked for. A turn that asked for none ran on the
/// agent's own default, whose name the ledger does not hold.
pub fn by_model(entries: &[&Entry]) -> Vec<Line> {
    grouped(entries, |entry| {
        let model = entry.model.as_deref().unwrap_or("its default model");
        let name = match entry.billing {
            Billing::Key => format!("{model}, {KEY_LABEL}"),
            Billing::Login => model.to_string(),
        };
        (name, Some(entry.agent))
    })
}

/// The project a turn's folder belongs to: the known project whose folder
/// is the longest that holds it, or else the folder's own name. A session
/// worktree kept under `.krang-worktrees/<project>/<task>` counts for its
/// project.
pub fn project_of(directory: Option<&str>, projects: &[String]) -> String {
    super::projects::name_of(&project_folder(directory, projects))
}

/// The folder of the project [`project_of`] names. Two projects may have
/// the same name, so sums are kept by folder.
pub fn project_folder(directory: Option<&str>, projects: &[String]) -> String {
    let Some(directory) = directory.filter(|directory| !directory.is_empty()) else {
        return String::from("No folder");
    };
    let path = Path::new(directory);
    let holding = projects
        .iter()
        .filter(|project| path.starts_with(project))
        .max_by_key(|project| project.len());
    if let Some(project) = holding {
        return project.clone();
    }
    // A repository kept as `<project>/main` has its task worktrees beside
    // it, in `<project>/worktrees/<task>`.
    let beside = path
        .ancestors()
        .filter(|folder| folder.file_name().is_some_and(|name| name == "worktrees"))
        .filter_map(|folder| Some(folder.parent()?.join("main")))
        .find_map(|main| projects.iter().find(|project| main == Path::new(project)));
    if let Some(project) = beside {
        return project.clone();
    }
    let mut folders = path.ancestors();
    let in_root = |folder: &&Path| {
        let root = folder.parent().and_then(|root| root.file_name());
        root.is_some_and(|root| root == ".krang-worktrees")
    };
    let Some(session) = folders.find(in_root) else {
        return directory.to_string();
    };
    // The worktree's folder has only the project's name. When two known
    // projects have it, nothing says which one this is.
    let session = session.to_string_lossy().into_owned();
    let name = super::projects::name_of(&session);
    let named = |project: &&String| super::projects::name_of(project) == name;
    let mut known = projects.iter().filter(named);
    match (known.next(), known.next()) {
        (Some(project), None) => project.clone(),
        _ => session,
    }
}

pub fn by_project(entries: &[&Entry], projects: &[String]) -> Vec<Line> {
    grouped(entries, |entry| {
        (project_of(entry.directory.as_deref(), projects), None)
    })
}

/// One local day of the daily chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub day: i64,
    pub turns: u64,
    /// Tokens in and out for each agent, in the order of [`Agent::ALL`].
    pub tokens: [u64; Agent::ALL.len()],
}

impl Day {
    pub fn total(&self) -> u64 {
        self.tokens.iter().sum()
    }
}

/// The last `days` local days, oldest first, today last. A day with no
/// turns is still there, with zeros.
pub fn by_day(entries: &[Entry], clock: Clock, days: i64) -> Vec<Day> {
    let first = clock.today() - days + 1;
    let mut out: Vec<Day> = (first..=clock.today())
        .map(|day| Day {
            day,
            turns: 0,
            tokens: [0; Agent::ALL.len()],
        })
        .collect();
    for entry in entries {
        let at = clock.day(entry.at) - first;
        let slot = Agent::ALL.iter().position(|agent| *agent == entry.agent);
        if let (Some(day), Some(slot)) = (usize::try_from(at).ok(), slot)
            && let Some(day) = out.get_mut(day)
        {
            day.turns += 1;
            day.tokens[slot] +=
                entry.usage.input_tokens.unwrap_or(0) + entry.usage.output_tokens.unwrap_or(0);
        }
    }
    out
}

/// How much of a set of turns ran on a model on this Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Share {
    pub local_turns: u64,
    pub turns: u64,
    pub local_tokens: u64,
    pub tokens: u64,
}

pub fn local_share(entries: &[&Entry]) -> Share {
    let (local, hosted): (Vec<&Entry>, Vec<&Entry>) =
        entries.iter().partition(|entry| entry.agent.runs_locally());
    let (local, hosted) = (Tally::of(local), Tally::of(hosted));
    Share {
        local_turns: local.turns,
        turns: local.turns + hosted.turns,
        local_tokens: local.tokens(),
        tokens: local.tokens() + hosted.tokens(),
    }
}

/// The local hours with the most turns, busiest first, as the hour and its
/// turn count. Hours with no turns are left out.
pub fn busiest_hours(entries: &[&Entry], clock: Clock) -> Vec<(usize, u64)> {
    let mut hours = [0u64; 24];
    for entry in entries {
        hours[clock.hour(entry.at)] += 1;
    }
    let mut busy: Vec<(usize, u64)> = hours
        .into_iter()
        .enumerate()
        .filter(|(_, turns)| *turns > 0)
        .collect();
    busy.sort_by_key(|(hour, turns)| (std::cmp::Reverse(*turns), *hour));
    busy
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::chat::event::Usage;

    pub fn turn(at: u64, agent: Agent, input: u64, output: u64, cost: Option<f64>) -> Entry {
        Entry {
            at,
            agent,
            model: None,
            directory: None,
            seconds: None,
            billing: crate::chat::billing::Billing::Login,
            usage: Usage {
                cost_usd: cost,
                input_tokens: Some(input),
                output_tokens: Some(output),
            },
        }
    }

    #[test]
    fn key_billed_turns_are_their_own_line() {
        let login = turn(1, Agent::Claude, 10, 10, Some(0.5));
        let keyed = turn(2, Agent::Claude, 10, 10, Some(0.25)).billed(Billing::Key);
        let lines = by_agent(&[&login, &keyed]);
        assert_eq!(lines.len(), 2);
        let key = lines.iter().find(|line| line.name == KEY_LABEL).unwrap();
        assert_eq!((key.tally.turns, key.tally.cost), (1, Some(0.25)));
        let models = by_model(&[&login, &keyed]);
        assert!(models.iter().any(|line| line.name.ends_with(KEY_LABEL)));
    }

    /// Noon UTC on 15 December 2026, one hour ahead of UTC.
    pub const CLOCK: Clock = Clock {
        now: 1_797_336_000,
        offset: 3600,
    };

    #[test]
    fn dates_and_day_counts_agree() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(CLOCK.today()), (2026, 12, 15));
        assert_eq!(day_of(2026, 12, 15), CLOCK.today());
        assert_eq!(date(day_of(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(date(day_of(2024, 2, 29) + 1), (2024, 3, 1));
        assert_eq!(date(-1), (1969, 12, 31));
    }

    #[test]
    fn a_day_starts_at_local_midnight() {
        // 23:30 UTC is 00:30 the next day, one hour ahead.
        let late = CLOCK.now - 12 * 3600 - 1800;
        assert_eq!(CLOCK.day(late), CLOCK.today());
        assert_eq!(CLOCK.hour(late), 0);
        assert_eq!(CLOCK.hour(CLOCK.now), 13);
        assert!(Span::Today.contains(CLOCK, late));
        assert!(!Span::Today.contains(CLOCK, late - 3600));
        assert!(Span::Week.contains(CLOCK, CLOCK.now - 6 * DAY));
        assert!(!Span::Week.contains(CLOCK, CLOCK.now - 7 * DAY));
        // A line dated after now is in no span.
        assert!(!Span::Month.contains(CLOCK, CLOCK.now + 2 * DAY));
    }

    #[test]
    fn rows_sum_by_agent_and_model_and_keep_an_unknown_cost_empty() {
        let now = CLOCK.now;
        let mut opus = turn(now - 10, Agent::Claude, 1000, 200, Some(0.10));
        opus.model = Some(String::from("opus"));
        let entries = [
            opus,
            turn(now - 20, Agent::Claude, 500, 100, Some(0.05)),
            turn(now - 30, Agent::Codex, 4000, 80, None),
            turn(now - 9 * DAY, Agent::Codex, 9000, 900, None),
        ];
        let week = within(&entries, Span::Week, CLOCK);
        assert_eq!(week.len(), 3);
        let agents = by_agent(&week);
        assert_eq!(agents[0].name, "Codex");
        assert_eq!(agents[0].tally.cost, None);
        assert_eq!(agents[1].tally.turns, 2);
        assert_eq!(agents[1].tally.priced, 2);
        assert!((agents[1].tally.cost.unwrap_or(0.0) - 0.15).abs() < 1e-9);
        let models = by_model(&week);
        let names: Vec<&str> = models.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["its default model", "opus", "its default model"]);
        assert_eq!(models[1].agent, Some(Agent::Claude));
        assert_eq!(Tally::of(&entries).tokens(), 15_780);
    }

    #[test]
    fn a_folder_counts_for_the_project_that_holds_it() {
        let projects = [String::from("/Users/demo/src/demo-api")];
        let of = |directory| project_of(Some(directory), &projects);
        assert_eq!(of("/Users/demo/src/demo-api"), "demo-api");
        assert_eq!(
            of("/Users/demo/src/demo-api/worktrees/fix-date"),
            "demo-api"
        );
        assert_eq!(
            of("/Users/demo/.krang-worktrees/tide-times/low"),
            "tide-times"
        );
        assert_eq!(of("/Users/demo/src/notes"), "notes");
        assert_eq!(project_of(None, &projects), "No folder");
        let nested = [
            String::from("/src/shop/main"),
            String::from("/src/till/main"),
        ];
        let folder = |directory| project_folder(Some(directory), &nested);
        assert_eq!(folder("/src/shop/worktrees/fix-date/src"), "/src/shop/main");
        assert_eq!(folder("/src/till/worktrees/fix-date"), "/src/till/main");
        assert_eq!(
            folder("/src/other/worktrees/fix"),
            "/src/other/worktrees/fix"
        );
        let session = "/Users/demo/.krang-worktrees/demo-api/low/src";
        assert_eq!(project_folder(Some(session), &projects), projects[0]);
        let twice = [
            projects[0].clone(),
            String::from("/Users/demo/old/demo-api"),
        ];
        assert_eq!(
            project_folder(Some(session), &twice),
            "/Users/demo/.krang-worktrees/demo-api"
        );
        let mut there = turn(1, Agent::Claude, 10, 1, None);
        there.directory = Some(String::from("/Users/demo/src/demo-api/worktrees/a"));
        let elsewhere = turn(2, Agent::Local, 50, 5, None);
        let lines = by_project(&[&there, &elsewhere], &projects);
        assert_eq!(lines[0].name, "No folder");
        assert_eq!(lines[1].name, "demo-api");
    }

    #[test]
    fn days_hours_and_the_local_share_are_counted() {
        let now = CLOCK.now;
        let entries = [
            turn(now - 2 * DAY, Agent::Claude, 100, 10, Some(0.01)),
            turn(now - 2 * DAY + 60, Agent::Qwen, 300, 30, Some(0.0)),
            turn(now, Agent::Local, 50, 5, None),
            turn(now - 40 * DAY, Agent::Claude, 7, 7, None),
        ];
        let days = by_day(&entries, CLOCK, 30);
        assert_eq!(days.len(), 30);
        assert_eq!(days[29].day, CLOCK.today());
        assert_eq!(days[29].total(), 55);
        assert_eq!(days[27].tokens[0], 110);
        assert_eq!(days[27].tokens[4], 330);
        assert_eq!(days[27].turns, 2);
        assert_eq!(days[28].total(), 0);
        let all: Vec<&Entry> = entries.iter().collect();
        let share = local_share(&all);
        assert_eq!((share.local_turns, share.turns), (2, 4));
        assert_eq!((share.local_tokens, share.tokens), (385, 509));
        assert_eq!(busiest_hours(&all, CLOCK), [(13, 4)]);
        assert_eq!(local_share(&[]), Share::default());
        assert!(busiest_hours(&[], CLOCK).is_empty());
    }
}
