//! The checks to run on a branch before a pull request is opened. Each
//! reads what git already printed, so none needs the network.

use super::local::{Commit, FileChange};
use super::rules::LARGE;

/// The Conventional Commit types a subject may begin with.
pub const TYPES: [&str; 11] = [
    "feat", "fix", "chore", "docs", "ci", "refactor", "test", "perf", "build", "style", "revert",
];

/// File endings that are pictures, which the size limit leaves out.
const PICTURES: [&str; 8] = [
    ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".ico", ".svg",
];

/// The check that no message credits a tool or a second author.
pub const CREDITS: &str = "No attribution lines";

/// The outcome of one check, with what broke it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub name: &'static str,
    pub passed: bool,
    /// What it found, or the commits that failed it.
    pub notes: Vec<String>,
}

/// Whether the size limit counts a file. Markdown counts. Pictures and
/// lockfiles do not.
pub fn counted(path: &str) -> bool {
    let lower = path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let lockfile =
        name.ends_with(".lock") || name.ends_with("-lock.json") || name.ends_with("-lock.yaml");
    !lockfile && !PICTURES.iter().any(|ending| name.ends_with(ending))
}

/// The changed lines the size limit counts.
pub fn counted_lines(files: &[FileChange]) -> u32 {
    let counted = files.iter().filter(|file| counted(&file.path));
    counted
        .filter_map(|file| file.lines)
        .map(|(added, removed)| added + removed)
        .sum()
}

/// `type(scope): words` with a known type, an optional scope, an optional
/// `!`, and no full stop at the end.
pub fn conventional(subject: &str) -> bool {
    let Some((head, words)) = subject.split_once(": ") else {
        return false;
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => (kind, rest.strip_suffix(')')),
        None => (head, Some("scope")),
    };
    let scoped = scope.is_some_and(|scope| !scope.is_empty() && !scope.contains(['(', ')', ' ']));
    TYPES.contains(&kind) && scoped && !words.trim().is_empty() && !words.ends_with('.')
}

/// A line that credits a tool or a second author.
pub fn attribution(message: &str) -> Option<&str> {
    let credits = |line: &&str| {
        let lower = line.trim().to_lowercase();
        lower.starts_with("co-authored-by:") || lower.contains("generated with")
    };
    message.lines().find(credits).map(str::trim)
}

fn named(commit: &Commit) -> String {
    let short: String = commit.hash.chars().take(7).collect();
    format!("{short} {}", commit.subject)
}

