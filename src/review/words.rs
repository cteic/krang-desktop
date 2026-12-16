//! Which words of a changed line changed, and which lines two versions of
//! a change have in common. Both are one question: the longest run of
//! things, in order, that two lists share.

use std::ops::Range;

use super::diff::{File, Sign};

/// The most differences looked for between two lists. Past it, what lies
/// between their common start and end counts as different, which shows too
/// much as changed and never too little.
const MOST: usize = 1500;

/// The pairs of places at which two lists agree, in order: Myers' method.
pub fn common<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (rest_a, rest_b) = (&a[start..], &b[start..]);
    let end = rest_a
        .iter()
        .rev()
        .zip(rest_b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mid_a = &rest_a[..rest_a.len() - end];
    let mid_b = &rest_b[..rest_b.len() - end];
    let mut pairs: Vec<(usize, usize)> = (0..start).map(|at| (at, at)).collect();
    let middle = middle(mid_a, mid_b);
    pairs.extend(middle.into_iter().map(|(x, y)| (start + x, start + y)));
    pairs.extend((0..end).map(|at| (a.len() - end + at, b.len() - end + at)));
    pairs
}

fn middle<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let most = (a.len() + b.len()).min(MOST);
    // `far[k]` is how far into `a` the best path on diagonal `k` reaches.
    let middle = most + 1;
    let mut far = vec![0usize; 2 * middle + 1];
    let mut trace: Vec<Vec<usize>> = Vec::new();
    for steps in 0..=most {
        trace.push(far[middle - steps..=middle + steps].to_vec());
        for turn in 0..=steps {
            // Diagonals -steps, -steps + 2, ... steps, kept above zero.
            let at = middle + 2 * turn - steps;
            let down = turn == 0 || (turn != steps && far[at - 1] < far[at + 1]);
            let mut x = if down { far[at + 1] } else { far[at - 1] + 1 };
            let mut y = (x + middle).wrapping_sub(at);
            while x < a.len() && y < b.len() && a[x] == b[y] {
                (x, y) = (x + 1, y + 1);
            }
            far[at] = x;
            if x >= a.len() && y >= b.len() {
                return walk_back(&trace, a.len(), b.len());
            }
        }
    }
    Vec::new()
}

