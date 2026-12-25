//! Unit tests for [`TextEncoding`].

use crate::{ByteOffset, LineIndex, TextEncoding, TextError};

#[test]
fn decode_when_bytes_have_a_byte_order_mark_should_find_the_encoding_and_drop_the_mark() {
    // Arrange
    let cases = [
        (b"plain".to_vec(), TextEncoding::Utf8),
        (vec![0xEF, 0xBB, 0xBF, b'a'], TextEncoding::Utf8WithByteOrderMark),
        (vec![0xFF, 0xFE, b'a', 0], TextEncoding::Utf16LittleEndian),
        (vec![0xFE, 0xFF, 0, b'a'], TextEncoding::Utf16BigEndian),
    ];

    for (bytes, encoding) in cases {
        // Act
        let decoded = TextEncoding::decode(&bytes).expect("the bytes are text");

        // Assert
        assert_eq!(decoded.encoding, encoding);
        assert!(!decoded.text.starts_with('\u{FEFF}'), "{encoding:?}");
    }
}

#[test]
fn encode_when_decoded_again_should_give_the_same_text_and_encoding() {
    // Arrange
    let text = "a\u{e9}\u{4e2d}\u{1d11e}\r\nb";
    let encodings = [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian];

    for encoding in encodings {
        // Act
        let decoded = TextEncoding::decode(&encoding.encode(text));

        // Assert
        assert_eq!(decoded.map(|read| (read.text, read.encoding)), Ok((text.to_owned(), encoding)));
    }
}

#[test]
fn decode_when_bytes_are_not_text_should_say_why() {
    // Arrange
    let cases = [
        (vec![b'a', 0xFF, b'b'], TextError::InvalidUtf8 { offset: ByteOffset::new(1) }),
        (vec![0xEF, 0xBB, 0xBF, b'a', 0xC3], TextError::InvalidUtf8 { offset: ByteOffset::new(4) }),
        (vec![0xFF, 0xFE, b'a'], TextError::InvalidUtf16),
        (vec![0xFF, 0xFE, 0x00, 0xD8], TextError::InvalidUtf16),
    ];

    for (bytes, expected) in cases {
        // Act
        let decoded = TextEncoding::decode(&bytes);

        // Assert
        assert_eq!(decoded, Err(expected), "bytes: {bytes:?}");
    }
}

#[test]
fn name_when_called_should_name_each_encoding() {
    // Act
    let names =
        [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian].map(TextEncoding::name);

    // Assert
    assert_eq!(names, ["UTF-8", "UTF-8 with BOM", "UTF-16 LE", "UTF-16 BE"]);
}

/// Covers RECOVER-005: what was kept with a name comes back in the same encoding.
#[test]
fn of_name_when_given_the_name_of_an_encoding_should_return_that_encoding() {
    // Arrange
    let code_pages = [874, 932, 936, 949, 950, 1250, 1251, 1252, 1253, 1254, 1255, 1256, 1257, 1258].map(TextEncoding::of_code_page);
    let others = [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian];

    for encoding in others.into_iter().chain(code_pages) {
        // Act
        let found = TextEncoding::of_name(encoding.name());

        // Assert
        assert_eq!(found, Some(encoding), "{}", encoding.name());
    }
}

#[test]
fn of_name_when_the_name_is_unknown_should_return_nothing() {
    for name in ["", "utf-8", "UTF-8 ", "windows-9999", "UTF-16", "\0"] {
        // Act
        let found = TextEncoding::of_name(name);

        // Assert
        assert_eq!(found, None, "{name:?}");
    }
}

