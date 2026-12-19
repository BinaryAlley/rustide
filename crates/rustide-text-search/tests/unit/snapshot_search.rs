//! Unit tests for [`SnapshotSearch`]: what it searches when only a part of the text is wanted.

use std::{ops::Range, sync::atomic::AtomicBool};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::NEAR_MARGIN;
use crate::{SnapshotSearch, TextPattern, TextQuery};

/// Returns the search for the regular expression `expression` in `text`.
///
/// # Errors
///
/// Returns why `expression` cannot be searched for.
fn search_for(expression: &str, text: &str) -> Result<SnapshotSearch, String> {
    let query = TextQuery { text: expression.to_owned(), should_match_case: true, should_match_whole_word: false, should_use_expressions: true };
    SnapshotSearch::new(&TextPattern::new(&query)?, TextSnapshot::new(text, TextVersion::default()))
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Covers QUICKFIND-016: what is marked first is what is marked in the end.
#[test]
fn matches_near_when_the_part_is_far_inside_the_text_should_give_the_same_as_the_whole_search() {
    let cases = [("many lines", "é needle\r\n".repeat(5_000)), ("one line", "é needle ".repeat(5_000))];
    for (case, text) in cases {
        // Arrange
        let search = search_for("needle|é", &text).expect("the expression is valid");
        let visible = range(25_001, 26_000);
        let mut expected = search.matches(&AtomicBool::new(false)).expect("nobody stopped it").ranges;
        expected.retain(|place| place.start <= visible.end && place.end >= visible.start);

        // Act
        let found = search.matches_near(visible, &AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert!(!expected.is_empty(), "{case}");
        assert_eq!(found, expected, "{case}");
    }
}

#[test]
fn matches_near_when_the_search_ends_before_the_text_should_not_take_that_for_its_end() {
    // Arrange
    let text = "x".repeat(NEAR_MARGIN * 3);
    let search = search_for(r"x\z|x$", &text).expect("the expression is valid");

    // Act
    let found = search.matches_near(range(0, 10), &AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn start_before_when_lines_begin_shortly_before_the_place_should_be_the_start_of_one() {
    let long_line = "x".repeat(NEAR_MARGIN * 2);
    let cases = [
        ("the start of the text", "one\ntwo".to_owned(), 5, 0),
        ("past the end of the text", "one\ntwo".to_owned(), usize::MAX, 0),
        ("a long line", long_line.clone(), NEAR_MARGIN + 7, 7),
        ("a line that begins after a long one", format!("{long_line}\ntwo"), NEAR_MARGIN * 2 + 2, NEAR_MARGIN * 2 + 1),
    ];
    for (case, text, place, expected) in cases {
        // Arrange
        let search = search_for("x", &text).expect("the expression is valid");

        // Act
        let start = search.start_before(place);

        // Assert
        assert_eq!(start, expected, "{case}");
    }
}
