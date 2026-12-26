//! Hostile-input tests for `rustide-text`: files and offsets that no well-behaved caller produces.

use std::{borrow::Cow, sync::atomic::AtomicBool};

use rustide_text::{
    Bias, ByteOffset, ComparedSide, LineIndex, TextBuffer, TextComparison, TextEdit, TextEncoding, TextError, TextSnapshot, TextVersion, WhiteSpaceAtEnds,
};

#[test]
fn decode_when_bytes_are_truncated_or_invalid_should_return_a_typed_error() {
    // Arrange
    let cases: [&[u8]; 4] = [&[0xE4, 0xB8], &[0xFF, 0xFE, 0x41], &[0xFE, 0xFF, 0xDC, 0x00], &[0x80; 16]];

    for bytes in cases {
        // Act
        let decoded = TextEncoding::decode(bytes);

        // Assert
        assert!(matches!(decoded, Err(TextError::InvalidUtf8 { .. } | TextError::InvalidUtf16)), "bytes: {bytes:?} gave {decoded:?}");
    }
}

#[test]
fn apply_when_offsets_are_at_the_maximum_should_fail_without_changing_the_buffer() {
    // Arrange
    let mut buffer = TextBuffer::new("text");

    // Act
    let result = buffer.apply(&[TextEdit::insert(ByteOffset::new(usize::MAX), "x")]);

    // Assert
    assert!(matches!(result, Err(TextError::OutOfBounds { .. })), "{result:?}");
    assert_eq!((buffer.version(), buffer.snapshot().to_text()), (TextVersion::default(), "text".to_owned()));
}

#[test]
fn line_text_when_text_has_nul_combining_and_four_byte_characters_and_mixed_breaks_should_keep_them() {
    // Arrange
    let buffer = TextBuffer::new("a\0\u{1d11e}e\u{301}\r\n\u{feff}x\ry\n");
    let snapshot = buffer.snapshot();

    // Act
    let lines: Vec<String> = (0..snapshot.line_count()).filter_map(|line| snapshot.line_text(LineIndex::new(line)).map(Cow::into_owned)).collect();

    // Assert
    assert_eq!(lines, ["a\0\u{1d11e}e\u{301}", "\u{feff}x", "y", ""]);
}

#[test]
fn line_text_when_one_line_is_a_megabyte_should_return_all_of_it() {
    // Arrange
    let long_line = "x".repeat(1 << 20);
    let mut buffer = TextBuffer::new(&long_line);

    // Act
    let snapshot = buffer.apply(&[TextEdit::insert(ByteOffset::new(1 << 19), "\n")]).expect("the middle is a boundary");

    // Assert
    assert_eq!(snapshot.line_length(LineIndex::new(0)), Some(ByteOffset::new(1 << 19)));
    assert_eq!(snapshot.line_length(LineIndex::new(1)), Some(ByteOffset::new(1 << 19)));
    assert_eq!(buffer.map_offset(ByteOffset::new(1 << 20), TextVersion::default(), Bias::Left), Ok(ByteOffset::new((1 << 20) + 1)));
}

/// Covers COMPARE-003 and COMPARE-007 for texts that nobody writes: whatever they hold, there is a result, and very long lines have no marks.
#[test]
fn try_new_when_texts_are_strange_should_still_compare_them() {
    // Arrange
    let long = "word ".repeat(200_000);
    let cases = [
        ("a line of a megabyte", format!("{long}one"), format!("{long}two"), 1, 0),
        ("characters of all kinds", "a\0 \u{1d11e}e\u{301}\r\n\u{feff}x\ry".to_owned(), "a\0 \u{1d11e}e\u{300}\n\u{feff}x\ny".to_owned(), 1, 1),
        ("a byte order mark", "\u{feff}a".to_owned(), "a".to_owned(), 1, 1),
        ("nothing against line breaks", String::new(), "\r\n\r\n".to_owned(), 1, 0),
    ];
    for (case, left, right, difference_count, mark_count) in cases {
        let (left, right) = (TextSnapshot::new(&left, TextVersion::default()), TextSnapshot::new(&right, TextVersion::default()));

        // Act
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");

        // Assert
        let marks = comparison.changed_words(ComparedSide::Left, LineIndex::default());
        assert_eq!((comparison.difference_count(), marks.len()), (difference_count, mark_count), "{case}");
    }
}
