use super::*;

/// One made-up file with two hunks, one of which removes a line that
/// looks like a header.
pub const TWO_HUNKS: &str = "\
diff --git a/src/rows.rs b/src/rows.rs
index 1111111..2222222 100644
--- a/src/rows.rs
+++ b/src/rows.rs
@@ -10,4 +10,5 @@ fn rows() {
 let a = 1;
--- a/x
+let b = 2;
+let c = 3;
 let d = 4;
 }
@@ -40 +41 @@
-old end
\\ No newline at end of file
+new end
";

fn one(printed: &str) -> File {
    let mut files = parse(printed);
    assert_eq!(files.len(), 1, "{files:?}");
    files.remove(0)
}

#[test]
fn lines_are_numbered_on_each_side_and_counts_decide_what_is_content() {
    let file = one(TWO_HUNKS);
    assert_eq!((file.added(), file.removed()), (3, 2));
    let first = &file.hunks[0];
    assert_eq!(first.heading, "fn rows() {");
    let read: Vec<(Option<u32>, Option<u32>, &str)> = first
        .lines
        .iter()
        .map(|line| (line.old, line.new, line.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (Some(10), Some(10), "let a = 1;"),
            (Some(11), None, "-- a/x"),
            (None, Some(11), "let b = 2;"),
            (None, Some(12), "let c = 3;"),
            (Some(12), Some(13), "let d = 4;"),
            (Some(13), Some(14), "}"),
        ]
    );
    let second = &file.hunks[1];
    assert_eq!((second.old_start, second.new_start), (40, 41));
    assert!(second.lines[0].unended && !second.lines[1].unended);
}

#[test]
fn a_new_a_deleted_and_an_empty_file_are_each_named() {
    let files = parse(
        "diff --git a/new.md b/new.md\nnew file mode 100644\nindex 0000000..1\n--- /dev/null\n+++ b/new.md\n@@ -0,0 +1 @@\n+hi\n\
         diff --git a/old one.md b/old one.md\ndeleted file mode 100644\nindex 1..0000000\n--- a/old one.md\t\n+++ /dev/null\n@@ -1 +0,0 @@\n-hi\n\
         diff --git a/empty file b/empty file\nnew file mode 100644\nindex 0000000..e69de29\n",
    );
    let read: Vec<(&str, Change, u32)> = files
        .iter()
        .map(|file| (file.path.as_str(), file.change, file.changed()))
        .collect();
    assert_eq!(
        read,
        [
            ("new.md", Change::Added, 1),
            ("old one.md", Change::Deleted, 1),
            ("empty file", Change::Added, 0)
        ]
    );
}

#[test]
fn a_moved_file_keeps_both_names_with_or_without_a_change() {
    let moved = one(
        "diff --git a/src/a.rs b/src/b c.rs\nsimilarity index 100%\nrename from src/a.rs\nrename to src/b c.rs\n",
    );
    assert_eq!(
        (moved.path.as_str(), moved.was.as_deref(), moved.change),
        ("src/b c.rs", Some("src/a.rs"), Change::Renamed)
    );
    let edited = one(
        "diff --git a/a.rs b/b.rs\nsimilarity index 90%\nrename from a.rs\nrename to b.rs\nindex 1..2 100644\n--- a/a.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-one\n+two\n",
    );
    assert_eq!(
        (edited.path.as_str(), edited.was.as_deref()),
        ("b.rs", Some("a.rs"))
    );
    assert_eq!(edited.changed(), 2);
}

#[test]
fn a_binary_file_a_mode_change_and_a_quoted_name_are_read() {
    let binary = one(
        "diff --git a/shot.png b/shot.png\nindex 1..2 100644\nBinary files a/shot.png and b/shot.png differ\n",
    );
    assert!(binary.binary && binary.hunks.is_empty());
    assert_eq!(
        (binary.path.as_str(), binary.index.as_str()),
        ("shot.png", "1..2 100644")
    );
    let mode = one("diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n");
    assert_eq!(mode.mode, Some(("100644".into(), "100755".into())));
    assert_eq!(mode.path, "run.sh");
    let quoted = one(
        "diff --git \"a/caf\\303\\251 \\\"x\\\".md\" \"b/caf\\303\\251 \\\"x\\\".md\"\nold mode 100644\nnew mode 100755\n",
    );
    assert_eq!(quoted.path, "caf\u{e9} \"x\".md");
}

#[test]
fn odd_text_never_stops_the_reader() {
    assert!(parse("").is_empty());
    assert!(parse("warning: something\n\n").is_empty());
    let file = one("diff --git a/x b/x\nsome new header\n@@ nonsense @@\n@@ -1,9 +1,9 @@\n one\n");
    // The diff was cut short: what came is kept, and an empty last line
    // counts as an empty unchanged one, as some mailers strip the space.
    assert_eq!(file.hunks[0].lines[0].text, "one");
    let windows = one("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-one\r\n+one\n");
    assert_eq!(windows.hunks[0].lines[0].text, "one\r");
    assert_eq!(windows.hunks[0].lines[1].text, "one");
}

#[test]
fn a_very_large_diff_is_read_in_full_and_soon() {
    let mut printed = String::from("diff --git a/big b/big\n--- a/big\n+++ b/big\n");
    printed.push_str("@@ -0,0 +1,200000 @@\n");
    for number in 0..200_000 {
        printed.push_str(&format!("+line {number} of a file that is far too long\n"));
    }
    let started = std::time::Instant::now();
    let file = one(&printed);
    assert_eq!(file.added(), 200_000);
    assert_eq!(
        file.hunks[0].lines.last().and_then(|line| line.new),
        Some(200_000)
    );
    // Generous, for a busy machine and a build with no optimisation.
    assert!(started.elapsed().as_secs() < 5);
}
