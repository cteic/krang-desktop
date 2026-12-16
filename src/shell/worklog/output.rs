//! A day's two sides, per project: the hours the person worked, and what
//! the agents ran.
//!
//! Nothing here is estimated. The person's hours are worklog entries. An
//! agent's run time is the sum of the turn lengths the token ledger
//! recorded: a turn written before lengths were kept has none, and is
//! counted apart, never as zero seconds. Tokens and cost are what each
//! CLI printed. Lines of code are shown as what git counted and are not a
//! measure of how much was done.

use super::totals::{Names, overlap};
use super::zone::Zone;
use super::{Log, gitlog};
use crate::shell::ledger;
use crate::shell::spend::project_folder;

/// One project on one stretch of days.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// The project's folder. Two projects may have the same name.
    pub folder: String,
    /// The project's name, as the worklog pane shows it.
    pub project: String,
    /// The person's hours, in seconds.
    pub hours: u64,
    /// The agents' run time: the sum of the turn lengths that were kept.
    pub agent_seconds: u64,
    pub turns: u64,
    /// Turns with no length kept. They are in `turns` and add nothing to
    /// `agent_seconds`.
    pub unrecorded: u64,
    /// Tokens, summed over the turns whose CLI gave them.
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// None when no turn's CLI gave a cost.
    pub cost_usd: Option<f64>,
    /// What git counted. None when the project's repository was not read.
    pub git: Option<gitlog::Counted>,
}

impl Row {
    /// Agent run time for each hour of the person's time, in seconds. None
    /// when the person logged no time, or no turn has a length: a ratio
    /// over nothing would be made up.
    pub fn agent_per_hour(&self) -> Option<u64> {
        let timed = self.turns - self.unrecorded;
        (self.hours > 0 && timed > 0).then(|| self.agent_seconds * 3600 / self.hours)
    }

    fn add(&mut self, other: &Row) {
        self.hours += other.hours;
        self.agent_seconds += other.agent_seconds;
        self.turns += other.turns;
        self.unrecorded += other.unrecorded;
        self.tokens_in += other.tokens_in;
        self.tokens_out += other.tokens_out;
        self.cost_usd = match (self.cost_usd, other.cost_usd) {
            (None, None) => None,
            (mine, theirs) => Some(mine.unwrap_or(0.0) + theirs.unwrap_or(0.0)),
        };
        self.git = match (self.git.take(), &other.git) {
            (Some(mine), Some(theirs)) => Some(mine.plus(theirs)),
            (mine, theirs) => mine.or_else(|| theirs.clone()),
        };
    }
}

fn row<'a>(rows: &'a mut Vec<Row>, folder: &str) -> &'a mut Row {
    let found = rows.iter().position(|row| row.folder == folder);
    let at = found.unwrap_or_else(|| {
        rows.push(Row {
            folder: folder.to_string(),
            ..Row::default()
        });
        rows.len() - 1
    });
    &mut rows[at]
}

/// Each project with hours or turns on the local days `from` up to but not
/// including `to`, by name. `git` holds what was counted in each
/// project's repository, by the project's folder.
pub fn rows(
    log: &Log,
    turns: &[ledger::Entry],
    projects: &[String],
    zone: &Zone,
    (from, to): (i64, i64),
    now: u64,
    git: &[(String, gitlog::Counted)],
) -> Vec<Row> {
    let (start, end) = (zone.day_start(from), zone.day_start(to));
    let mut rows: Vec<Row> = Vec::new();
    for record in log.entries() {
        let seconds = overlap(record, start, end, now);
        if seconds > 0 {
            row(&mut rows, &record.project).hours += seconds;
        }
    }
    let on_days = |turn: &&ledger::Entry| (from..to).contains(&zone.day(turn.at as i64));
    for turn in turns.iter().filter(on_days) {
        let row = row(
            &mut rows,
            &project_folder(turn.directory.as_deref(), projects),
        );
        row.turns += 1;
        match turn.seconds {
            Some(seconds) => row.agent_seconds += seconds,
            None => row.unrecorded += 1,
        }
        row.tokens_in += turn.usage.input_tokens.unwrap_or(0);
        row.tokens_out += turn.usage.output_tokens.unwrap_or(0);
        if let Some(cost) = turn.usage.cost_usd {
            row.cost_usd = Some(row.cost_usd.unwrap_or(0.0) + cost);
        }
    }
    for (project, counted) in git {
        if counted.commits > 0 || rows.iter().any(|row| row.folder == *project) {
            row(&mut rows, project).git = Some(counted.clone());
        }
    }
    let names = Names::all(log, turns, projects);
    for row in &mut rows {
        row.project = names.name(&row.folder);
    }
    rows.sort_by(|a, b| a.project.cmp(&b.project));
    rows
}

