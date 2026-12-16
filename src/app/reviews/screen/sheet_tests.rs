use super::*;
use crate::review::diff::{parse, tests::TWO_HUNKS};

fn look<'a>(opened: &'a HashSet<usize>, remarks: &'a [Remark]) -> Look<'a> {
    Look {
        columns: 80,
        split: false,
        fresh: None,
        opened,
        whole: None,
        remarks,
    }
}

fn items(rows: &[Row]) -> Vec<Item> {
    rows.iter().map(|row| row.item).collect()
}

#[test]
fn folds_stand_for_the_lines_the_diff_leaves_out() {
    let sheet = Sheet::of(&parse(TWO_HUNKS)[0]);
    let gaps: Vec<(u32, u32, u32)> = sheet
        .hunks
        .iter()
        .map(|hunk| (hunk.gap, hunk.old, hunk.new))
        .collect();
    assert_eq!(gaps, [(9, 0, 0), (26, 13, 14)]);
    // The last hunk ends with the file.
    assert_eq!(sheet.after, None);
    let mut opened = HashSet::new();
    let closed = rows(&sheet, &look(&opened, &[]));
    assert_eq!(closed.len(), 2 + 6 + 2);
    assert_eq!(closed[0].item, Item::Fold(0));
    assert_eq!(closed[7].item, Item::Fold(1));
    opened.insert(1);
    let whole: Vec<String> = (1..=41).map(|line| format!("line {line}")).collect();
    let mut look = look(&opened, &[]);
    look.whole = Some(&whole);
    let open = rows(&sheet, &look);
    assert_eq!(open.len(), 1 + 6 + 26 + 2);
    assert_eq!(open[7].item, Item::Open(14, 15));
    assert_eq!(open[32].item, Item::Open(39, 40));
}

#[test]
fn side_by_side_puts_the_two_versions_of_a_line_in_one_row() {
    let sheet = Sheet::of(&parse(TWO_HUNKS)[0]);
    let opened = HashSet::new();
    let mut look = look(&opened, &[]);
    look.split = true;
    assert_eq!(
        items(&rows(&sheet, &look)),
        [
            Item::Fold(0),
            Item::Line(Some(0), Some(0)),
            Item::Line(Some(1), Some(2)),
            Item::Line(None, Some(3)),
            Item::Line(Some(4), Some(4)),
            Item::Line(Some(5), Some(5)),
            Item::Fold(1),
            Item::Line(Some(6), Some(7)),
        ]
    );
}

#[test]
fn a_long_line_takes_more_rows_and_only_rows_in_view_are_named() {
    let long = TWO_HUNKS.replace("let b = 2;", &"b".repeat(170));
    let sheet = Sheet::of(&parse(&long)[0]);
    let opened = HashSet::new();
    let laid = rows(&sheet, &look(&opened, &[]));
    assert_eq!((laid[3].rows, laid[4].top), (3, 6));
    assert_eq!(window(&laid, 0.0, 600.0), 0..10);
    assert_eq!(window(&laid, 12.0, 1.0), 3..10);
    assert_eq!(window(&laid, 900.0, 40.0), 10..10);
    assert_eq!(window(&[], 0.0, 40.0), 0..0);
}

#[test]
fn only_what_is_new_since_the_last_look_can_be_shown() {
    let sheet = Sheet::of(&parse(TWO_HUNKS)[0]);
    let opened = HashSet::new();
    let mut look = look(&opened, &[]);
    look.fresh = Some(&[false, false, false, true, false]);
    let laid = rows(&sheet, &look);
    assert_eq!(items(&laid)[..2], [Item::Read(1), Item::Fold(1)]);
    assert_eq!(laid.len(), 4);
    look.fresh = Some(&[false; 5]);
    assert_eq!(items(&rows(&sheet, &look)), [Item::Read(2)]);
}

#[test]
fn a_remark_follows_its_line_and_one_whose_line_is_gone_comes_first() {
    let sheet = Sheet::of(&parse(TWO_HUNKS)[0]);
    let remark = |old, line| Remark {
        old,
        line,
        who: "CodeRabbit".into(),
        text: "one two three ".repeat(10),
        note: None,
    };
    let remarks = [
        remark(false, Some(11)),
        remark(true, Some(11)),
        remark(false, None),
    ];
    let opened = HashSet::new();
    let laid = rows(&sheet, &look(&opened, &remarks));
    assert_eq!(laid[0].item, Item::Remark(2));
    assert_eq!(laid[0].rows, 3);
    let at = |item| laid.iter().position(|row| row.item == item);
    assert_eq!(at(Item::Remark(1)), Some(4));
    assert_eq!(laid[3].item, Item::Line(Some(1), None));
    assert_eq!(at(Item::Remark(0)), Some(6));
    assert_eq!(laid[5].item, Item::Line(None, Some(2)));
}

#[test]
fn text_that_would_hide_or_turn_around_is_written_out() {
    assert_eq!(shown("\tlet a\t= 1;"), "    let a   = 1;");
    assert_eq!(shown("a\u{202e}b\u{200b}"), "a\\u{202e}b\\u{200b}");
    assert_eq!(shown("one\r"), "one\\r");
    assert!(shown(&"a".repeat(9000)).len() < 4100);
    assert_eq!(cut("", 10), cut("", 1));
    let words = "caf\u{e9}\u{4e2d}\u{6587}";
    let cuts: Vec<&str> = cut(words, 4).into_iter().map(|part| &words[part]).collect();
    assert_eq!(cuts, ["caf\u{e9}", "\u{4e2d}\u{6587}"]);
    assert_eq!(folded("one two three", 8), ["one two", "three"]);
}
