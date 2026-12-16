//! Finds file paths in a line of terminal or chat text.
//!
//! [`find`] only reads the text, so it is cheap enough to run on every
//! pointer move. It accepts what is shaped like a path, and [`resolve`]
//! then checks that the file is there. A bare name such as `main.rs`
//! counts only with an extension the files pane knows, so `self.session` and
//! `example.com` do not. A path that wraps onto a second row is not joined.

use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::files::kind::Kind as FileKind;

/// A path found in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The bytes of the line to underline: the path and its `:line:column`,
    /// without quotes or brackets around them.
    pub range: Range<usize>,
    /// The path as written, with shell escapes and `file://` taken off.
    pub text: String,
    pub line_no: Option<u32>,
    pub column: Option<u32>,
}

/// Every path in `line`, from left to right.
pub fn find(line: &str) -> Vec<Found> {
    let quoted = quoted(line);
    let mut found: Vec<Found> = quoted
        .iter()
        .filter_map(|range| parse(line, range.clone()))
        .collect();
    for token in tokens(line) {
        if quoted
            .iter()
            .any(|range| range.start < token.end && token.start < range.end)
        {
            continue;
        }
        found.extend(parse(line, narrow(line, token)));
    }
    found.sort_by_key(|found| found.range.start);
    for found in &mut found {
        if found.line_no.is_none() {
            found.line_no = line_after(&line[found.range.end..]);
        }
    }
    found
}

/// The path under a column of a terminal row. Columns count characters.
pub fn at(line: &str, column: usize) -> Option<Found> {
    let byte = line.char_indices().nth(column).map(|(index, _)| index)?;
    find(line)
        .into_iter()
        .find(|found| found.range.contains(&byte))
}

/// Splits a line on white space. A backslash keeps the next character in
/// the token, so `My\ Notes/a.md` is one token.
fn tokens(line: &str) -> Vec<Range<usize>> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        let breaks = c.is_whitespace() && !escaped;
        escaped = c == '\\' && !escaped;
        match (breaks, start) {
            (true, Some(from)) => {
                tokens.push(from..index);
                start = None;
            }
            (false, None) => start = Some(index),
            _ => {}
        }
    }
    tokens.extend(start.map(|from| from..line.len()));
    tokens
}

/// The insides of quotes that hold a path with a space in it. Every other
/// quoted path has no space, so it is found as a token.
fn quoted(line: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(open) = line[from..].find(['"', '\'', '`']).map(|at| from + at) {
        let inside = open + 1;
        let quote = line.as_bytes()[open] as char;
        from = inside;
        let Some(close) = line[inside..].find(quote).map(|at| inside + at) else {
            continue;
        };
        let text = &line[inside..close];
        let rooted = ["/", "~/", "./", "../"]
            .iter()
            .any(|prefix| text.starts_with(prefix));
        if text.contains(' ')
            && text.trim() == text
            && (rooted || (text.contains('/') && has_extension(text)))
        {
            ranges.push(inside..close);
            from = close + 1;
        }
    }
    ranges
}

/// Cuts what stands in front of a path inside a token: a Markdown link's
/// text, a `--flag=`, and opening quotes and brackets.
fn narrow(line: &str, token: Range<usize>) -> Range<usize> {
    let text = &line[token.clone()];
    let skip = match (text.find("]("), text.find('=')) {
        (Some(at), _) => at + 2,
        (None, Some(at)) if !text[..at].contains('/') => at + 1,
        _ => 0,
    };
    let rest = &text[skip..];
    let trimmed = rest.trim_start_matches(['(', '[', '{', '<', '"', '\'', '`']);
    token.start + skip + rest.len() - trimmed.len()..token.end
}

