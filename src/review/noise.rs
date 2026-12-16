//! Which files of a change are folded because nobody wrote them, and which
//! lines deserve a second look. Both are guesses from names and words, so
//! the screen always says the reason and the person can open anything.

use super::diff::{Change, File, Sign};

/// Why a file is folded, or None for one a person should read.
pub fn folded(file: &File) -> Option<&'static str> {
    let lower = file.path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let lock = name.ends_with(".lock")
        || name.ends_with("-lock.json")
        || name.ends_with("-lock.yaml")
        || matches!(
            name,
            "go.sum" | "npm-shrinkwrap.json" | "bun.lockb" | "package.resolved"
        );
    if lock {
        return Some("Lock file");
    }
    let within = |folder: &str| {
        lower.starts_with(&format!("{folder}/")) || lower.contains(&format!("/{folder}/"))
    };
    if name.ends_with(".snap") || within("__snapshots__") || within("snapshots") {
        return Some("Snapshot");
    }
    if file.binary {
        return Some("Binary file");
    }
    let generated = [
        ".min.js", ".min.css", ".map", ".pb.go", "_pb2.py", ".g.dart",
    ]
    .iter()
    .any(|ending| name.ends_with(ending))
        || name.contains(".generated.")
        || within("generated")
        || within("dist");
    // The mark generators leave counts only in a comment at the top.
    let top = file
        .lines()
        .filter(|line| line.new.is_some_and(|at| at < 6));
    let marked = top.into_iter().any(|line| {
        let words = line.text.to_lowercase();
        let comment = words
            .trim_start()
            .starts_with(['/', '#', '*', '<', ';', '-']);
        comment
            && (words.contains("@generated")
                || words.contains("do not edit")
                || words.contains("code generated"))
    });
    if generated || marked {
        return Some("Generated file");
    }
    if file.hunks.is_empty() {
        return Some(match file.change {
            Change::Renamed => "Moved with no change",
            Change::Copied => "Copied with no change",
            Change::Added => "New and empty",
            _ if file.mode.is_some() => "Only its file mode changed",
            _ => "No lines to show",
        });
    }
    None
}

/// What to look for in an added line, and why. Each is a way for code that
/// reads well to switch a check off or to hide a failure.
const ADDED: [(&str, &str); 18] = [
    ("#[ignore", "skips a test"),
    (".skip(", "skips a test"),
    (".only(", "runs one test only"),
    ("xit(", "skips a test"),
    ("pytest.mark.skip", "skips a test"),
    ("#[allow(", "silences a lint"),
    ("eslint-disable", "silences a lint"),
    ("noqa", "silences a lint"),
    ("@ts-ignore", "silences the type checker"),
    ("@ts-expect-error", "silences the type checker"),
    ("@ts-nocheck", "silences the type checker"),
    (" as any", "silences the type checker"),
    ("unsafe {", "unsafe code"),
    ("--no-verify", "skips the hooks"),
    ("|| true", "hides a failed command"),
    ("continue-on-error", "hides a failed step"),
    ("todo!(", "not finished"),
    ("unimplemented!(", "not finished"),
];

/// Why an added or removed line deserves a second look, when it does.
pub fn second_look(sign: Sign, text: &str) -> Option<&'static str> {
    match sign {
        Sign::Same => None,
        Sign::Added => {
            // A list of these words, as in this file, is not a use of one.
            let found = |(mark, _): &&(&str, &str)| {
                text.find(mark)
                    .is_some_and(|at| text[..at].matches('"').count().is_multiple_of(2))
            };
            ADDED.iter().find(found).map(|(_, why)| *why)
        }
        Sign::Removed => {
            let line = text.trim_start();
            let checks = ["assert", "expect(", "#[test]", "def test_", "it(", "test("];
            checks
                .iter()
                .any(|start| line.starts_with(start))
                .then_some("removes a check")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::diff::parse;
    use super::*;

    fn file(path: &str, body: &str) -> File {
        let head = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n");
        parse(&format!("{head}{body}")).remove(0)
    }

    #[test]
    fn a_file_nobody_wrote_is_folded_and_says_why() {
        let one = "@@ -1 +1 @@\n-a\n+b\n";
        for (path, why) in [
            ("Cargo.lock", Some("Lock file")),
            ("web/pnpm-lock.yaml", Some("Lock file")),
            ("src/__snapshots__/a.ts", Some("Snapshot")),
            ("tests/report.snap", Some("Snapshot")),
            ("api/types.generated.ts", Some("Generated file")),
            ("dist/app.js", Some("Generated file")),
            ("src/lock.rs", None),
            ("src/distance/mod.rs", None),
            ("README.md", None),
        ] {
            assert_eq!(folded(&file(path, one)), why, "{path}");
        }
        let marked = "@@ -1 +1,2 @@\n-a\n+// Code generated by a tool. DO NOT EDIT.\n+b\n";
        assert_eq!(folded(&file("api.go", marked)), Some("Generated file"));
        // The words in the middle of a file say nothing about the file.
        let later = "@@ -90 +90 @@\n-a\n+// do not edit this by hand\n";
        assert_eq!(folded(&file("api.go", later)), None);
        let quoted = "@@ -1 +1 @@\n-a\n+let words = \"do not edit\";\n";
        assert_eq!(folded(&file("api.rs", quoted)), None);
    }

    #[test]
    fn a_file_with_no_lines_says_what_happened_to_it() {
        let moved = "diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b\n";
        assert_eq!(folded(&parse(moved)[0]), Some("Moved with no change"));
        let mode = "diff --git a/a b/a\nold mode 100644\nnew mode 100755\n";
        assert_eq!(folded(&parse(mode)[0]), Some("Only its file mode changed"));
        let shot = "diff --git a/a.png b/a.png\nBinary files a/a.png and b/a.png differ\n";
        assert_eq!(folded(&parse(shot)[0]), Some("Binary file"));
    }

    #[test]
    fn a_line_that_switches_a_check_off_is_pointed_at() {
        for (sign, text, why) in [
            (Sign::Added, "    #[ignore]", Some("skips a test")),
            (
                Sign::Added,
                "// eslint-disable-next-line",
                Some("silences a lint"),
            ),
            (
                Sign::Added,
                "cargo test || true",
                Some("hides a failed command"),
            ),
            (
                Sign::Removed,
                "    assert_eq!(a, b);",
                Some("removes a check"),
            ),
            (Sign::Added, "    assert_eq!(a, b);", None),
            (Sign::Removed, "    #[ignore]", None),
            (Sign::Added, "    (\"#[ignore\", \"skips\"),", None),
            (Sign::Same, "#[allow(dead_code)]", None),
        ] {
            assert_eq!(second_look(sign, text), why, "{text}");
        }
    }
}