/// Every row added up, under the name "All projects".
pub fn sum(rows: &[Row]) -> Row {
    let mut all = Row {
        project: String::from("All projects"),
        ..Row::default()
    };
    rows.iter().for_each(|row| all.add(row));
    all
}

#[cfg(test)]
mod tests {
    use super::super::zone::DAY;
    use super::super::{Draft, Kind};
    use super::*;
    use crate::chat::Agent;
    use crate::chat::event::Usage;

    /// 09:00 UTC on Monday 2 March 2026.
    const MONDAY: u64 = 1_772_442_000;
    const API: &str = "/Users/demo/src/demo-api";
    const TIDES: &str = "/Users/demo/src/tide-times";

    fn log() -> Log {
        let mut log = Log::default();
        for (project, start, end) in [(API, 0, 7200), (TIDES, 7200, 9000), (API, 86_400, 90_000)] {
            let draft = Draft {
                project: project.to_string(),
                start: MONDAY + start,
                end: MONDAY + end,
                note: String::new(),
            };
            let record = log.add(Kind::Entry, draft, MONDAY).unwrap();
            log.put(record);
        }
        log
    }

    fn turn(at: u64, folder: &str, seconds: Option<u64>, cost: Option<f64>) -> ledger::Entry {
        ledger::Entry {
            at: MONDAY + at,
            agent: Agent::Claude,
            model: None,
            directory: Some(folder.to_string()),
            seconds,
            billing: crate::chat::billing::Billing::Login,
            usage: Usage {
                cost_usd: cost,
                input_tokens: Some(1000),
                output_tokens: Some(200),
            },
        }
    }

    fn day_rows(turns: &[ledger::Entry]) -> Vec<Row> {
        let zone = Zone::fixed("UTC", 0);
        let day = zone.day(MONDAY as i64);
        let projects = [API.to_string(), TIDES.to_string()];
        rows(&log(), turns, &projects, &zone, (day, day + 1), MONDAY, &[])
    }

    #[test]
    fn a_day_has_both_sides_for_each_project() {
        let turns = [
            turn(600, API, Some(900), Some(0.25)),
            turn(1800, "/Users/demo/src/demo-api/src", Some(2700), Some(0.5)),
            turn(2400, TIDES, Some(60), None),
            turn(86_400, API, Some(999), None),
        ];
        let rows = day_rows(&turns);
        assert_eq!(rows.len(), 2);
        let api = &rows[0];
        assert_eq!((api.project.as_str(), api.hours), ("demo-api", 7200));
        assert_eq!((api.turns, api.agent_seconds, api.unrecorded), (2, 3600, 0));
        assert_eq!((api.tokens_in, api.tokens_out), (2000, 400));
        assert_eq!(api.cost_usd, Some(0.75));
        // An hour of agent run time over two of the person's hours.
        assert_eq!(api.agent_per_hour(), Some(1800));
        assert_eq!(rows[1].cost_usd, None, "no cost given is not a cost of 0");
        assert_eq!(api.git, None, "git was not read");

        let all = sum(&rows);
        assert_eq!((all.hours, all.agent_seconds, all.turns), (9000, 3660, 3));
        assert_eq!(all.cost_usd, Some(0.75));
    }

