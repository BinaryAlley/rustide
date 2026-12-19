//! Hostile-input tests for [`SnapshotSearch`]: texts, places and expressions that no well-behaved caller produces.

use std::{ops::Range, sync::atomic::AtomicBool};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_text_search::{SnapshotSearch, TextPattern, TextQuery};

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

#[test]
fn matches_when_the_text_has_unusual_characters_should_give_places_between_whole_characters() {
    for text in ["", "\0", "\0𝄞b", "\u{FEFF}a", "e\u{301}", "a\rb\r\nc\nd", "\r\n\r\n"] {
        // Arrange
        let search = search_for(".*?", text).expect("the expression is valid");

        // Act
        let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert!(!found.ranges.is_empty(), "{text:?}: an expression that matches nothing matches everywhere");
        for each in &found.ranges {
            assert!(text.get(each.start.get()..each.end.get()).is_some(), "{text:?}: {each:?}");
        }
    }
}

#[test]
fn matches_when_the_text_is_one_line_of_a_megabyte_should_find_what_is_at_its_end() {
    // Arrange
    let text = format!("{}needle", "x".repeat(1_000_000));
    let search = search_for("needle$", &text).expect("the expression is valid");

    // Act
    let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    assert_eq!(found.ranges, [range(1_000_000, 1_000_006)]);
}

#[test]
fn matches_when_an_expression_takes_other_engines_for_ever_should_come_to_an_end() {
    // Arrange
    let text = format!("{}b", "a".repeat(50_000));
    let search = search_for("^(a+)+$", &text).expect("the expression is valid");

    // Act
    let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    assert!(found.ranges.is_empty(), "{:?}", found.ranges);
}

#[test]
fn searching_when_the_places_are_not_in_the_text_should_find_nothing_there() {
    // Arrange
    let search = search_for("a", "aéa").expect("the expression is valid");
    let (far, not_stopped) = (range(usize::MAX, usize::MAX), AtomicBool::new(false));

    // Act
    let near = search.matches_near(far.clone(), &not_stopped).expect("nobody stopped it");
    let after = search.matches_after(&far, &not_stopped).expect("nobody stopped it");

    // Assert
    assert!(near.is_empty() && after.ranges.is_empty() && !after.has_more, "{near:?}, {after:?}");
}

#[test]
fn matches_near_when_the_part_begins_and_ends_inside_characters_should_not_fail() {
    // Arrange
    let search = search_for("a", "éaé").expect("the expression is valid");

    // Act
    let found = search.matches_near(range(1, 4), &AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    assert_eq!(found, [range(2, 3)]);
}