fn parse(line: &str, range: Range<usize>) -> Option<Found> {
    let text = &line[range.clone()];
    // Any scheme but `file` is a web address, not a path.
    let (body, url) = match text.find("://") {
        Some(_) => (text.strip_prefix("file://")?, true),
        None => (text, false),
    };
    // `file://host/path` names a host first.
    let body = match body.find('/') {
        Some(at) if url => &body[at..],
        _ => body,
    };
    let (length, line_no, column, suffix) = split_suffix(body);
    let raw = trim_end(&body[..length]);
    let (raw, anchor_line) = match raw.split_once('#') {
        Some((before, anchor)) if has_extension(before) => (
            before,
            anchor.strip_prefix('L').and_then(|digits| number(digits).0),
        ),
        _ => (raw, None),
    };
    let path = if url {
        percent_decode(raw)
    } else {
        unescape(raw)
    };
    if !looks_like_path(&path, url) {
        return None;
    }
    let start = range.start + text.len() - body.len();
    let end = match suffix {
        0 => start + trim_end(&body[..length]).len(),
        _ => start + length + suffix,
    };
    Some(Found {
        range: range.start..end,
        text: path,
        line_no: line_no.or(anchor_line),
        column,
    })
}

/// The digits a string starts with, and how many bytes they take.
fn number(text: &str) -> (Option<u32>, usize) {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    (text[..digits].parse().ok(), digits)
}

/// Where the path ends, and the position after it: `:12`, `:12:5` or the
/// `(12,5)` that tsc prints. The last number is the length of that suffix.
fn split_suffix(body: &str) -> (usize, Option<u32>, Option<u32>, usize) {
    for (index, c) in body.char_indices() {
        let rest = &body[index + c.len_utf8()..];
        if c == ':' {
            let (Some(line), used) = number(rest) else {
                return (index, None, None, 0);
            };
            return match rest[used..].strip_prefix(':').map(number) {
                Some((Some(column), more)) => (index, Some(line), Some(column), 2 + used + more),
                _ => (index, Some(line), None, 1 + used),
            };
        }
        if c == '('
            && let (Some(line), used) = number(rest)
        {
            let (column, more) = match rest[used..].strip_prefix(',').map(number) {
                Some((Some(column), more)) => (Some(column), 1 + more),
                _ => (None, 0),
            };
            if rest[used + more..].starts_with(')') {
                return (index, Some(line), column, 2 + used + more);
            }
        }
    }
    (body.len(), None, None, 0)
}

