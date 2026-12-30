//! Unit tests for the names of the parts of a [`ListScrollBar`](crate::ListScrollBar).

use super::part_name;

/// Covers SCROLLBAR-030: the parts are called like their bar.
#[test]
fn part_name_when_called_should_take_the_place_of_the_bar() {
    for (bar, expected) in [("tree-scroll-bar", "tree-scroll-thumb"), ("list-scroll", "list-scroll-thumb"), ("bar", "thumb"), ("", "-thumb")] {
        assert_eq!(part_name(bar, "thumb"), expected);
    }
}