    #[test]
    fn two_projects_in_folders_with_one_name_have_a_row_each() {
        let mut log = Log::default();
        let projects = ["demo-api", "tide-times"].map(|name| format!("/Users/demo/src/{name}/web"));
        for (project, hours) in projects.iter().zip([1, 2]) {
            let draft = Draft {
                project: project.clone(),
                start: MONDAY,
                end: MONDAY + hours * 3600,
                note: String::new(),
            };
            let record = log.add(Kind::Entry, draft, MONDAY).unwrap();
            log.put(record);
        }
        let zone = Zone::fixed("UTC", 0);
        let day = zone.day(MONDAY as i64);
        let turns = [turn(600, &projects[1], Some(60), None)];
        let counted = |commits| gitlog::Counted {
            commits,
            ..gitlog::Counted::default()
        };
        let git = [
            (projects[0].clone(), counted(3)),
            (projects[1].clone(), counted(4)),
        ];
        let days = (day, day + 1);
        let rows = rows(&log, &turns, &projects, &zone, days, MONDAY, &git);
        let shown = |row: &Row| {
            let commits = row.git.as_ref().map_or(0, |git| git.commits);
            (row.project.clone(), row.hours, row.turns, commits)
        };
        assert_eq!(
            rows.iter().map(shown).collect::<Vec<_>>(),
            [
                (String::from("demo-api/web"), 3600, 0, 3),
                (String::from("tide-times/web"), 7200, 1, 4),
            ]
        );
    }

    #[test]
    fn a_turn_with_no_length_is_counted_apart_and_never_as_zero() {
        let turns = [
            turn(600, API, None, None),
            turn(1200, API, Some(600), None),
            turn(1800, TIDES, None, None),
        ];
        let rows = day_rows(&turns);
        assert_eq!((rows[0].turns, rows[0].unrecorded), (2, 1));
        assert_eq!(rows[0].agent_seconds, 600);
        assert_eq!(rows[0].agent_per_hour(), Some(300));
        // Every turn of tide-times lacks a length: no ratio is shown.
        assert_eq!((rows[1].turns, rows[1].unrecorded), (1, 1));
        assert_eq!(rows[1].agent_per_hour(), None);
    }

    #[test]
    fn agents_with_no_hours_beside_them_get_a_row_and_no_ratio() {
        let turns = [turn(600, "/Users/demo/src/ledger-app", Some(120), None)];
        let rows = day_rows(&turns);
        let other = rows.iter().find(|row| row.project == "ledger-app").unwrap();
        assert_eq!((other.hours, other.agent_seconds), (0, 120));
        assert_eq!(other.agent_per_hour(), None);
    }

    #[test]
    fn a_week_adds_its_days_and_git_counts_join_by_project_folder() {
        let zone = Zone::fixed("UTC", 0);
        let day = zone.day(MONDAY as i64);
        let projects = [API.to_string(), TIDES.to_string()];
        let counted = gitlog::Counted {
            commits: 3,
            files: 4,
            added: 120,
            removed: 30,
            in_sessions: 2,
        };
        let git = [
            (String::from(API), counted.clone()),
            (
                String::from("/Users/demo/src/quiet-repo"),
                gitlog::Counted::default(),
            ),
        ];
        let turns = [turn(86_400 + 60, API, Some(300), None)];
        let week = (day, day + 7);
        let rows = rows(
            &log(),
            &turns,
            &projects,
            &zone,
            week,
            MONDAY + 2 * DAY as u64,
            &git,
        );
        assert_eq!(rows.len(), 2, "a repository with nothing in it has no row");
        assert_eq!((rows[0].hours, rows[0].turns), (10_800, 1));
        assert_eq!(rows[0].git, Some(counted));
        assert_eq!(rows[1].git, None);
    }
}
