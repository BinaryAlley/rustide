//! Unit tests for [`TextEncoding`].

use crate::{ByteOffset, TextEncoding, TextError};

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
