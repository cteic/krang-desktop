//! A size to plan an issue at, from how finished issues went against their
//! own estimates.
//!
//! Every figure here is counted from what the tracker holds: the estimate
//! someone typed on an issue and what each run on it logged. Nothing is
//! made up. A group with fewer than [`MIN_SAMPLE`] issues gives no figure,
//! and an issue whose runs leave a figure out is left out for that figure,
//! because its total would be too low.

use super::Issue;

/// The fewest finished issues a figure may rest on.
pub const MIN_SAMPLE: usize = 5;

/// What is sized: an agent's working time, or tokens of every kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Hours,
    Tokens,
}

/// The middle of a set of figures and the range the middle half falls in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    /// The 25th percentile.
    pub low: f64,
    pub median: f64,
    /// The 75th percentile.
    pub high: f64,
    pub count: usize,
}

/// A point between the sorted figures, by straight line between the two
/// nearest. The quartiles of 1, 2, 3, 4 are 1.75 and 3.25.
fn quantile(sorted: &[f64], share: f64) -> f64 {
    let place = share * (sorted.len() - 1) as f64;
    let (below, above) = (place.floor() as usize, place.ceil() as usize);
    sorted[below] + (sorted[above] - sorted[below]) * (place - below as f64)
}

/// The spread of some figures, or none of no figures.
pub fn spread(values: &[f64]) -> Option<Spread> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    Some(Spread {
        low: quantile(&sorted, 0.25),
        median: quantile(&sorted, 0.5),
        high: quantile(&sorted, 0.75),
        count: sorted.len(),
    })
}

/// What the runs on an issue add up to, in hours or tokens. None when
/// there is no run, or when a run does not state the figure.
pub fn actual(issue: &Issue, unit: Unit) -> Option<f64> {
    let stated = |run: &super::Run| match unit {
        Unit::Hours => run.minutes.map(|minutes| minutes as f64 / 60.0),
        Unit::Tokens => run.tokens.map(|tokens| tokens as f64),
    };
    let figures: Option<Vec<f64>> = issue.runs.iter().map(stated).collect();
    figures
        .filter(|figures| !figures.is_empty())
        .map(|figures| figures.iter().sum())
}

/// The size someone predicted for an issue.
pub fn estimate(issue: &Issue, unit: Unit) -> Option<f64> {
    match unit {
        Unit::Hours => issue.estimate_hours,
        Unit::Tokens => issue.estimate_tokens.map(|tokens| tokens as f64),
    }
}

/// The one worker every run on an issue is by. An issue two workers ran
/// says nothing clear about either, so it has none.
pub fn sole_actor(issue: &Issue) -> Option<&str> {
    let first = issue.runs.first()?.actor.as_str();
    let all = issue.runs.iter().all(|run| run.actor == first);
    (all && !first.is_empty()).then_some(first)
}

/// Actual over estimate, for each finished issue this worker ran alone
/// that has both.
pub fn ratios(finished: &[Issue], actor: &str, unit: Unit) -> Vec<f64> {
    let ratio = |issue: &Issue| {
        let by_actor = sole_actor(issue) == Some(actor);
        let (actual, estimate) = (actual(issue, unit)?, estimate(issue, unit)?);
        by_actor.then_some(actual / estimate)
    };
    finished.iter().filter_map(ratio).collect()
}

/// What can honestly be said about the size of an issue for one worker.
#[derive(Debug, Clone, PartialEq)]
pub enum Suggestion {
    /// The estimate, and how this worker's finished issues went against
    /// theirs. `plan` is the estimate times the median.
    Scaled {
        estimate: f64,
        ratio: Spread,
        plan: f64,
    },
    /// The estimate alone: this worker has `count` finished issues to
    /// compare, which is too few.
    Unscaled { estimate: f64, count: usize },
    /// No estimate. What finished issues with one of its labels took, by
    /// any worker.
    Label { label: String, actual: Spread },
    /// No estimate and too little history. No figure.
    Nothing,
}