/// Runs every check. `identity` is the name and email the repository is
/// set to commit with. A merge commit's subject is not checked.
pub fn run(files: &[FileChange], commits: &[Commit], identity: &(String, String)) -> Vec<Outcome> {
    let lines = counted_lines(files);
    let failing = |fails: &dyn Fn(&Commit) -> Option<String>| -> Vec<String> {
        commits.iter().filter_map(fails).collect()
    };
    let subjects = failing(&|commit| {
        let merge = commit.subject.starts_with("Merge ");
        (!merge && !conventional(&commit.subject)).then(|| named(commit))
    });
    let authors = failing(&|commit| {
        let mine = commit.author == identity.0 && commit.email == identity.1;
        (!mine).then(|| format!("{}: {} <{}>", named(commit), commit.author, commit.email))
    });
    let credits = failing(&|commit| {
        let message = format!("{}\n{}", commit.subject, commit.body);
        attribution(&message).map(|line| format!("{}: {line}", named(commit)))
    });
    let unset = identity.0.is_empty() || identity.1.is_empty();
    vec![
        Outcome {
            name: "Size",
            passed: lines <= LARGE,
            notes: vec![format!("{lines} changed lines, limit {LARGE}")],
        },
        Outcome {
            name: "Commit subjects",
            passed: subjects.is_empty(),
            notes: subjects,
        },
        Outcome {
            name: "Commit author",
            passed: authors.is_empty() && !unset,
            notes: match unset {
                true => vec![String::from("user.name or user.email is not set here")],
                false => authors,
            },
        },
        Outcome {
            name: CREDITS,
            passed: credits.is_empty(),
            notes: credits,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(hash: &str, subject: &str, body: &str) -> Commit {
        Commit {
            hash: hash.into(),
            author: "Demo Person".into(),
            email: "demo@example.com".into(),
            subject: subject.into(),
            body: body.into(),
        }
    }

    fn file(path: &str, added: u32, removed: u32) -> FileChange {
        FileChange {
            path: path.into(),
            lines: Some((added, removed)),
        }
    }

    fn me() -> (String, String) {
        ("Demo Person".into(), "demo@example.com".into())
    }

    #[test]
    fn the_size_counts_markdown_and_leaves_out_pictures_and_lockfiles() {
        let files = [
            file("src/import/rows.rs", 300, 40),
            file("docs/import.md", 50, 10),
            file("Cargo.lock", 900, 900),
            file("web/pnpm-lock.yaml", 500, 0),
            file("docs/images/Shot.PNG", 0, 0),
            file("assets/mark.svg", 80, 0),
            FileChange {
                path: "data.bin".into(),
                lines: None,
            },
        ];
        assert_eq!(counted_lines(&files), 400);
        let outcomes = run(&files, &[], &me());
        assert!(outcomes[0].passed);
        assert_eq!(outcomes[0].notes, ["400 changed lines, limit 400"]);
        let over = [file("src/a.rs", 401, 0)];
        assert!(!run(&over, &[], &me())[0].passed);
    }

    #[test]
    fn a_subject_is_conventional_only_with_a_known_type_and_no_full_stop() {
        for good in [
            "feat(import): keep blank dates",
            "fix: stop",
            "docs(read-me)!: move",
            "chore!: drop it",
        ] {
            assert!(conventional(good), "{good}");
        }
        for bad in [
            "Added notes.",
            "feat(import): keep blank dates.",
            "feature: x",
            "feat(): x",
            "feat(a b): x",
            "feat:x",
            "feat: ",
            "wip",
        ] {
            assert!(!conventional(bad), "{bad}");
        }
    }

    #[test]
    fn each_failed_check_names_the_commit_that_failed_it() {
        let mut tool = commit(
            "bbb2222222",
            "Added notes.",
            "Co-Authored-By: Other Tool <tool@example.org>",
        );
        tool.author = "Other Tool".into();
        tool.email = "tool@example.org".into();
        let commits = [
            commit("aaa1111111", "fix(import): keep blank dates", "Why."),
            tool,
            commit(
                "ccc3333333",
                "Merge branch 'trunk' into fix/blank-dates",
                "",
            ),
            commit("ddd4444444", "docs: say how", "Generated with a tool"),
        ];
        let outcomes = run(&[], &commits, &me());
        let failed: Vec<&str> = outcomes
            .iter()
            .filter(|outcome| !outcome.passed)
            .map(|outcome| outcome.name)
            .collect();
        assert_eq!(
            failed,
            ["Commit subjects", "Commit author", "No attribution lines"]
        );
        assert_eq!(outcomes[1].notes, ["bbb2222 Added notes."]);
        assert_eq!(
            outcomes[2].notes,
            ["bbb2222 Added notes.: Other Tool <tool@example.org>"]
        );
        assert_eq!(
            outcomes[3].notes,
            [
                "bbb2222 Added notes.: Co-Authored-By: Other Tool <tool@example.org>",
                "ddd4444 docs: say how: Generated with a tool"
            ]
        );
    }

    #[test]
    fn clean_commits_pass_and_an_unset_identity_fails_the_author_check() {
        let commits = [commit("aaa1111111", "fix(import): keep blank dates", "")];
        assert!(
            run(&[], &commits, &me())
                .iter()
                .all(|outcome| outcome.passed)
        );
        let unset = run(&[], &commits, &(String::new(), String::new()));
        assert!(!unset[2].passed);
        assert_eq!(unset[2].notes, ["user.name or user.email is not set here"]);
        assert_eq!(attribution("fix: x\n\nBody only."), None);
    }
}
