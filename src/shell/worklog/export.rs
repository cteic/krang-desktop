//! A day written out as Markdown: the entries, the breaks, and the hours
//! beside what the agents ran.
//!
//! The same input always gives the same text. The words of each figure
//! are here, so the pane's table and the exported file say the same.

use std::path::{Path, PathBuf};

use super::Record;
use super::dayplan::Plan;
use super::output::Row;
use super::session::{Rest, What};
use super::totals::{Names, overlap, spell};
use super::zone::{Zone, clock_text, day_text, weekday};

/// The columns of the output table.
pub const HEAD: [&str; 11] = [
    "Project",
    "Your hours",
    "Agent run time",
    "Turns",
    "Tokens in",
    "Tokens out",
    "Cost",
    "Commits",
    "Files",
    "Lines",
    "Agent time per hour of yours",
];

/// A count with commas between groups of three, as in 12,580.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A run time: seconds under a minute, or hours and minutes.
pub fn run_time(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        seconds => spell(seconds),
    }
}

/// One row of the output table, in the order of [`HEAD`]. A figure that
/// was not recorded says so and is never shown as zero.
pub fn cells(row: &Row) -> [String; 11] {
    let timed = row.turns - row.unrecorded;
    let run = match (row.turns, timed) {
        (0, _) => String::from("none"),
        (_, 0) => String::from("not recorded"),
        _ => run_time(row.agent_seconds),
    };
    let turns = match row.unrecorded {
        0 => row.turns.to_string(),
        unrecorded => format!("{} ({unrecorded} with no length)", row.turns),
    };
    let cost = match row.cost_usd {
        Some(cost) => format!("${cost:.2}"),
        None if row.turns == 0 => String::from("none"),
        None => String::from("not given"),
    };
    let not_read = || String::from("not read");
    let git = row.git.as_ref();
    let commits = git.map_or_else(not_read, |git| match git.in_sessions {
        0 => git.commits.to_string(),
        sessions => format!("{} ({sessions} in sessions)", git.commits),
    });
    let lines = |git: &super::gitlog::Counted| format!("+{} -{}", git.added, git.removed);
    [
        row.project.clone(),
        if row.hours == 0 {
            String::from("none")
        } else {
            spell(row.hours)
        },
        run,
        turns,
        thousands(row.tokens_in),
        thousands(row.tokens_out),
        cost,
        commits,
        git.map_or_else(not_read, |git| git.files.to_string()),
        git.map_or_else(not_read, lines),
        row.agent_per_hour()
            .map_or_else(|| String::from("no ratio"), run_time),
    ]
}

/// What a reader must know to read the table rightly.
pub fn notes(rows: &[Row]) -> Vec<String> {
    let unrecorded: u64 = rows.iter().map(|row| row.unrecorded).sum();
    let commits: u64 = rows
        .iter()
        .filter_map(|row| row.git.as_ref())
        .map(|git| git.commits)
        .sum();
    let mut notes = Vec::new();
    if unrecorded > 0 {
        notes.push(format!(
            "Turns with no length recorded: {unrecorded}. They ran before lengths were kept. They count as turns and add nothing to the run time."
        ));
    }
    if commits > 0 {
        notes.push(String::from(
            "Commits are authored as you whoever typed them, so an agent's commit cannot be told from yours by its author. A commit made in a session worktree that is still there is counted as in a session. The rest are not attributed.",
        ));
        notes.push(String::from(
            "Lines are what git counted. They are not a measure of how much was done.",
        ));
    }
    notes
}

/// Text that cannot break a table: one line, with its pipes escaped.
fn cell(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.replace('\\', "\\\\").replace('|', "\\|")
}

fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let mut text = format!("| {} |\n", head.join(" | "));
    text.push_str(&format!("|{}\n", " --- |".repeat(head.len())));
    for row in rows {
        let cells: Vec<String> = row.iter().map(|text| cell(text)).collect();
        text.push_str(&format!("| {} |\n", cells.join(" | ")));
    }
    text
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Everything one day's export is written from.
pub struct Day<'a> {
    pub day: i64,
    pub zone: &'a Zone,
    pub now: u64,
    /// The entries that touch the day, earliest first.
    pub entries: &'a [&'a Record],
    /// Every break and eye prompt on record. Those of other days are left
    /// out here.
    pub rests: &'a [Rest],
    pub rows: &'a [Row],
    pub plan: Option<&'a Plan>,
    /// What to call each entry's project.
    pub names: &'a Names,
}