/// Follows the paths from the end back to the start.
fn walk_back(trace: &[Vec<usize>], a: usize, b: usize) -> Vec<(usize, usize)> {
    let (mut x, mut y) = (a as isize, b as isize);
    let mut pairs = Vec::new();
    for (steps, far) in trace.iter().enumerate().rev() {
        let steps = steps as isize;
        let reach = |k: isize| -> isize {
            let at = usize::try_from(k + steps).ok().and_then(|at| far.get(at));
            at.map_or(-1, |x| *x as isize)
        };
        let k = x - y;
        let down = k == -steps || (k != steps && reach(k - 1) < reach(k + 1));
        let before = if down { k + 1 } else { k - 1 };
        let (from_x, from_y) = match steps {
            0 => (0, 0),
            _ => (reach(before), reach(before) - before),
        };
        while x > from_x && y > from_y {
            (x, y) = (x - 1, y - 1);
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    pairs.reverse();
    pairs
}

/// A line as words, runs of spaces and single marks, each with its place.
fn pieces(line: &str) -> Vec<(Range<usize>, &str)> {
    let kind = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let mut pieces: Vec<(Range<usize>, &str)> = Vec::new();
    let mut last = None;
    for (at, c) in line.char_indices() {
        let end = at + c.len_utf8();
        match pieces.last_mut() {
            Some((range, words)) if last == Some(kind(c)) && kind(c) != 2 => {
                range.end = end;
                *words = &line[range.clone()];
            }
            _ => pieces.push((at..end, &line[at..end])),
        }
        last = Some(kind(c));
    }
    pieces
}

/// The longest line that is compared word by word.
const LONGEST: usize = 2000;

/// The parts of two versions of a line that differ, in bytes. Both are
/// empty when the lines have little in common: the whole line changed
/// then, and marking most of its words says less than marking none.
pub fn changed(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    if old.len() > LONGEST || new.len() > LONGEST {
        return (Vec::new(), Vec::new());
    }
    let (old_pieces, new_pieces) = (pieces(old), pieces(new));
    let words =
        |pieces: &[(Range<usize>, &str)]| pieces.iter().map(|(_, word)| word.len()).collect();
    let (old_words, new_words): (Vec<usize>, Vec<usize>) = (words(&old_pieces), words(&new_pieces));
    let a: Vec<&str> = old_pieces.iter().map(|(_, word)| *word).collect();
    let b: Vec<&str> = new_pieces.iter().map(|(_, word)| *word).collect();
    let same = common(&a, &b);
    let solid = |at: usize| !a[at].trim().is_empty();
    let kept: usize = same
        .iter()
        .filter(|(at, _)| solid(*at))
        .map(|(at, _)| old_words[*at])
        .sum();
    let of = |words: &[usize], pieces: &[&str]| -> usize {
        let solid = words
            .iter()
            .zip(pieces)
            .filter(|(_, word)| !word.trim().is_empty());
        solid.map(|(len, _)| len).sum()
    };
    let longest = of(&old_words, &a).max(of(&new_words, &b));
    if kept * 5 < longest * 2 {
        return (Vec::new(), Vec::new());
    }
    let parts = |pieces: &[(Range<usize>, &str)], same: &[usize]| {
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut same = same.iter().peekable();
        for (at, (range, _)) in pieces.iter().enumerate() {
            if same.next_if(|kept| **kept == at).is_some() {
                continue;
            }
            match parts.last_mut() {
                Some(last) if last.end == range.start => last.end = range.end,
                _ => parts.push(range.clone()),
            }
        }
        parts
    };
    let left: Vec<usize> = same.iter().map(|pair| pair.0).collect();
    let right: Vec<usize> = same.iter().map(|pair| pair.1).collect();
    (parts(&old_pieces, &left), parts(&new_pieces, &right))
}

/// A number for some text that is the same on every run and every Mac:
/// FNV-1a. The standard library's own hash may change between versions.
pub fn print(parts: &[&[u8]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part.iter().chain(&[0xff]) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// A number for each changed line of a file, in order.
pub fn line_prints(file: &File) -> Vec<u64> {
    let changed = file.lines().filter(|line| line.sign != Sign::Same);
    changed
        .map(|line| {
            let sign: &[u8] = if line.sign == Sign::Added { b"+" } else { b"-" };
            print(&[sign, line.text.as_bytes(), &[u8::from(line.unended)]])
        })
        .collect()
}

/// A number for what a file's diff says: its changed lines, the unchanged
/// line on each side of them, its name and its mode. Line numbers are left
/// out, so a branch that is only moved onto a newer base keeps its number.
pub fn file_print(file: &File) -> u64 {
    let mode = file.mode.clone().unwrap_or_default();
    let was = file.was.clone().unwrap_or_default();
    let head = format!("{:?}\n{was}\n{}\n{}", file.change, mode.0, mode.1);
    let mut parts: Vec<Vec<u8>> = vec![head.into_bytes()];
    if file.binary {
        parts.push(file.index.clone().into_bytes());
    }
    for hunk in &file.hunks {
        for (at, line) in hunk.lines.iter().enumerate() {
            let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
            let near = beside
                .filter_map(|at| hunk.lines.get(at))
                .any(|line| line.sign != Sign::Same);
            if line.sign != Sign::Same || near {
                let mut part = format!("{:?}{}", line.sign, u8::from(line.unended)).into_bytes();
                part.extend_from_slice(line.text.as_bytes());
                parts.push(part);
            }
        }
    }
    let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    print(&parts)
}

/// Whether each changed line of a file is new since `seen` was taken.
/// Also how many lines that were there then are gone now.
pub fn fresh(seen: &[u64], now: &[u64]) -> (Vec<bool>, usize) {
    let same = common(seen, now);
    let mut fresh = vec![true; now.len()];
    for (_, at) in &same {
        fresh[*at] = false;
    }
    (fresh, seen.len() - same.len())
}

#[cfg(test)]
mod tests {
    use super::super::diff::{parse, tests::TWO_HUNKS};
    use super::*;

    fn said(line: &str, parts: &[Range<usize>]) -> Vec<String> {
        parts
            .iter()
            .map(|part| line[part.clone()].to_string())
            .collect()
    }

    #[test]
    fn two_lists_agree_on_their_longest_shared_run() {
        let list = |words: &str| -> Vec<char> { words.chars().collect() };
        for (a, b, length) in [
            ("abcabba", "cbabac", 4),
            ("", "abc", 0),
            ("abc", "abc", 3),
            ("abc", "xyz", 0),
            ("axbxc", "abc", 3),
            ("abc", "axbxc", 3),
        ] {
            let (a, b) = (list(a), list(b));
            let pairs = common(&a, &b);
            assert_eq!(pairs.len(), length, "{a:?} {b:?}");
            assert!(pairs.iter().all(|(x, y)| a[*x] == b[*y]));
            assert!(
                pairs
                    .windows(2)
                    .all(|two| two[0].0 < two[1].0 && two[0].1 < two[1].1)
            );
        }
    }

    #[test]
    fn only_the_words_that_changed_are_named() {
        let (old, new) = (
            "    let kept = rows.len();",
            "    let kept_rows = rows.count();",
        );
        let (gone, came) = changed(old, new);
        assert_eq!(said(old, &gone), ["kept", "len"]);
        assert_eq!(said(new, &came), ["kept_rows", "count"]);
        // Only the space before it changed.
        let (old, new) = ("  x = 1", "    x = 1");
        let (gone, came) = changed(old, new);
        assert_eq!(
            (said(old, &gone), said(new, &came)),
            (vec!["  ".into()], vec!["    ".into()])
        );
        // Letters of more than one byte stay whole.
        let new = "caf\u{e9} one d\u{e9}ux";
        let (_, came) = changed("caf\u{e9} one two", new);
        assert_eq!(said(new, &came), ["d\u{e9}ux"]);
    }

    #[test]
    fn two_unlike_lines_have_no_words_marked() {
        assert_eq!(
            changed("return Err(error);", "let total = a + b;"),
            (vec![], vec![])
        );
        assert_eq!(changed(&"a".repeat(3000), "a"), (vec![], vec![]));
    }

    #[test]
    fn a_rebase_keeps_a_files_number_and_an_edit_does_not() {
        let file = parse(TWO_HUNKS).remove(0);
        let moved = TWO_HUNKS
            .replace(
                "@@ -10,4 +10,5 @@ fn rows() {",
                "@@ -90,4 +91,5 @@ fn all() {",
            )
            .replace("index 1111111..2222222", "index 3..4");
        assert_eq!(file_print(&file), file_print(&parse(&moved).remove(0)));
        for (from, to) in [("let c = 3", "let c = 4"), ("let d = 4", "let d = 5")] {
            let edited = parse(&TWO_HUNKS.replace(from, to)).remove(0);
            assert_ne!(file_print(&file), file_print(&edited), "{from}");
        }
    }

    #[test]
    fn what_is_new_since_the_last_look_is_told_from_what_was_read() {
        let before = line_prints(&parse(TWO_HUNKS).remove(0));
        let edited = TWO_HUNKS.replace("+let c = 3;", "+let c = 4;");
        let now = line_prints(&parse(&edited).remove(0));
        let (new, gone) = fresh(&before, &now);
        assert_eq!(new, [false, false, true, false, false]);
        assert_eq!(gone, 1);
        assert_eq!(fresh(&[], &now).0, [true; 5]);
    }

    #[test]
    fn two_long_lists_with_nothing_in_common_give_up_soon() {
        let a: Vec<u32> = (0..20_000).collect();
        let b: Vec<u32> = (50_000..70_000).collect();
        let started = std::time::Instant::now();
        assert!(common(&a, &b).is_empty());
        assert!(started.elapsed().as_secs() < 5);
    }
}
