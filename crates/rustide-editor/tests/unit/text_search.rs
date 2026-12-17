//! Unit tests for the text search functions.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::text_search::{matching_bracket, next_occurrence, occurrences, word_and_next};

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

#[test]
fn occurrences_when_the_needle_repeats_should_find_each_without_overlap() {
    // Arrange
    let text = snapshot("aaaa ab aa");

    // Act
    let found = occurrences(&text, "aa");

    // Assert
    assert_eq!(found, [range(0, 2), range(2, 4), range(8, 10)]);
    assert_eq!(occurrences(&text, ""), []);
}

#[test]
fn next_occurrence_when_the_end_is_reached_should_wrap_to_the_start_and_skip_taken_ones() {
    // Arrange
    let text = snapshot("x y x y x");

    // Act
    let wrapped = next_occurrence(&text, "x", ByteOffset::new(5), |found| found.start != ByteOffset::new(8));

    // Assert
    assert_eq!(wrapped, Some(range(0, 1)), "EDITOR-097");
    assert_eq!(next_occurrence(&text, "z", ByteOffset::new(0), |_| true), None);
}

#[test]
fn matching_bracket_when_beside_a_bracket_should_land_on_the_other_side_of_its_match() {
    // Arrange
    let text = snapshot("f(a[1], {b});");

    // Act
    let forward = matching_bracket(&text, ByteOffset::new(1));
    let backward = matching_bracket(&text, ByteOffset::new(12));
    let none = matching_bracket(&text, ByteOffset::new(5));

    // Assert
    assert_eq!(forward, Some(ByteOffset::new(12)), "EDITOR-113: before ( goes past )");
    assert_eq!(backward, Some(ByteOffset::new(1)), "EDITOR-113: after ) goes before (");
    assert_eq!(none, None);
    assert_eq!(matching_bracket(&snapshot("(("), ByteOffset::new(0)), None, "an unmatched bracket has nowhere to go");
}

#[test]
fn word_and_next_when_inside_a_word_should_give_it_and_the_following_word() {
    // Arrange
    let text = snapshot("one, two three");

    // Act
    let pair = word_and_next(&text, ByteOffset::new(1));

    // Assert
    assert_eq!(pair, Some((range(0, 3), range(5, 8))));
    assert_eq!(word_and_next(&text, ByteOffset::new(14)), None, "no word follows the last one");
}