/// The day as Markdown. A section with nothing in it is left out.
pub fn render(day: &Day) -> String {
    let zone = day.zone;
    let (from, to) = (zone.day_start(day.day), zone.day_start(day.day + 1));
    let clock = |moment: u64| clock_text(zone.wall(moment as i64));
    let name = WEEKDAYS[weekday(day.day) as usize];
    let mut text = format!("# Work log: {} ({name})\n\n", day_text(day.day));
    let within = |record: &Record| overlap(record, from, to, day.now);
    let total: u64 = day.entries.iter().map(|record| within(record)).sum();
    match day.entries.len() {
        0 => text.push_str("No entries.\n"),
        1 => text.push_str(&format!("Total: {} in 1 entry.\n", spell(total))),
        count => text.push_str(&format!("Total: {} in {count} entries.\n", spell(total))),
    }
    if let Some(plan) = day.plan {
        let stop = plan.stop.map(|stop| clock_text(stop as i64));
        let stop = stop
            .map(|stop| format!(", stop at {stop}"))
            .unwrap_or_default();
        text.push_str(&format!("\nPlan: {}{stop}.\n", spell(plan.target)));
    }
    if !day.entries.is_empty() {
        let rows = day.entries.iter().map(|record| {
            vec![
                clock(record.start),
                record.end.map_or_else(|| String::from("running"), clock),
                spell(within(record)),
                record
                    .mode
                    .map(|mode| mode.label())
                    .unwrap_or_default()
                    .to_string(),
                day.names.name(&record.project),
                record.note.clone(),
            ]
        });
        let rows: Vec<Vec<String>> = rows.collect();
        let head = ["Start", "End", "Length", "Mode", "Project", "Note"];
        text.push_str(&format!("\n{}", table(&head, &rows)));
    }
    let today = |rest: &&Rest| (from..to).contains(&(rest.start as i64));
    let rests: Vec<&Rest> = day.rests.iter().filter(today).collect();
    let breaks: Vec<Vec<String>> = rests
        .iter()
        .filter(|rest| rest.what != What::Eye)
        .map(|rest| {
            let what = format!("{:?}", rest.what).to_lowercase();
            vec![
                clock(rest.start),
                clock(rest.end),
                what,
                rest.mode.label().to_string(),
            ]
        })
        .collect();
    if !breaks.is_empty() {
        text.push_str(&format!(
            "\n## Breaks\n\n{}",
            table(&["Start", "End", "What", "Mode"], &breaks)
        ));
    }
    if !day.rows.is_empty() {
        let rows: Vec<Vec<String>> = day.rows.iter().map(|row| cells(row).to_vec()).collect();
        text.push_str("\n## Your hours and the agents' run time\n\n");
        text.push_str(&table(&HEAD, &rows));
        for note in notes(day.rows) {
            text.push_str(&format!("\n{note}\n"));
        }
    }
    let count = |what: What| rests.iter().filter(|rest| rest.what == what).count();
    let unrecorded: u64 = day.rows.iter().map(|row| row.unrecorded).sum();
    text.push_str(&format!(
        "\nSkips: {}. Postponements: {}. Eye prompts: {}. Emergency exits: {}. Turns with no length recorded: {unrecorded}.\n",
        count(What::Skipped),
        count(What::Postponed),
        count(What::Eye),
        count(What::Aborted),
    ));
    text
}

pub fn file_name(day: i64) -> String {
    format!("worklog-{}.md", day_text(day))
}

