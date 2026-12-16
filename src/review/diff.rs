//! Reads what `git diff` prints into files, hunks and lines. GitHub sends
//! a pull request's diff in the same shape, so one reader serves both.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub sign: Sign,
    /// Its number in the old file. None for an added line.
    pub old: Option<u32>,
    /// Its number in the new file. None for a removed line.
    pub new: Option<u32>,
    pub text: String,
    /// The file ends here with no newline after it.
    pub unended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hunk {
    /// The first line on each side. Zero when that side has no lines.
    pub old_start: u32,
    pub new_start: u32,
    /// What git wrote after the second `@@`: the function it is in.
    pub heading: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    #[default]
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct File {
    /// Its path now, or the path it had when it was deleted.
    pub path: String,
    /// Where it came from, when it moved or was copied.
    pub was: Option<String>,
    pub change: Change,
    pub binary: bool,
    /// The file mode before and after, when that changed.
    pub mode: Option<(String, String)>,
    /// The two blob names git printed. It tells two binary files apart.
    pub index: String,
    pub hunks: Vec<Hunk>,
}

impl File {
    pub fn lines(&self) -> impl Iterator<Item = &Line> {
        self.hunks.iter().flat_map(|hunk| hunk.lines.iter())
    }

    fn count(&self, sign: Sign) -> u32 {
        let counted = self.lines().filter(|line| line.sign == sign).count();
        u32::try_from(counted).unwrap_or(u32::MAX)
    }

    pub fn added(&self) -> u32 {
        self.count(Sign::Added)
    }

    pub fn removed(&self) -> u32 {
        self.count(Sign::Removed)
    }

    pub fn changed(&self) -> u32 {
        self.added().saturating_add(self.removed())
    }
}

/// A path as git writes it. One with a quote, a control character or, by
/// default, an accent is in double quotes with C escapes.
fn unquoted(written: &str) -> String {
    let Some(inner) = written.strip_prefix('"').and_then(|w| w.strip_suffix('"')) else {
        return written.to_string();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut rest = inner.bytes().peekable();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match rest.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'a') => bytes.push(7),
            Some(b'b') => bytes.push(8),
            Some(b'v') => bytes.push(11),
            Some(b'f') => bytes.push(12),
            Some(first @ b'0'..=b'3') => {
                let mut value = first - b'0';
                for _ in 0..2 {
                    if let Some(digit) = rest.next_if(|byte| (b'0'..=b'7').contains(byte)) {
                        value = value * 8 + (digit - b'0');
                    }
                }
                bytes.push(value);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The path on a `---` or `+++` line. None for `/dev/null`. Git ends a
/// path that holds a space with a tab.
fn side(written: &str) -> Option<String> {
    let path = unquoted(written.strip_suffix('\t').unwrap_or(written));
    if path == "/dev/null" {
        return None;
    }
    let plain = path.strip_prefix("a/").or_else(|| path.strip_prefix("b/"));
    Some(plain.map_or(path.clone(), String::from))
}

/// The path in `diff --git a/x b/x`, for a file with no other line that
/// names it: an empty one, or one whose mode alone changed. Both names are
/// the same then, so the path is half of what is there.
fn named(rest: &str) -> String {
    if let Some(quoted) = rest.strip_suffix('"').and_then(|rest| rest.rfind(" \"")) {
        return side(&rest[quoted + 1..]).unwrap_or_default();
    }
    let half = rest.len() / 2;
    match rest.is_char_boundary(half) {
        true => side(&rest[..half]).unwrap_or_default(),
        false => rest.to_string(),
    }
}

/// `-12,3` or `+12` from a hunk's heading: the first line and the count.
fn range(written: &str) -> Option<(u32, u32)> {
    let written = written.get(1..)?;
    match written.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((written.parse().ok()?, 1)),
    }
}

/// A hunk's heading, and how many lines each side still has to come.
fn heading(line: &str) -> Option<(Hunk, u32, u32)> {
    let (ranges, words) = line.strip_prefix("@@ ")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(' ')?;
    let ((old_start, old_count), (new_start, new_count)) = (range(old)?, range(new)?);
    let hunk = Hunk {
        old_start,
        new_start,
        heading: words.trim().to_string(),
        lines: Vec::new(),
    };
    Some((hunk, old_count, new_count))
}

/// Reads a whole diff. A line it does not know is passed over, so a new
/// kind of header costs that header and nothing else.
pub fn parse(printed: &str) -> Vec<File> {
    let mut files: Vec<File> = Vec::new();
    // The next line number on each side, and how many are left to read.
    // Inside a hunk the counts decide what is content: a removed line that
    // begins `-- ` looks like a header.
    let (mut old, mut new, mut old_left, mut new_left) = (0u32, 0u32, 0u32, 0u32);
    for line in printed.split('\n') {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            files.push(File {
                path: named(rest),
                ..File::default()
            });
            (old_left, new_left) = (0, 0);
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if line.starts_with("\\ ") {
            let last = file.hunks.last_mut().and_then(|hunk| hunk.lines.last_mut());
            if let Some(last) = last {
                last.unended = true;
            }
            continue;
        }
        if old_left > 0 || new_left > 0 {
            let sign = match line.as_bytes().first() {
                Some(b'+') => Sign::Added,
                Some(b'-') => Sign::Removed,
                Some(b' ') | None => Sign::Same,
                // Cut short: what follows is a header again.
                Some(_) => {
                    (old_left, new_left) = (0, 0);
                    continue;
                }
            };
            let (on_old, on_new) = (sign != Sign::Added, sign != Sign::Removed);
            let read = Line {
                sign,
                old: on_old.then_some(old),
                new: on_new.then_some(new),
                text: line.get(1..).unwrap_or_default().to_string(),
                unended: false,
            };
            old = old.saturating_add(u32::from(on_old));
            new = new.saturating_add(u32::from(on_new));
            old_left = old_left.saturating_sub(u32::from(on_old));
            new_left = new_left.saturating_sub(u32::from(on_new));
            if let Some(hunk) = file.hunks.last_mut() {
                hunk.lines.push(read);
            }
            continue;
        }
        if let Some((hunk, old_count, new_count)) = heading(line) {
            (old, new) = (hunk.old_start, hunk.new_start);
            (old_left, new_left) = (old_count, new_count);
            file.hunks.push(hunk);
        } else {
            header(file, line);
        }
    }
    files
}

/// One of the lines between `diff --git` and the first hunk.
fn header(file: &mut File, line: &str) {
    let after = |start: &str| line.strip_prefix(start);
    if let Some(path) = after("--- ").and_then(side) {
        // A file that is there on both sides is named by its new side.
        file.path = path;
    } else if let Some(path) = after("+++ ").and_then(side) {
        file.path = path;
    } else if let Some(mode) = after("old mode ") {
        file.mode = Some((mode.to_string(), String::new()));
    } else if let Some(mode) = after("new mode ") {
        if let Some((_, now)) = &mut file.mode {
            *now = mode.to_string();
        }
    } else if line.starts_with("new file mode ") {
        file.change = Change::Added;
    } else if line.starts_with("deleted file mode ") {
        file.change = Change::Deleted;
    } else if let Some(path) = after("rename from ").or(after("copy from ")) {
        file.change = match line.starts_with("rename") {
            true => Change::Renamed,
            false => Change::Copied,
        };
        file.was = Some(unquoted(path));
    } else if let Some(path) = after("rename to ").or(after("copy to ")) {
        file.path = unquoted(path);
    } else if let Some(index) = after("index ") {
        file.index = index.to_string();
    } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
        file.binary = true;
    }
}

#[cfg(test)]
#[path = "diff_tests.rs"]
pub(crate) mod tests;
