//! Unit tests for [`ClassifiedRanges`].

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::classified_ranges::{ClassifiedRanges, SEMANTIC_PIECE_LENGTH};

/// Returns the range from byte `start` to byte `end`.
const fn bytes(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

#[test]
fn add_when_ranges_overlap_or_touch_should_merge_them() {
    // Arrange
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 10));
    classified.add(bytes(20, 30));

    // Act
    classified.add(bytes(10, 20));

    // Assert
    assert!(classified.covers(&bytes(0, 30), None), "the three ranges make one");
    assert_eq!(classified.next_request(&bytes(0, 30), &TextSnapshot::new(&"x".repeat(30), TextVersion::default())), None);
}

#[test]
fn add_when_ranges_are_apart_should_keep_the_gap_between_them() {
    // Arrange
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 10));

    // Act
    classified.add(bytes(20, 30));

    // Assert
    assert!(!classified.covers(&bytes(0, 30), None));
    assert_eq!(classified.next_request(&bytes(0, 30), &TextSnapshot::new(&"x".repeat(30), TextVersion::default())), Some(bytes(10, 20)));
}

#[test]
fn add_when_the_range_is_empty_should_classify_nothing() {
    // Arrange
    let mut classified = ClassifiedRanges::default();

    // Act
    classified.add(bytes(5, 5));

    // Assert
    assert!(!classified.covers(&bytes(4, 6), None));
}

#[test]
fn add_when_the_range_spans_several_ranges_should_swallow_them() {
    // Arrange
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(2, 4));
    classified.add(bytes(6, 8));
    classified.add(bytes(12, 14));

    // Act
    classified.add(bytes(3, 13));

    // Assert
    assert!(classified.covers(&bytes(2, 14), None));
    assert!(!classified.covers(&bytes(0, 14), None), "the text before the first range is still unclassified");
}

#[test]
fn covers_when_the_gap_is_inside_the_pending_request_should_be_true() {
    // Arrange
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 10));
    classified.add(bytes(20, 30));

    // Act
    let is_covered = classified.covers(&bytes(5, 25), Some(&bytes(8, 22)));

    // Assert
    assert!(is_covered);
}

#[test]
fn covers_when_the_pending_request_misses_part_of_the_gap_should_be_false() {
    // Arrange
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 10));

    // Act
    let is_covered = classified.covers(&bytes(0, 30), Some(&bytes(10, 20)));

    // Assert
    assert!(!is_covered);
}

#[test]
fn covers_when_the_range_is_empty_should_be_true() {
    // Arrange
    let classified = ClassifiedRanges::default();

    // Act
    let is_covered = classified.covers(&bytes(7, 7), None);

    // Assert
    assert!(is_covered);
}

#[test]
fn next_request_when_nothing_is_classified_should_ask_for_the_view() {
    // Arrange
    let snapshot = TextSnapshot::new("aa\nbb\ncc\ndd\n", TextVersion::default());
    let classified = ClassifiedRanges::default();

    // Act
    let next = classified.next_request(&bytes(3, 8), &snapshot);

    // Assert
    assert_eq!(next, Some(bytes(3, 8)));
}

#[test]
fn next_request_when_the_view_is_classified_should_ask_for_the_text_after_it_then_before_it() {
    // Arrange
    let snapshot = TextSnapshot::new("aa\nbb\ncc\ndd\n", TextVersion::default());
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(3, 8));

    // Act
    let after = classified.next_request(&bytes(3, 8), &snapshot);
    classified.add(bytes(8, 12));
    let before = classified.next_request(&bytes(3, 8), &snapshot);

    // Assert
    assert_eq!(after, Some(bytes(8, 12)), "the text after the view comes first");
    assert_eq!(before, Some(bytes(0, 3)), "then the text before it");
}

#[test]
fn next_request_when_the_whole_text_is_classified_should_ask_nothing() {
    // Arrange
    let snapshot = TextSnapshot::new("aa\nbb\n", TextVersion::default());
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 6));

    // Act
    let next = classified.next_request(&bytes(3, 5), &snapshot);

    // Assert
    assert_eq!(next, None);
}

#[test]
fn next_request_when_the_text_is_empty_should_ask_nothing() {
    // Arrange
    let snapshot = TextSnapshot::new("", TextVersion::default());
    let classified = ClassifiedRanges::default();

    // Act
    let next = classified.next_request(&bytes(0, 0), &snapshot);

    // Assert
    assert_eq!(next, None);
}

#[test]
fn next_request_when_the_rest_is_longer_than_a_piece_should_cut_it_at_a_line_start() {
    // Arrange
    let line = "0123456789abcdefghijklmnopqrstu\n";
    let text = line.repeat(SEMANTIC_PIECE_LENGTH / line.len() * 3);
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, line.len()));

    // Act
    let next = classified.next_request(&bytes(0, line.len()), &snapshot).expect("most of the text is unclassified");

    // Assert
    assert_eq!(next.start, ByteOffset::new(line.len()), "the piece starts where the view's classification ends");
    let length = next.end.get() - next.start.get();
    assert!(length >= SEMANTIC_PIECE_LENGTH && length <= SEMANTIC_PIECE_LENGTH + line.len(), "the piece is about a piece long: {length}");
    assert_eq!(next.end.get() % line.len(), 0, "the piece ends at the start of a line");
}

#[test]
fn next_request_when_the_view_has_a_gap_should_ask_for_it_before_the_rest() {
    // Arrange
    let snapshot = TextSnapshot::new("aa\nbb\ncc\ndd\n", TextVersion::default());
    let mut classified = ClassifiedRanges::default();
    classified.add(bytes(0, 3));
    classified.add(bytes(6, 9));

    // Act
    let next = classified.next_request(&bytes(0, 9), &snapshot);

    // Assert
    assert_eq!(next, Some(bytes(3, 6)));
}
