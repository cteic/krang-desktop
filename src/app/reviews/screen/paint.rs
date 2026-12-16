//! The syntax colours of a file's diff and the words that changed in it.
//! Both take longer than a frame for a large file, so they are worked out
//! off the window's thread and the plain text shows until they arrive.

use std::ops::Range;

use iced::advanced::text::Highlighter as _;
use iced::highlighter::{Highlighter, Settings};

use crate::review::diff::Sign;
use crate::review::words::changed;
use crate::style::diff::{Part, SYNTAX, part};

use super::sheet::Sheet;

/// How one line is coloured, in bytes of its shown text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paint {
    pub parts: Vec<(Range<usize>, Part)>,
    pub words: Vec<Range<usize>>,
}

/// Colours each line of a sheet. `syntax` is the file's ending. Each hunk
/// starts afresh: what came before it is not in the diff, so a comment
/// that began further up is not known.
pub fn paint(sheet: &Sheet, syntax: &str) -> Vec<Paint> {
    let mut paints = vec![Paint::default(); sheet.lines.len()];
    let settings = Settings {
        theme: SYNTAX,
        token: syntax.to_string(),
    };
    for hunk in &sheet.hunks {
        // The old and the new file are each read in order, on their own.
        for (side, other) in [(Sign::Added, Sign::Removed), (Sign::Removed, Sign::Added)] {
            let lines = || hunk.lines.clone();
            if side == Sign::Removed && !lines().any(|at| sheet.lines[at].sign == side) {
                continue;
            }
            let mut highlighter = Highlighter::new(&settings);
            for at in lines().filter(|at| sheet.lines[*at].sign != other) {
                let found = highlighter.highlight_line(&sheet.lines[at].text);
                let parts = found
                    .map(|(range, highlight)| (range, part(highlight.color())))
                    .filter(|(_, part)| *part != Part::Plain);
                paints[at].parts = parts.collect();
            }
        }
        for (gone, came, old, new) in pairs(sheet, hunk.lines.clone()) {
            (paints[gone].words, paints[came].words) = (old, new);
        }
    }
    paints
}

/// The parts that differ in a removed line and in the added line that took
/// its place, with the place of each line.
type Pair = (usize, usize, Vec<Range<usize>>, Vec<Range<usize>>);

/// How many added lines a removed one is compared with. This keeps the
/// work in step with the length of the diff.
const TRIED: usize = 8;

/// Each removed line with the added line that took its place: the next
/// one that has much in common with it. When as many came as went, that is
/// tried only with the line across from it.
fn pairs(sheet: &Sheet, lines: Range<usize>) -> Vec<Pair> {
    let sign = |at: usize| sheet.lines[at].sign;
    let (mut pairs, mut at) = (Vec::new(), lines.start);
    while at < lines.end {
        let run = |from: usize, wanted: Sign| {
            from + (from..lines.end)
                .take_while(|at| sign(*at) == wanted)
                .count()
        };
        let middle = run(at, Sign::Removed);
        let end = run(middle, Sign::Added);
        let even = middle - at == end - middle;
        let mut next = middle;
        for (step, gone) in (at..middle).enumerate() {
            let tried = match even {
                true => middle + step..middle + step + 1,
                false => next..end.min(next + TRIED),
            };
            let found = tried.into_iter().find_map(|came| {
                let (old, new) = (&sheet.lines[gone].text, &sheet.lines[came].text);
                let (old, new) = changed(old, new);
                (!old.is_empty() || !new.is_empty()).then_some((gone, came, old, new))
            });
            if let Some(pair) = found {
                next = pair.1 + 1;
                pairs.push(pair);
            }
        }
        at = end.max(at + 1);
    }
    pairs
}