/// Covers ENCODING-030.
#[test]
fn of_code_page_when_the_number_is_known_should_name_that_encoding_and_else_be_utf8() {
    // Arrange
    let cases = [
        (874, "windows-874"),
        (932, "Shift_JIS"),
        (936, "GBK"),
        (949, "EUC-KR"),
        (950, "Big5"),
        (1250, "windows-1250"),
        (1251, "windows-1251"),
        (1252, "windows-1252"),
        (1253, "windows-1253"),
        (1254, "windows-1254"),
        (1255, "windows-1255"),
        (1256, "windows-1256"),
        (1257, "windows-1257"),
        (1258, "windows-1258"),
        (65001, "UTF-8"),
        (437, "UTF-8"),
        (0, "UTF-8"),
        (u32::MAX, "UTF-8"),
    ];

    for (number, expected) in cases {
        // Act
        let encoding = TextEncoding::of_code_page(number);

        // Assert
        assert_eq!(encoding.name(), expected, "code page {number}");
    }
}

/// Covers ENCODING-010.
#[test]
fn try_encode_when_the_encoding_has_every_character_should_give_its_bytes() {
    // Arrange
    let cases = [
        (TextEncoding::Utf8, "\u{e9}", vec![0xC3, 0xA9]),
        (TextEncoding::Utf8WithByteOrderMark, "a", vec![0xEF, 0xBB, 0xBF, b'a']),
        (TextEncoding::Utf16LittleEndian, "a", vec![0xFF, 0xFE, b'a', 0]),
        (TextEncoding::Utf16BigEndian, "a", vec![0xFE, 0xFF, 0, b'a']),
        (TextEncoding::of_code_page(1252), "\u{e9}\u{20ac}\r\n", vec![0xE9, 0x80, b'\r', b'\n']),
        (TextEncoding::of_code_page(1251), "\u{434}", vec![0xE4]),
        (TextEncoding::of_code_page(932), "\u{3042}", vec![0x82, 0xA0]),
        (TextEncoding::of_code_page(1252), "", vec![]),
    ];

    for (encoding, text, expected) in cases {
        // Act
        let bytes = encoding.try_encode(text);

        // Assert
        assert_eq!(bytes, Ok(expected), "{}: {text:?}", encoding.name());
    }
}

/// Covers ENCODING-011: also a character that the tables would turn into a similar one, such as the yen sign into a backslash.
#[test]
fn try_encode_when_a_character_is_missing_should_name_it_and_its_line() {
    // Arrange
    let cases = [(1252, "\u{4e2d}", '\u{4e2d}', 0), (1252, "\u{e9}\r\nb\nc\rd \u{1f600} \u{4e2d}", '\u{1f600}', 3), (932, "\u{3042}\n\u{a5}", '\u{a5}', 1)];

    for (number, text, character, line) in cases {
        let encoding = TextEncoding::of_code_page(number);

        // Act
        let refused = encoding.try_encode(text);

        // Assert
        assert_eq!(refused, Err(TextError::MissingCharacter { character, line: LineIndex::new(line), encoding: encoding.name() }), "{text:?}");
    }
}

/// Covers ENCODING-011: the sentence that the status bar ends with counts lines from 1, and shows a character that cannot be seen by its number.
#[test]
fn try_encode_when_a_character_is_missing_should_say_so_in_words() {
    // Arrange
    let encoding = TextEncoding::of_code_page(1252);

    // Act
    let messages = ["a\n\u{4e2d}", "\u{202e}"].map(|text| encoding.try_encode(text).map_err(|error| error.to_string()));

    // Assert
    assert_eq!(messages[0], Err("windows-1252 has no character '\u{4e2d}', which is in line 2".to_owned()));
    assert_eq!(messages[1], Err("windows-1252 has no character '\\u{202e}', which is in line 1".to_owned()));
}

/// Whoever needs bytes whatever the text holds gets all of the text.
#[test]
fn encode_when_the_code_page_lacks_a_character_should_give_utf8_with_its_mark() {
    // Act
    let bytes = TextEncoding::of_code_page(1252).encode("\u{e9}\u{4e2d}");

    // Assert
    let read = TextEncoding::decode(&bytes).map(|decoded| (decoded.text, decoded.encoding));
    assert_eq!(read, Ok(("\u{e9}\u{4e2d}".to_owned(), TextEncoding::Utf8WithByteOrderMark)));
}