/// Drops closing punctuation that belongs to the sentence, not the path. A
/// closing bracket stays when the path opened it, as in `app/(group)`.
fn trim_end(path: &str) -> &str {
    let mut path = path;
    while let Some(last) = path.chars().next_back() {
        let open = match last {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            '>' => Some('<'),
            '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'' | '`' => None,
            _ => break,
        };
        if open.is_some_and(|open| path.matches(open).count() >= path.matches(last).count()) {
            break;
        }
        path = &path[..path.len() - last.len_utf8()];
    }
    path
}

/// Takes the backslash off an escaped character: `My\ Notes` is `My Notes`.
fn unescape(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        let escapes = c == '\\' && chars.peek().is_some_and(|next| !next.is_alphanumeric());
        if !escapes {
            out.push(c);
        }
    }
    out
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = text
            .get(index + 1..index + 3)
            .filter(|_| bytes[index] == b'%')
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(hex.unwrap_or(bytes[index]));
        index += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether the last name in a path ends in an extension with a letter in
/// it, which `1.2.3` and `10.5/20.5` do not.
fn has_extension(path: &str) -> bool {
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && extension.len() <= 10
            && extension.chars().all(|c| c.is_ascii_alphanumeric())
            && extension.chars().any(|c| c.is_ascii_alphabetic())
    })
}

/// A bare name is a file only with an extension the files pane knows, or as
/// a dotfile such as `.gitignore`.
fn known_name(name: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || "._-+@".contains(c);
    let dotfile = name.strip_prefix('.').is_some_and(|rest| {
        rest.len() >= 2
            && rest.starts_with(|c: char| c.is_ascii_lowercase())
            && rest
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
    });
    name.chars().all(plain) && (dotfile || FileKind::of(name) != FileKind::Other)
}

fn looks_like_path(path: &str, url: bool) -> bool {
    if path.contains(['<', '>', '|', '*', '"', '\0'])
        || path.contains("//")
        || !path.chars().any(char::is_alphanumeric)
    {
        return false;
    }
    if url
        || ["/", "~/", "./", "../"]
            .iter()
            .any(|prefix| path.starts_with(prefix))
    {
        return true;
    }
    if !path.contains('/') {
        return known_name(path);
    }
    // `example.com/docs/a.md` is a web address without its scheme.
    let first = path.split('/').next().unwrap_or("");
    let domain = first.starts_with("www.")
        || first.rsplit_once('.').is_some_and(|(name, end)| {
            !name.is_empty() && ["com", "org", "net", "io", "dev", "ie", "uk", "co"].contains(&end)
        });
    // `and/or`, `I/O` and `1/2` are words. `src/`, `src/a.rs`, `a/b/c` and
    // `.github/workflows` are paths.
    let separators = path.matches('/').count();
    let folder = path.ends_with('/') && path.len() > 2;
    let hidden = path.split('/').any(|part| part.starts_with('.'));
    !domain
        && path.chars().any(char::is_alphabetic)
        && (has_extension(path) || folder || hidden || separators >= 2)
}

/// The line number that follows a path in a Python traceback:
/// `File "app.py", line 12, in main`.
fn line_after(rest: &str) -> Option<u32> {
    let rest = rest.strip_prefix(['"', '\'']).unwrap_or(rest);
    number(rest.strip_prefix(", line ")?).0
}

/// What a path points at, which decides where it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    /// Code, data and anything else that reads as text.
    Text,
    Image,
    /// A web page. The web pane shows it in a sandbox.
    Web,
    /// A binary file, or something that is not a plain file.
    Other,
    Folder,
}

/// A found path that is on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The real path, with links and `..` followed.
    pub path: PathBuf,
    pub line_no: Option<u32>,
    pub column: Option<u32>,
    pub kind: Kind,
}

/// Where the app opens a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// The editor pane, showing the rendered note.
    InEditorPreview,
    InEditor,
    InFiles,
    InWeb,
    /// Whatever the system opens the file with.
    WithSystem,
}

/// Markdown opens rendered in the app, other text in the editor and a folder
/// in the files pane. A web page opens in the web pane. Everything else goes to the system.
pub fn how_to_open(kind: Kind) -> Open {
    match kind {
        Kind::Markdown => Open::InEditorPreview,
        Kind::Text => Open::InEditor,
        Kind::Folder => Open::InFiles,
        Kind::Web => Open::InWeb,
        Kind::Image | Kind::Other => Open::WithSystem,
    }
}

/// The file a found path names, when there is one. A relative path is read
/// from `cwd`, the pane's working folder.
pub fn resolve(found: &Found, cwd: &Path) -> Option<Resolved> {
    resolve_in(found, cwd, dirs::home_dir().as_deref())
}

/// [`resolve`] with the home folder that `~/` stands for passed in.
pub fn resolve_in(found: &Found, cwd: &Path, home: Option<&Path>) -> Option<Resolved> {
    let text = found.text.as_str();
    let mut tries = vec![text.to_string()];
    // A Markdown link target may be written `my%20notes.md`.
    if text.contains('%') {
        tries.push(percent_decode(text));
    }
    // A diff names its files `a/src/main.rs` and `b/src/main.rs`.
    if let Some(rest) = text.strip_prefix("a/").or_else(|| text.strip_prefix("b/")) {
        tries.push(rest.to_string());
    }
    let path = tries.iter().find_map(|text| {
        let joined = match text.strip_prefix("~/") {
            Some(rest) => home?.join(rest),
            None => cwd.join(text),
        };
        std::fs::canonicalize(joined).ok()
    })?;
    Some(Resolved {
        kind: kind_of(&path)?,
        path,
        line_no: found.line_no,
        column: found.column,
    })
}

fn kind_of(path: &Path) -> Option<Kind> {
    let about = std::fs::metadata(path).ok()?;
    if about.is_dir() {
        return Some(Kind::Folder);
    }
    let name = path.file_name()?.to_string_lossy();
    Some(match FileKind::of(&name) {
        FileKind::Markdown => Kind::Markdown,
        FileKind::Image => Kind::Image,
        FileKind::Code | FileKind::Data | FileKind::Text => Kind::Text,
        FileKind::Web => Kind::Web,
        // A `Makefile` has no extension to go by, so its first bytes decide.
        // Only a plain file is read: a pipe or a device could block.
        FileKind::Other if about.is_file() && reads_as_text(path) => Kind::Text,
        FileKind::Other => Kind::Other,
    })
}

fn reads_as_text(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(4096).read_to_end(&mut head));
    // A character cut in half by the 4096 byte limit is still text.
    read.is_ok()
        && !head.contains(&0)
        && std::str::from_utf8(&head).map_or_else(|error| error.error_len().is_none(), |_| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was found, as `path`, `path:line` or `path:line:column`.
    fn found(line: &str) -> Vec<String> {
        find(line)
            .into_iter()
            .map(|found| match (found.line_no, found.column) {
                (Some(line), Some(column)) => format!("{}:{line}:{column}", found.text),
                (Some(line), None) => format!("{}:{line}", found.text),
                _ => found.text,
            })
            .collect()
    }

    #[test]
    fn finds_absolute_home_and_relative_paths() {
        assert_eq!(
            found("open /Users/demo/notes/plan.md now"),
            ["/Users/demo/notes/plan.md"]
        );
        assert_eq!(found("wrote ~/notes/todo.md"), ["~/notes/todo.md"]);
        assert_eq!(
            found("src/main.rs ./a/b.md ../x .github/workflows"),
            ["src/main.rs", "./a/b.md", "../x", ".github/workflows"]
        );
        assert_eq!(
            found("README.md Cargo.toml .gitignore src/"),
            ["README.md", "Cargo.toml", ".gitignore", "src/"]
        );
    }

    #[test]
    fn reads_the_line_and_column_after_a_path() {
        assert_eq!(found("src/main.rs:12"), ["src/main.rs:12"]);
        assert_eq!(found("src/main.rs:12:5: error"), ["src/main.rs:12:5"]);
        assert_eq!(found("src/app.ts(12,5): error"), ["src/app.ts:12:5"]);
        assert_eq!(found("src/app.ts(12)"), ["src/app.ts:12"]);
        assert_eq!(found("see src/main.rs: it fails"), ["src/main.rs"]);
        let line = "at src/main.rs:12:5: boom";
        assert_eq!(&line[find(line)[0].range.clone()], "src/main.rs:12:5");
    }

    #[test]
    fn takes_quotes_brackets_and_closing_punctuation_off() {
        for line in [
            "(see src/main.rs).",
            "edit `src/main.rs`, then",
            "\"src/main.rs\";",
            "'src/main.rs'!",
            "<src/main.rs>",
            "is it src/main.rs?",
        ] {
            assert_eq!(found(line), ["src/main.rs"], "{line}");
            assert_eq!(&line[find(line)[0].range.clone()], "src/main.rs", "{line}");
        }
        assert_eq!(
            found("app/(group)/page.tsx (lib/app/(group))"),
            ["app/(group)/page.tsx", "lib/app/(group)"]
        );
    }

    #[test]
    fn keeps_spaces_that_are_escaped_or_quoted() {
        assert_eq!(
            found(r"cat /Users/demo/My\ Notes/plan.md:3"),
            ["/Users/demo/My Notes/plan.md:3"]
        );
        assert_eq!(
            found("cat '/Users/demo/My Notes/plan.md' | wc"),
            ["/Users/demo/My Notes/plan.md"]
        );
        assert_eq!(
            found("see \"./my notes/a.md:7\" and `docs/the plan.md`"),
            ["./my notes/a.md:7", "docs/the plan.md"]
        );
        assert_eq!(
            found("don't open 'a b' or \"hello / world\""),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reads_file_urls_and_markdown_link_targets() {
        assert_eq!(
            found("file:///Users/demo/My%20Notes/plan.md"),
            ["/Users/demo/My Notes/plan.md"]
        );
        assert_eq!(
            found("file://localhost/Users/demo/a.md:4"),
            ["/Users/demo/a.md:4"]
        );
        assert_eq!(
            found("[the plan](docs/plan.md) and [x](./a/b.md#intro)."),
            ["docs/plan.md", "./a/b.md"]
        );
        assert_eq!(found("[main](src/main.rs#L12)"), ["src/main.rs:12"]);
        assert_eq!(
            found("--manifest-path=spikes/shell/Cargo.toml"),
            ["spikes/shell/Cargo.toml"]
        );
    }

    #[test]
    fn leaves_web_addresses_alone() {
        for line in [
            "https://example.org/docs/readme.md",
            "(http://localhost:3000/a/b.md)",
            "[docs](https://example.org/a.md)",
            "ssh://git@example.org/owner/repo.git",
            "git@github.com:owner/repo.git",
            "example.com/docs/a.md www.example.org/a/b",
            "localhost:3000 127.0.0.1:8080 mailto:demo@example.org",
        ] {
            assert_eq!(found(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn leaves_versions_and_ordinary_words_alone() {
        for line in [
            "iced 0.14.0, v1.2.3 and rustc 1.99.1 (5f94df478 2026-08-27)",
            "e.g. this, i.e. that, etc. U.S. end.",
            "self.session foo.bar() std::fs::read crate::term::links",
            "and/or I/O n/a client/server w/ 50/50 1/2 2026/12/15",
            "10.7/17.4 ms, 11.7 / 17.5 / 24.4, 10.0.0.0/8",
            "// a comment, README, Makefile, 12:30:45, a - b",
            "@types/node origin/dev feat/open-paths",
        ] {
            assert_eq!(found(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn finds_the_path_under_a_column() {
        let line = "é see src/main.rs:12 and docs/plan.md";
        assert_eq!(at(line, 5), None);
        assert_eq!(
            at(line, 6).map(|found| found.text).as_deref(),
            Some("src/main.rs")
        );
        assert_eq!(at(line, 19).and_then(|found| found.line_no), Some(12));
        assert_eq!(at(line, 20), None);
        assert_eq!(
            at(line, 25).map(|found| found.text).as_deref(),
            Some("docs/plan.md")
        );
        assert_eq!(at(line, 400), None);
    }

    #[test]
    fn reads_rust_compiler_and_test_output() {
        assert_eq!(
            found("  --> src/shell/paths.rs:42:17"),
            ["src/shell/paths.rs:42:17"]
        );
        assert_eq!(
            found("thread 'main' panicked at src/main.rs:12:5:"),
            ["src/main.rs:12:5"]
        );
        assert_eq!(
            found("   Compiling krang-desktop v0.1.0 (/Users/demo/src/shell)"),
            ["/Users/demo/src/shell"]
        );
        assert_eq!(
            found("  at /rustc/5f94df478/library/core/src/ops/function.rs:250:5"),
            ["/rustc/5f94df478/library/core/src/ops/function.rs:250:5"]
        );
        for line in [
            "error[E0502]: cannot borrow `term` as mutable because it is also borrowed",
            "error: could not compile `krang-desktop` (bin \"krang-desktop\") due to 1 error",
            "test shell::paths::tests::finds_the_path_under_a_column ... ok",
            "test result: ok. 12 passed; 0 failed; finished in 0.01s",
        ] {
            assert_eq!(found(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn reads_typescript_and_node_output() {
        assert_eq!(
            found(
                "src/app.ts(12,5): error TS2322: Type 'string' is not assignable to type 'number'."
            ),
            ["src/app.ts:12:5"]
        );
        assert_eq!(
            found("src/app.ts:12:5 - error TS2322: Type"),
            ["src/app.ts:12:5"]
        );
        assert_eq!(
            found("    at Object.<anonymous> (/Users/demo/app/src/index.test.js:10:15)"),
            ["/Users/demo/app/src/index.test.js:10:15"]
        );
        assert_eq!(found(" FAIL  src/app.test.ts (5.1 s)"), ["src/app.test.ts"]);
        assert_eq!(found(" ❯ src/app.test.ts:12:5"), ["src/app.test.ts:12:5"]);
        assert_eq!(
            found("  12:5  error  'x' is never used  @typescript-eslint/no-unused-vars"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reads_python_tracebacks_and_pytest() {
        assert_eq!(
            found("  File \"/Users/demo/app/main.py\", line 12, in <module>"),
            ["/Users/demo/app/main.py:12"]
        );
        assert_eq!(
            found("  File \"/Users/demo/my app/main.py\", line 7, in run"),
            ["/Users/demo/my app/main.py:7"]
        );
        assert_eq!(
            found("tests/test_app.py:12: AssertionError"),
            ["tests/test_app.py:12"]
        );
        assert_eq!(
            found("tests/test_app.py::test_adds FAILED"),
            ["tests/test_app.py"]
        );
        assert_eq!(
            found("ModuleNotFoundError: No module named 'app.utils'"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reads_git_output() {
        assert_eq!(
            found("\tmodified:   spikes/shell/src/mod.rs"),
            ["spikes/shell/src/mod.rs"]
        );
        assert_eq!(
            found("\trenamed:    docs/a.md -> docs/b.md"),
            ["docs/a.md", "docs/b.md"]
        );
        assert_eq!(
            found("?? docs/terminal-engine.md"),
            ["docs/terminal-engine.md"]
        );
        assert_eq!(found(" M .gitignore"), [".gitignore"]);
        assert_eq!(
            found("diff --git a/src/main.rs b/src/main.rs"),
            ["a/src/main.rs", "b/src/main.rs"]
        );
        for line in [
            "On branch docs/terminal-engine",
            "Your branch is up to date with 'origin/dev'.",
            " 3 files changed, 120 insertions(+), 4 deletions(-)",
        ] {
            assert_eq!(found(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn reads_ls_and_grep_output() {
        assert_eq!(
            found("-rw-r--r--@ 1 demo  staff  1234 Dec 15 11:24 notes.md"),
            ["notes.md"]
        );
        assert_eq!(
            found("drwxr-xr-x  5 demo  staff  160 Dec 15 11:24 src"),
            Vec::<String>::new()
        );
        assert_eq!(
            found("Cargo.toml  README.md  src/  target/"),
            ["Cargo.toml", "README.md", "src/", "target/"]
        );
        assert_eq!(
            found(
                "src/term/links.rs:12:pub fn url_at(text: &str, column: usize) -> Option<String> {"
            ),
            ["src/term/links.rs:12"]
        );
        assert_eq!(found("./docs/plan.md:3:# The plan"), ["./docs/plan.md:3"]);
        assert_eq!(found("src/main.rs:fn main() {"), ["src/main.rs"]);
        assert_eq!(found("./main.go:12:5: undefined: x"), ["./main.go:12:5"]);
        assert_eq!(found("main.c:12:5: error: expected ';'"), ["main.c:12:5"]);
    }

    #[test]
    fn a_name_that_only_looks_like_a_file_is_left_to_the_caller() {
        // `find` reads text only. `resolve` drops these when no such file exists.
        assert_eq!(found("built with Node.js and /help"), ["Node.js", "/help"]);
    }

    /// A folder of made-up files, removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("krang-paths-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for (file, bytes) in [
                ("docs/plan.md", &b"# Plan"[..]),
                ("docs/my notes.md", b"notes"),
                ("src/main.rs", b"fn main() {}"),
                ("Makefile", b"all:\n\tcargo build\n"),
                ("page.html", b"<p>hi</p>"),
                ("shot.png", b"\x89PNG\r\n"),
                ("tool.bin", b"\x7fELF\0\0"),
                ("home/notes/todo.md", b"- one"),
            ] {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().unwrap_or(&root)).unwrap_or_default();
                std::fs::write(path, bytes).unwrap_or_default();
            }
            Self(std::fs::canonicalize(&root).unwrap_or(root))
        }

        fn resolve(&self, line: &str) -> Option<Resolved> {
            let found = find(line).into_iter().next()?;
            resolve_in(&found, &self.0, Some(&self.0.join("home")))
        }

        fn kind(&self, line: &str) -> Option<Kind> {
            self.resolve(line).map(|resolved| resolved.kind)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_against_the_working_folder_and_keeps_the_position() {
        let folder = Folder::new("relative");
        assert_eq!(
            folder.resolve("  --> src/main.rs:1:4"),
            Some(Resolved {
                path: folder.0.join("src/main.rs"),
                line_no: Some(1),
                column: Some(4),
                kind: Kind::Text,
            })
        );
        let plan = Some(folder.0.join("docs/plan.md"));
        let absolute = format!("see {}/docs/plan.md.", folder.0.display());
        for line in [
            &absolute,
            "./docs/plan.md",
            "src/../docs/plan.md",
            "~/../docs/plan.md",
        ] {
            assert_eq!(
                folder.resolve(line).map(|resolved| resolved.path),
                plan,
                "{line}"
            );
        }
        assert_eq!(
            folder
                .resolve("~/notes/todo.md")
                .map(|resolved| resolved.path),
            Some(folder.0.join("home/notes/todo.md"))
        );
    }

    #[test]
    fn a_path_that_is_not_there_resolves_to_nothing() {
        let folder = Folder::new("missing");
        for line in ["src/gone.rs:3", "Node.js", "/help", "docs/plan.txt"] {
            assert_eq!(folder.resolve(line), None, "{line}");
        }
        let found = &find("~/notes/todo.md")[0];
        assert_eq!(resolve_in(found, &folder.0, None), None);
        assert_eq!(
            resolve_in(found, &folder.0.join("gone"), Some(&folder.0)),
            None
        );
    }

    #[test]
    fn reads_diff_names_and_escaped_link_targets() {
        let folder = Folder::new("names");
        for line in ["+++ b/src/main.rs", "--- a/src/main.rs"] {
            assert_eq!(
                folder.resolve(line).map(|resolved| resolved.path),
                Some(folder.0.join("src/main.rs")),
                "{line}"
            );
        }
        let notes = Some(folder.0.join("docs/my notes.md"));
        for line in [
            "[my notes](docs/my%20notes.md)",
            r"cat docs/my\ notes.md",
            "cat 'docs/my notes.md'",
        ] {
            assert_eq!(
                folder.resolve(line).map(|resolved| resolved.path),
                notes,
                "{line}"
            );
        }
    }

    #[test]
    fn the_kind_of_file_decides_where_it_opens() {
        let folder = Folder::new("kinds");
        for (line, kind, open) in [
            ("docs/plan.md:3", Kind::Markdown, Open::InEditorPreview),
            ("src/main.rs", Kind::Text, Open::InEditor),
            ("./Makefile", Kind::Text, Open::InEditor),
            ("docs/", Kind::Folder, Open::InFiles),
            ("./src", Kind::Folder, Open::InFiles),
            ("shot.png", Kind::Image, Open::WithSystem),
            ("page.html", Kind::Web, Open::InWeb),
            ("./tool.bin", Kind::Other, Open::WithSystem),
        ] {
            assert_eq!(folder.kind(line), Some(kind), "{line}");
            assert_eq!(how_to_open(kind), open, "{line}");
        }
    }

    #[test]
    fn a_click_on_a_terminal_row_opens_the_note_under_it() {
        let folder = Folder::new("click");
        let row = "wrote docs/plan.md (12 lines)";
        let found = at(row, 8).and_then(|found| resolve_in(&found, &folder.0, None));
        assert_eq!(
            found.map(|resolved| how_to_open(resolved.kind)),
            Some(Open::InEditorPreview)
        );
        assert_eq!(
            at(row, 2).and_then(|found| resolve_in(&found, &folder.0, None)),
            None
        );
    }
}
