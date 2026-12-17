//! Unit tests for [`TextSnapshot`].

use std::borrow::Cow;

use crate::{ByteOffset, LineIndex, TextError, TextPosition, TextSnapshot, TextVersion};

/// Returns a snapshot of `text` at the first version.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

#[test]
fn line_text_when_lines_end_differently_should_leave_out_each_line_break() {
    // Arrange
    let text = snapshot("first\r\nsecond\nthird\rlast");

    // Act
    let lines: Vec<String> = (0..text.line_count()).filter_map(|line| text.line_text(LineIndex::new(line)).map(Cow::into_owned)).collect();

    // Assert
    assert_eq!(lines, ["first", "second", "third", "last"]);
    assert_eq!(text.line_text(LineIndex::new(4)), None);
}

#[test]
fn line_count_when_text_ends_with_a_line_break_should_count_the_empty_last_line() {
    // Arrange
    let cases = [("", 1), ("a", 1), ("a\n", 2), ("a\r\nb", 2), ("\n\n", 3)];

    for (text, expected) in cases {
        // Act
        let count = snapshot(text).line_count();

        // Assert
        assert_eq!(count, expected, "text: {text:?}");
    }
}

#[test]
fn line_start_and_line_end_when_called_should_bound_the_line_without_its_break() {
    // Arrange
    let text = snapshot("ab\r\ncd\n");

    // Act
    let bounds: Vec<_> = (0..4).map(|line| (text.line_start(LineIndex::new(line)), text.line_end(LineIndex::new(line)))).collect();

    // Assert
    assert_eq!(
        bounds,
        [
            (Some(ByteOffset::new(0)), Some(ByteOffset::new(2))),
            (Some(ByteOffset::new(4)), Some(ByteOffset::new(6))),
            (Some(ByteOffset::new(7)), Some(ByteOffset::new(7))),
            (None, None),
        ]
    );
    assert_eq!(text.line_length(LineIndex::new(1)), Some(ByteOffset::new(2)));
}

#[test]
fn position_of_and_offset_of_when_round_tripped_should_give_the_same_offset() {
    // Arrange
    let text = snapshot("a\u{e9}\nxyz");

    for offset in [0, 1, 3, 4, 5, 7] {
        // Act
        let position = text.position_of(ByteOffset::new(offset));
        let back = text.offset_of(position);

        // Assert
        assert_eq!(back, ByteOffset::new(offset), "position: {position:?}");
    }
}

#[test]
fn offset_of_when_the_position_is_outside_the_text_should_keep_it_inside() {
    // Arrange
    let text = snapshot("ab\n\u{e9}z");
    let cases = [
        (TextPosition::new(LineIndex::new(0), ByteOffset::new(10)), ByteOffset::new(2)),
        (TextPosition::new(LineIndex::new(9), ByteOffset::new(0)), ByteOffset::new(3)),
        (TextPosition::new(LineIndex::new(1), ByteOffset::new(1)), ByteOffset::new(3)),
    ];

    for (position, expected) in cases {
        // Act
        let offset = text.offset_of(position);

        // Assert
        assert_eq!(offset, expected, "position: {position:?}");
    }
}

#[test]
fn text_in_when_the_range_is_wrong_should_say_why() {
    // Arrange
    let text = snapshot("a\u{e9}b");
    let cases = [
        (ByteOffset::new(2)..ByteOffset::new(1), TextError::InvertedRange { start: ByteOffset::new(2), end: ByteOffset::new(1) }),
        (ByteOffset::new(0)..ByteOffset::new(9), TextError::OutOfBounds { end: ByteOffset::new(9), length: ByteOffset::new(4) }),
        (ByteOffset::new(0)..ByteOffset::new(2), TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
    ];

    for (range, expected) in cases {
        // Act
        let result = text.text_in(range.clone());

        // Assert
        assert_eq!(result, Err(expected), "range: {range:?}");
    }
    assert_eq!(text.text_in(ByteOffset::new(1)..ByteOffset::new(3)).map(Cow::into_owned), Ok("\u{e9}".to_owned()));
}

#[test]
fn chars_after_and_chars_before_when_called_should_walk_away_from_the_offset() {
    // Arrange
    let text = snapshot("ab\u{e9}c");

    // Act
    let after: String = text.chars_after(ByteOffset::new(2)).collect();
    let before: String = text.chars_before(ByteOffset::new(4)).collect();
    let inside: String = text.chars_after(ByteOffset::new(3)).collect();

    // Assert
    assert_eq!(after, "\u{e9}c");
    assert_eq!(before, "\u{e9}ba");
    assert_eq!(inside, "");
    assert_eq!((text.character_after(ByteOffset::new(5)), text.character_before(ByteOffset::new(0))), (None, None));
}

#[test]
fn floor_to_character_when_inside_a_character_should_move_to_its_start() {
    // Arrange
    let text = snapshot("a\u{4e2d}b");

    // Act
    let floors: Vec<_> = [0, 1, 2, 3, 4, 5, 99].map(|offset| text.floor_to_character(ByteOffset::new(offset)).get()).to_vec();

    // Assert
    assert_eq!(floors, [0, 1, 1, 1, 4, 5, 5]);
}

#[test]
fn to_text_and_chunks_when_called_should_give_the_whole_text() {
    // Arrange
    let text = snapshot("one\ntwo");

    // Act
    let joined: String = text.chunks().collect();

    // Assert
    assert_eq!(joined, text.to_text());
    assert_eq!((text.length(), text.is_empty(), text.last_line()), (ByteOffset::new(7), false, LineIndex::new(1)));
}

#[test]
fn utf16_of_and_offset_of_utf16_when_text_has_wide_characters_should_convert_both_ways() {
    // Arrange
    let snapshot = TextSnapshot::new("a\u{e9}\u{1f600}b", TextVersion::default());

    // Act
    let units: Vec<usize> = [0, 1, 3, 7, 8, 99].map(|offset| snapshot.utf16_of(ByteOffset::new(offset))).to_vec();
    let offsets: Vec<usize> = [0, 1, 2, 3, 4, 5, 99].map(|count| snapshot.offset_of_utf16(count).get()).to_vec();

    // Assert
    assert_eq!(units, [0, 1, 2, 4, 5, 5]);
    assert_eq!(offsets, [0, 1, 3, 3, 7, 8, 8]);
    assert_eq!(snapshot.utf16_length(), 5);
}
