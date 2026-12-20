//! Unit tests for the UTF-16 offsets.

use super::{BYTES_COUNTED_AT_ONCE, offset_of_utf16, utf16_length};

#[test]
fn utf16_length_when_characters_differ_should_count_their_units() {
    for text in ["", "abc", "\u{e9}\u{6f22}", "a\u{1f600}b\u{1f680}"] {
        // Act
        let length = utf16_length(text);

        // Assert
        assert_eq!(length, text.encode_utf16().count(), "text: {text:?}");
    }
}

#[test]
fn offset_of_utf16_when_a_text_is_long_should_find_each_character() {
    // Arrange
    let text = "a\u{e9}\u{6f22}\u{1f600}".repeat(BYTES_COUNTED_AT_ONCE / 4);
    let mut units = 0;

    for (offset, character) in text.char_indices() {
        // The places around the parts that are counted at once, and some others.
        if offset % BYTES_COUNTED_AT_ONCE < 12 || offset % 997 == 0 {
            // Act
            let found = offset_of_utf16(&text, units);

            // Assert
            assert_eq!(found, offset, "unit {units}");
        }
        units += character.len_utf16();
    }
    assert_eq!([offset_of_utf16(&text, units), offset_of_utf16(&text, units + 5)], [text.len(); 2], "at the end and past it");
}