impl Suggestion {
    /// The size to lay the issue out at, when there is one: the scaled
    /// estimate, the estimate as written, or the label's median.
    pub fn planned(&self) -> Option<f64> {
        match self {
            Suggestion::Scaled { plan, .. } => Some(*plan),
            Suggestion::Unscaled { estimate, .. } => Some(*estimate),
            Suggestion::Label { actual, .. } => Some(actual.median),
            Suggestion::Nothing => None,
        }
    }
}

/// The label of an issue that the most finished issues share, with what
/// those took. A tie goes to the label written first.
fn by_label(issue: &Issue, finished: &[Issue], unit: Unit) -> Option<(String, Spread)> {
    let mut best: Option<(String, Spread)> = None;
    for label in &issue.labels {
        let shares = |other: &&Issue| other.labels.contains(label) && other.id != issue.id;
        let took: Vec<f64> = finished
            .iter()
            .filter(shares)
            .filter_map(|other| actual(other, unit))
            .collect();
        let Some(spread) = spread(&took).filter(|spread| spread.count >= MIN_SAMPLE) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(_, kept)| spread.count > kept.count)
        {
            best = Some((label.clone(), spread));
        }
    }
    best
}

/// The suggestion for an issue if `actor` ran it.
pub fn suggest(issue: &Issue, finished: &[Issue], actor: &str, unit: Unit) -> Suggestion {
    let Some(estimate) = estimate(issue, unit) else {
        return match by_label(issue, finished, unit) {
            Some((label, actual)) => Suggestion::Label { label, actual },
            None => Suggestion::Nothing,
        };
    };
    let past = ratios(finished, actor, unit);
    match spread(&past).filter(|ratio| ratio.count >= MIN_SAMPLE) {
        Some(ratio) => Suggestion::Scaled {
            estimate,
            ratio,
            plan: estimate * ratio.median,
        },
        None => Suggestion::Unscaled {
            estimate,
            count: past.len(),
        },
    }
}

#[cfg(test)]
pub mod fixtures {
    use super::super::{Issue, parse};

