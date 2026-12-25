//! Unit tests for [`SourcePosition`].

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::SourcePosition;

#[test]
fn offset_in_when_the_position_was_made_of_an_offset_should_return_that_offset() {
    // Arrange
    let text = TextSnapshot::new("a\n\u{e4}\u{1F600}b\r\n", TextVersion::default());

    for (offset, line, column) in [(0, 1, 1), (2, 2, 1), (4, 2, 2), (8, 2, 4), (9, 2, 5), (11, 3, 1)] {
        // Act
        let position = SourcePosition::of(ByteOffset::new(offset), &text);

        // Assert
        assert_eq!(position, SourcePosition { line, column: Some(column) }, "offset: {offset}");
        assert_eq!(position.offset_in(&text), Some(ByteOffset::new(offset)), "offset: {offset}");
    }
}

#[test]
fn offset_in_when_the_text_is_shorter_should_stay_in_it() {
    // Arrange
    let text = TextSnapshot::new("abc\nde", TextVersion::default());
    let cases = [((1, Some(90)), Some(3)), ((2, None), Some(4)), ((2, Some(0)), Some(4)), ((3, Some(1)), None), ((u32::MAX, Some(u32::MAX)), None)];

    for ((line, column), expected) in cases {
        // Act
        let offset = SourcePosition { line, column }.offset_in(&text);

        // Assert
        assert_eq!(offset, expected.map(ByteOffset::new), "line: {line}, column: {column:?}");
    }
}