/// Writes a day's export into `exports` in the state folder: beside
/// itself first, then renamed into place. Gives where it went.
pub fn write(dir: &Path, day: i64, text: &str) -> std::io::Result<PathBuf> {
    let folder = dir.join("exports");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(file_name(day));
    let beside = folder.join(format!("{}.new", file_name(day)));
    std::fs::write(&beside, text)?;
    std::fs::rename(beside, &file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::super::gitlog::Counted;
    use super::super::timer::Mode;
    use super::*;

    /// 09:00 UTC on Monday 2 March 2026.
    const MONDAY: u64 = 1_772_442_000;

    fn entry(id: u64, start: u64, end: u64, note: &str) -> Record {
        Record {
            id,
            project: String::from("/Users/demo/src/demo-api"),
            start: MONDAY + start,
            end: Some(MONDAY + end),
            note: note.to_string(),
            mode: Some(Mode::Pomodoro),
            ..Record::default()
        }
    }

    fn rest(what: What, start: u64, end: u64) -> Rest {
        Rest {
            what,
            mode: Mode::Pomodoro,
            project: String::new(),
            start: MONDAY + start,
            end: MONDAY + end,
        }
    }

    fn row() -> Row {
        Row {
            folder: String::from("/Users/demo/src/demo-api"),
            project: String::from("demo-api"),
            hours: 3000,
            agent_seconds: 1500,
            turns: 3,
            unrecorded: 1,
            tokens_in: 18_400,
            tokens_out: 2100,
            cost_usd: Some(0.5),
            git: Some(Counted {
                commits: 3,
                files: 4,
                added: 120,
                removed: 30,
                in_sessions: 2,
            }),
        }
    }

    #[test]
    fn a_row_says_what_was_not_recorded_and_never_shows_it_as_zero() {
        assert_eq!(
            cells(&row()),
            [
                "demo-api",
                "50 min",
                "25 min",
                "3 (1 with no length)",
                "18,400",
                "2,100",
                "$0.50",
                "3 (2 in sessions)",
                "4",
                "+120 -30",
                "30 min"
            ]
        );
        let untimed = Row {
            unrecorded: 3,
            agent_seconds: 0,
            cost_usd: None,
            git: None,
            ..row()
        };
        let cells = cells(&untimed);
        assert_eq!(
            (cells[2].as_str(), cells[6].as_str()),
            ("not recorded", "not given")
        );
        assert_eq!(
            (cells[7].as_str(), cells[10].as_str()),
            ("not read", "no ratio")
        );
        let quiet = super::cells(&Row::default());
        assert_eq!(
            (quiet[1].as_str(), quiet[2].as_str(), quiet[6].as_str()),
            ("none", "none", "none")
        );
        assert_eq!(run_time(45), "45 s");
        assert_eq!(notes(&[untimed]).len(), 1);
        assert_eq!(notes(&[row()]).len(), 3);
        assert!(notes(&[Row::default()]).is_empty());
    }

    #[test]
    fn a_day_is_written_with_its_entries_breaks_both_sides_and_a_footer() {
        let zone = Zone::fixed("UTC", 0);
        let entries = [entry(1, 0, 1500, ""), entry(2, 1560, 3060, "a | b\nc")];
        let entries: Vec<&Record> = entries.iter().collect();
        let rests = [
            rest(What::Skipped, 1500, 1560),
            rest(What::Eye, 2760, 2780),
            rest(What::Taken, 3060, 3360),
            // Tuesday's break is not Monday's.
            rest(What::Aborted, 90_000, 90_060),
        ];
        let plan = super::super::dayplan::typed(zone.day(MONDAY as i64), "7.5", "18:00", None, 1);
        let rows = [row()];
        let day = Day {
            day: zone.day(MONDAY as i64),
            zone: &zone,
            now: MONDAY + 4000,
            entries: &entries,
            rests: &rests,
            rows: &rows,
            plan: plan.as_ref().ok(),
            names: &Names::default(),
        };
        let text = render(&day);
        let expected = [
            "# Work log: 2026-03-02 (Monday)",
            "",
            "Total: 50 min in 2 entries.",
            "",
            "Plan: 7 h 30 min, stop at 18:00.",
            "",
            "| Start | End | Length | Mode | Project | Note |",
            "| --- | --- | --- | --- | --- | --- |",
            "| 09:00 | 09:25 | 25 min | Pomodoro | demo-api |  |",
            "| 09:26 | 09:51 | 25 min | Pomodoro | demo-api | a \\| b c |",
            "",
            "## Breaks",
            "",
            "| Start | End | What | Mode |",
            "| --- | --- | --- | --- |",
            "| 09:25 | 09:26 | skipped | Pomodoro |",
            "| 09:51 | 09:56 | taken | Pomodoro |",
            "",
            "## Your hours and the agents' run time",
            "",
        ]
        .join("\n");
        assert!(text.starts_with(&expected), "{text}");
        assert!(text.contains("| demo-api | 50 min | 25 min | 3 (1 with no length) | 18,400 | 2,100 | $0.50 | 3 (2 in sessions) | 4 | +120 -30 | 30 min |\n"));
        assert!(text.contains("\nCommits are authored as you whoever typed them"));
        assert!(text.ends_with(
            "\nSkips: 1. Postponements: 0. Eye prompts: 1. Emergency exits: 0. Turns with no length recorded: 1.\n"
        ));
        assert_eq!(render(&day), text, "the same input gives the same text");
    }

    #[test]
    fn an_empty_day_has_no_empty_sections_and_the_file_is_named_for_the_day() {
        let zone = Zone::fixed("UTC", 0);
        let day = Day {
            day: zone.day(MONDAY as i64),
            zone: &zone,
            now: MONDAY,
            entries: &[],
            rests: &[],
            rows: &[],
            plan: None,
            names: &Names::default(),
        };
        assert_eq!(
            render(&day),
            "# Work log: 2026-03-02 (Monday)\n\nNo entries.\n\nSkips: 0. Postponements: 0. Eye prompts: 0. Emergency exits: 0. Turns with no length recorded: 0.\n"
        );
        let dir = std::env::temp_dir().join(format!("krang-export-{}", std::process::id()));
        let file = write(&dir, day.day, "made up\n").unwrap();
        assert!(file.ends_with("exports/worklog-2026-03-02.md"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "made up\n");
        assert!(!dir.join("exports/worklog-2026-03-02.md.new").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