    /// A finished issue: its estimate in hours, and one run by `actor` of
    /// so many minutes and tokens.
    pub fn done(id: &str, label: &str, hours: Option<f64>, actor: &str, minutes: u64) -> Issue {
        let estimate = hours.map_or(String::new(), |hours| {
            format!(r#""estimate_agent_hours":{hours},"estimate_tokens":100000,"#)
        });
        let tokens = minutes * 1000;
        let text = format!(
            r#"[{{"id":"{id}","status":"done","labels":["{label}"],{estimate}
               "runs":[{{"actor":"{actor}","agent_minutes":{minutes},"tokens_in":{tokens}}}]}}]"#
        );
        parse(&text).unwrap_or_default().remove(0)
    }

    /// Six issues Claude Code ran at 1.0, 1.5, 1.5, 2.0, 2.0 and 3.0
    /// times a two hour estimate, and two Codex ran.
    pub fn finished() -> Vec<Issue> {
        let claude = [120, 180, 180, 240, 240, 360];
        let mut issues: Vec<Issue> = claude
            .iter()
            .enumerate()
            .map(|(n, minutes)| {
                done(
                    &format!("OLD-{n}"),
                    "import",
                    Some(2.0),
                    "claude-code",
                    *minutes,
                )
            })
            .collect();
        issues.push(done("OLD-10", "export", Some(1.0), "codex", 90));
        issues.push(done("OLD-11", "export", Some(1.0), "codex", 30));
        issues
    }

    /// An open issue with this estimate in hours and this label.
    pub fn open(id: &str, label: &str, hours: Option<f64>) -> Issue {
        let mut issue = done(id, label, hours, "nobody", 1);
        issue.runs.clear();
        issue.status = String::from("todo");
        issue.estimate_tokens = None;
        issue
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{done, finished, open};
    use super::*;

    #[test]
    fn a_spread_is_the_median_and_the_quartiles_by_straight_line() {
        let spread = spread(&[4.0, 1.0, 3.0, 2.0]).unwrap_or_else(|| unreachable!());
        assert_eq!((spread.low, spread.median, spread.high), (1.75, 2.5, 3.25));
        assert_eq!(spread.count, 4);
        let one = super::spread(&[7.0]).unwrap_or_else(|| unreachable!());
        assert_eq!(
            (one.low, one.median, one.high, one.count),
            (7.0, 7.0, 7.0, 1)
        );
        assert_eq!(super::spread(&[]), None);
        assert_eq!(super::spread(&[f64::NAN]), None);
    }

    #[test]
    fn an_actual_needs_every_run_to_state_the_figure() {
        let mut issue = done("OLD-1", "import", Some(2.0), "claude-code", 90);
        assert_eq!(actual(&issue, Unit::Hours), Some(1.5));
        assert_eq!(actual(&issue, Unit::Tokens), Some(90_000.0));
        // A second run that logged no minutes: the hours are not known.
        let mut silent = issue.runs[0].clone();
        silent.minutes = None;
        issue.runs.push(silent);
        assert_eq!(actual(&issue, Unit::Hours), None);
        assert_eq!(actual(&issue, Unit::Tokens), Some(180_000.0));
        issue.runs.clear();
        assert_eq!(actual(&issue, Unit::Tokens), None);
    }

    #[test]
    fn a_ratio_counts_only_issues_one_worker_ran_alone_with_both_figures() {
        let mut issues = finished();
        assert_eq!(ratios(&issues, "claude-code", Unit::Hours).len(), 6);
        assert_eq!(ratios(&issues, "codex", Unit::Hours), [1.5, 0.5]);
        assert!(ratios(&issues, "qwen-code", Unit::Hours).is_empty());
        // No estimate: nothing to compare.
        issues.push(done("OLD-20", "import", None, "claude-code", 60));
        // Two workers on one issue: it counts for neither.
        let mut shared = done("OLD-21", "import", Some(1.0), "claude-code", 60);
        shared.runs.push(issues[6].runs[0].clone());
        assert_eq!(sole_actor(&shared), None);
        issues.push(shared);
        assert_eq!(ratios(&issues, "claude-code", Unit::Hours).len(), 6);
        assert_eq!(ratios(&issues, "codex", Unit::Hours).len(), 2);
    }

    #[test]
    fn an_estimate_is_scaled_by_the_median_of_enough_history() {
        let issue = open("NEW-1", "import", Some(2.0));
        let Suggestion::Scaled {
            estimate,
            ratio,
            plan,
        } = suggest(&issue, &finished(), "claude-code", Unit::Hours)
        else {
            unreachable!("six issues are enough");
        };
        assert_eq!((estimate, ratio.count), (2.0, 6));
        assert_eq!((ratio.low, ratio.median, ratio.high), (1.5, 1.75, 2.0));
        assert_eq!(plan, 3.5);
    }

    #[test]
    fn too_little_history_gives_the_estimate_and_the_count_and_no_scale() {
        let issue = open("NEW-1", "import", Some(2.0));
        let said = suggest(&issue, &finished(), "codex", Unit::Hours);
        assert_eq!(
            said,
            Suggestion::Unscaled {
                estimate: 2.0,
                count: 2
            }
        );
        assert_eq!(said.planned(), Some(2.0));
        // One short of the minimum is still too few.
        let four = &finished()[..MIN_SAMPLE - 1];
        let said = suggest(&issue, four, "claude-code", Unit::Hours);
        assert_eq!(
            said,
            Suggestion::Unscaled {
                estimate: 2.0,
                count: 4
            }
        );
    }

    #[test]
    fn no_estimate_gives_a_shared_labels_median_or_nothing() {
        let issue = open("NEW-2", "import", None);
        let Suggestion::Label { label, actual } =
            suggest(&issue, &finished(), "codex", Unit::Hours)
        else {
            unreachable!("six finished issues share the label");
        };
        assert_eq!(
            (label.as_str(), actual.count, actual.median),
            ("import", 6, 3.5)
        );
        // Two issues share `export`, and none share `ui`: no figure.
        for label in ["export", "ui"] {
            let issue = open("NEW-3", label, None);
            let said = suggest(&issue, &finished(), "codex", Unit::Hours);
            assert_eq!(said, Suggestion::Nothing);
            assert_eq!(said.planned(), None);
        }
        // An open issue with no token estimate gets the label's tokens.
        let said = suggest(&issue, &finished(), "codex", Unit::Tokens);
        assert_eq!(said.planned(), Some(210_000.0));
    }
}
