//! The example layout the README tells a newcomer to open still reads.

use krang_desktop::shell::layout::parse_layout;

#[test]
fn the_example_layout_opens_six_panes() {
    let tab = parse_layout(include_str!("../docs/examples/demo.toml")).expect("the example reads");
    assert_eq!(tab.title, "demo");
    assert_eq!(tab.tree.leaves().len(), 6);
}
