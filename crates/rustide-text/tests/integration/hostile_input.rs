//! Hostile-input tests for `rustide-text`: files and offsets that no well-behaved caller produces.

use std::borrow::Cow;

use rustide_text::{Bias, ByteOffset, LineIndex, TextBuffer, TextEdit, TextEncoding, TextError, TextVersion};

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
