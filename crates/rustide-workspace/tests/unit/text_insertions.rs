//! Unit tests for [`TextInsertions`].

use crate::text_insertions::{TextInsertions, ending_at, line_start};

/// Covers FILEOP-090: lines go in where they belong, in their order at the same place, whatever order they were added in.
#[test]
fn finish_when_lines_were_added_out_of_order_should_put_each_in_its_place() {
    // Arrange
    let mut insertions = TextInsertions::new("a\nb\r\nc");
    insertions.add_lines(2, &["second".to_owned()]);
    insertions.add_lines(0, &["first".to_owned()]);
    insertions.add_lines(2, &["third".to_owned()]);
    insertions.add_lines(6, &["last".to_owned()]);

    // Act
    let result = insertions.finish();

    // Assert
    assert_eq!(result, "first\na\nsecond\nthird\nb\r\nc\r\nlast");
}

/// Covers FILEOP-090: new lines end as the line before them, or as the one after them at the start.
#[test]
fn ending_at_when_asked_for_a_place_should_return_the_ending_of_the_neighbor() {
    // Assert
    assert_eq!(ending_at("a\r\nb\n", 3), "\r\n");
    assert_eq!(ending_at("a\r\nb\n", 5), "\n");
    assert_eq!(ending_at("a\r\nb\n", 0), "\r\n");
    assert_eq!(ending_at("a", 1), "\n");
}

/// Covers FILEOP-090: the start of a line is after the line ending before it.
#[test]
fn line_start_when_a_place_is_in_a_line_should_return_where_it_begins() {
    // Assert
    assert_eq!(line_start("ab\ncd", 4), 3);
    assert_eq!(line_start("ab\ncd", 1), 0);
}