/// A line's text from `cut`, as pieces that are each drawn in one way: its
/// place, what it is, and whether it changed.
pub fn pieces(cut: Range<usize>, paint: Option<&Paint>) -> Vec<(Range<usize>, Part, bool)> {
    let Some(paint) = paint else {
        return vec![(cut, Part::Plain, false)];
    };
    let mut edges = vec![cut.start, cut.end];
    let ranges = paint.parts.iter().map(|(range, _)| range);
    for range in ranges.chain(&paint.words) {
        let inside = [range.start, range.end];
        edges.extend(inside.into_iter().filter(|at| cut.contains(at)));
    }
    edges.sort_unstable();
    edges.dedup();
    let mut pieces: Vec<(Range<usize>, Part, bool)> = Vec::new();
    for pair in edges.windows(2) {
        let within = |range: &Range<usize>| range.start <= pair[0] && pair[1] <= range.end;
        let part = paint.parts.iter().find(|(range, _)| within(range));
        let part = part.map_or(Part::Plain, |(_, part)| *part);
        let word = paint.words.iter().any(within);
        match pieces.last_mut() {
            Some((range, known, was)) if *known == part && *was == word => range.end = pair[1],
            _ => pieces.push((pair[0]..pair[1], part, word)),
        }
    }
    if pieces.is_empty() {
        pieces.push((cut, Part::Plain, false));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::diff::parse;

    const DIFF: &str = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,3 @@\n \
                        // why\n-let kept = rows.len();\n+let total = rows.len();\n fn f() {}\n";

    #[test]
    fn each_side_is_coloured_and_the_changed_words_are_marked() {
        let sheet = Sheet::of(&parse(DIFF)[0]);
        let paints = paint(&sheet, "rs");
        assert!(
            paints[0]
                .parts
                .iter()
                .all(|(_, part)| *part == Part::Comment)
        );
        let said = |at: usize| -> Vec<(&str, Part, bool)> {
            let text = &sheet.lines[at].text;
            let pieces = pieces(0..text.len(), Some(&paints[at]));
            let said = pieces
                .into_iter()
                .map(|(range, part, word)| (&text[range], part, word));
            said.collect()
        };
        assert_eq!(said(1)[0], ("let", Part::Keyword, false));
        assert!(said(1).contains(&("kept", Part::Plain, true)));
        assert!(said(2).contains(&("total", Part::Plain, true)));
        for (at, line) in sheet.lines.iter().enumerate().take(4) {
            let whole: String = said(at).iter().map(|piece| piece.0).collect();
            assert_eq!(whole, line.text);
        }
    }

    #[test]
    fn a_line_is_compared_with_the_one_that_took_its_place() {
        let printed = "diff --git a/a.rs b/a.rs\n@@ -1,2 +1,3 @@\n-    pub start: Date,\n-    pub \
                       end: Date,\n+    /// None when it is blank.\n+    pub start: \
                       Option<Date>,\n+    pub end: Option<Date>,\n";
        let sheet = Sheet::of(&parse(printed)[0]);
        let pairs = pairs(&sheet, 0..5);
        let places: Vec<(usize, usize)> = pairs.iter().map(|pair| (pair.0, pair.1)).collect();
        assert_eq!(places, [(0, 3), (1, 4)]);
        let marked =
            |at: usize, range: &Range<usize>| sheet.lines[at].text[range.clone()].to_string();
        let words: Vec<String> = pairs[0].3.iter().map(|range| marked(3, range)).collect();
        assert_eq!(words, ["Option<", ">"]);
    }

    #[test]
    fn a_row_of_a_cut_line_keeps_its_own_part_of_the_colours() {
        let paint = Paint {
            parts: vec![(2..6, Part::Text)],
            words: std::iter::once(4..9).collect(),
        };
        assert_eq!(
            pieces(3..8, Some(&paint)),
            [
                (3..4, Part::Text, false),
                (4..6, Part::Text, true),
                (6..8, Part::Plain, true)
            ]
        );
        assert_eq!(pieces(0..0, Some(&paint)), [(0..0, Part::Plain, false)]);
        assert_eq!(pieces(0..3, None), [(0..3, Part::Plain, false)]);
    }

    /// How long a large file takes, for a person to read:
    /// `cargo test time_to_paint -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement: run it by hand"]
    fn time_to_paint_a_file_of_5000_lines() {
        let mut printed = String::from("diff --git a/a.rs b/a.rs\n@@ -1,2500 +1,2500 @@\n");
        for at in 0..2500 {
            printed.push_str(&format!("-    let kept = rows.len() + {at}; // why\n"));
            printed.push_str(&format!("+    let total = rows.count() + {at}; // why\n"));
        }
        let file = &parse(&printed)[0];
        let started = std::time::Instant::now();
        let sheet = Sheet::of(file);
        println!("sheet {:?}", started.elapsed());
        let started = std::time::Instant::now();
        assert_eq!(paint(&sheet, "rs").len(), 5000);
        println!("paint {:?}", started.elapsed());
        let opened = Default::default();
        let look = super::super::sheet::Look {
            columns: 100,
            split: false,
            fresh: None,
            opened: &opened,
            whole: None,
            remarks: &[],
        };
        let started = std::time::Instant::now();
        assert!(super::super::sheet::rows(&sheet, &look).len() >= 5000);
        println!("rows {:?}", started.elapsed());
    }
}
