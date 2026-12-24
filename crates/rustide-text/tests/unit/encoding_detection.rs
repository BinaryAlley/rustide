//! Unit tests for [`EncodingDetection`].

use std::path::Path;

use proptest::{
    collection,
    prelude::{any, prop_assert, prop_assert_eq, proptest},
    sample,
};

use crate::{ByteOffset, EncodingDetection, TextEncoding, TextError};

/// "é" in Windows-1252, which is no UTF-8.
const ACCENT: u8 = 0xE9;

/// Returns the encoding of Western Europe.
fn western() -> TextEncoding {
    TextEncoding::of_code_page(1252)
}

/// Covers ENCODING-001: the option changes nothing about a file with a signature.
#[test]
fn decode_when_the_file_has_a_signature_should_follow_it() {
    // Arrange
    let cases = [
        (vec![0xEF, 0xBB, 0xBF, 0xC3, 0xA9], TextEncoding::Utf8WithByteOrderMark),
        (vec![0xFF, 0xFE, ACCENT, 0], TextEncoding::Utf16LittleEndian),
        (vec![0xFE, 0xFF, 0, ACCENT], TextEncoding::Utf16BigEndian),
    ];

    for (bytes, encoding) in cases {
        for detects_utf8 in [true, false] {
            // Act
            let decoded = EncodingDetection::new(western(), detects_utf8).decode(&bytes);

            // Assert
            let found = decoded.map(|read| (read.text, read.encoding));
            assert_eq!(found, Ok(("\u{e9}".to_owned(), encoding)), "detects UTF-8: {detects_utf8}");
        }
    }
}

/// Covers ENCODING-002.
#[test]
fn decode_when_utf8_is_detected_should_take_valid_utf8_as_utf8_and_the_rest_in_the_encoding_of_the_system() {
    // Arrange
    let detection = EncodingDetection::new(western(), true);

    // Act
    let [plain, valid, other] = [b"a".as_slice(), &[0xC3, 0xA9], &[b'a', ACCENT]].map(|bytes| detection.decode(bytes).map(|read| (read.text, read.encoding)));

    // Assert
    assert_eq!(plain, Ok(("a".to_owned(), TextEncoding::Utf8)));
    assert_eq!(valid, Ok(("\u{e9}".to_owned(), TextEncoding::Utf8)));
    assert_eq!(other, Ok(("a\u{e9}".to_owned(), western())));
}

/// Covers ENCODING-003.
#[test]
fn decode_when_utf8_is_not_detected_should_read_every_file_in_the_encoding_of_the_system() {
    // Arrange
    let detection = EncodingDetection::new(western(), false);

    // Act
    let [plain, valid, other] = [b"a".as_slice(), &[0xC3, 0xA9], &[b'a', ACCENT]].map(|bytes| detection.decode(bytes).map(|read| (read.text, read.encoding)));

    // Assert
    assert_eq!(plain, Ok(("a".to_owned(), western())));
    assert_eq!(valid, Ok(("\u{c3}\u{a9}".to_owned(), western())));
    assert_eq!(other, Ok(("a\u{e9}".to_owned(), western())));
}

/// Covers ENCODING-002 and ENCODING-003 where the system's encoding is UTF-8.
#[test]
fn decode_when_the_system_has_utf8_should_refuse_what_is_not_utf8() {
    for detection in [EncodingDetection::default(), EncodingDetection::new(TextEncoding::Utf8, false)] {
        // Act
        let (valid, other) = (detection.decode(&[0xC3, 0xA9]), detection.decode(&[b'a', ACCENT]));

        // Assert
        assert_eq!(valid.map(|read| read.encoding), Ok(TextEncoding::Utf8), "{detection:?}");
        assert_eq!(other, Err(TextError::InvalidUtf8 { offset: ByteOffset::new(1) }), "{detection:?}");
    }
}

/// Covers ENCODING-004: bytes that stand for nothing, and bytes that writing would change.
#[test]
fn decode_when_the_bytes_cannot_be_read_without_a_loss_should_refuse() {
    // Arrange
    let cases: [(u32, &[u8]); 3] = [(1255, &[b'a', 0xFF]), (932, &[0x82]), (936, &[0x81, 0x30, 0x81, 0x30])];

    for (number, bytes) in cases {
        let system = TextEncoding::of_code_page(number);

        // Act
        let decoded = EncodingDetection::new(system, true).decode(bytes);

        // Assert
        assert_eq!(decoded, Err(TextError::NotInCodePage { encoding: system.name() }));
    }
}

/// Covers ENCODING-005.
#[test]
fn decode_when_there_is_a_zero_byte_should_not_use_a_code_page() {
    for detects_utf8 in [true, false] {
        // Arrange
        let detection = EncodingDetection::new(western(), detects_utf8);

        // Act
        let (picture, text) = (detection.decode(&[0x89, b'P', 0, ACCENT]), detection.decode(&[b'a', 0]));

        // Assert
        assert_eq!(picture, Err(TextError::InvalidUtf8 { offset: ByteOffset::new(0) }));
        assert_eq!(text.map(|read| (read.text, read.encoding)), Ok(("a\0".to_owned(), TextEncoding::Utf8)));
    }
}

#[test]
fn switched_when_called_should_be_the_detection_with_the_other_option() {
    // Act
    let switched = EncodingDetection::new(western(), true).switched();

    // Assert
    assert_eq!(switched, EncodingDetection::new(western(), false));
    assert_eq!(switched.switched(), EncodingDetection::new(western(), true));
}

/// Covers CONVENTION-051: only what is found again when the file is opened anew.
#[test]
fn finds_when_a_file_is_written_should_know_whether_its_encoding_is_found_again() {
    // Arrange
    let signed = [TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian];
    let cases = [
        (EncodingDetection::new(western(), true), [true, true, false]),
        (EncodingDetection::new(western(), false), [false, true, false]),
        (EncodingDetection::new(TextEncoding::Utf8, false), [true, false, false]),
    ];

    for (detection, expected) in cases {
        // Act
        let found = [TextEncoding::Utf8, western(), TextEncoding::of_code_page(1255)].map(|encoding| detection.finds(encoding));

        // Assert
        assert_eq!(found, expected, "{detection:?}");
        assert!(signed.iter().all(|encoding| detection.finds(*encoding)), "{detection:?}");
    }
}

proptest! {
    /// Covers ENCODING-004 and ENCODING-010: whatever a file holds, saving the text that was read gives the same bytes.
    #[test]
    fn decode_when_the_bytes_are_anything_should_give_a_text_that_is_written_as_the_same_bytes(
        bytes in collection::vec(any::<u8>(), 0..40),
        number in sample::select(vec![874_u32, 932, 936, 949, 950, 1250, 1252, 1255, 1258, 65001]),
        detects_utf8 in any::<bool>(),
    ) {
        if let Ok(read) = EncodingDetection::new(TextEncoding::of_code_page(number), detects_utf8).decode(&bytes) {
            prop_assert_eq!(read.encoding.try_encode(&read.text), Ok(bytes));
        }
    }

    /// Covers ENCODING-011: a text is written whole or not at all.
    #[test]
    fn try_encode_when_the_text_is_anything_should_lose_nothing_or_refuse(
        text in any::<String>(),
        number in sample::select(vec![874_u32, 932, 936, 949, 950, 1250, 1252, 1255, 1258]),
    ) {
        let system = TextEncoding::of_code_page(number);
        if let Ok(bytes) = system.try_encode(&text) {
            let looks_like_another_file = bytes.contains(&0) || [&[0xEF, 0xBB, 0xBF][..], &[0xFF, 0xFE], &[0xFE, 0xFF]].iter().any(|mark| bytes.starts_with(mark));
            let read = EncodingDetection::new(system, false).decode(&bytes);
            prop_assert!(looks_like_another_file || read.is_ok_and(|decoded| decoded.text == text));
        }
    }
}

/// Covers ENCODING-021: a file whose format says its encoding is read in that, with the option on and off, and the name's letter case does not matter.
#[test]
fn decode_file_when_the_format_says_the_encoding_should_follow_it() {
    let declared = |label: &str| [format!("<?xml version='1.0' encoding = '{label}'?>").as_bytes(), &[ACCENT]].concat();
    let cyrillic = TextEncoding::of_code_page(1251);
    let cases = [
        ("a.json", vec![0xC3, 0xA9], Ok(TextEncoding::Utf8)),
        ("A.JSON", vec![0xC3, 0xA9], Ok(TextEncoding::Utf8)),
        ("a.json", vec![ACCENT], Ok(western())),
        ("a.json", vec![0, ACCENT], Err(TextError::InvalidUtf8 { offset: ByteOffset::new(1) })),
        ("a.fsproj", vec![0xC3, 0xA9], Ok(TextEncoding::Utf8)),
        ("a.slnx", vec![0xC3, 0xA9], Ok(TextEncoding::Utf8)),
        ("a.xml", vec![0xEF, 0xBB, 0xBF, 0xC3, 0xA9], Ok(TextEncoding::Utf8WithByteOrderMark)),
        ("a.xml", declared("windows-1251"), Ok(cyrillic)),
        ("a.xml", declared("ISO-8859-1"), Ok(western())),
        ("a.unknown", declared("windows-1251"), Ok(cyrillic)),
        ("a.xml", declared("utf-8"), Ok(western())),
        ("a.xml", b"<?xml version='1.0' encoding='utf-16'?>".to_vec(), Ok(TextEncoding::Utf8)),
        ("a.xml", b"<?xml version='1.0' encoding='nonsense'?>".to_vec(), Ok(TextEncoding::Utf8)),
        ("a.xml", b"<?xml encoding='windows-1251".to_vec(), Ok(TextEncoding::Utf8)),
        ("a.xml", b"<?xml encoding=?>".to_vec(), Ok(TextEncoding::Utf8)),
        ("a.txt", vec![ACCENT], Ok(western())),
        ("json", vec![ACCENT], Ok(western())),
    ];
    for (name, bytes, expected) in cases {
        for detects_utf8 in [true, false] {
            // Act
            let decoded = EncodingDetection::new(western(), detects_utf8).decode_file(Path::new(name), &bytes);

            // Assert
            assert_eq!(decoded.map(|read| read.encoding), expected, "{name}, {bytes:?}, detects UTF-8: {detects_utf8}");
        }
    }
}

/// Covers ENCODING-023: a new file gets a signature only when it would be read as something else without one.
#[test]
fn encoding_of_new_file_when_utf8_is_not_detected_should_sign_other_characters() {
    for (detects_utf8, text, expected) in [
        (false, "caf\u{e9}", TextEncoding::Utf8WithByteOrderMark),
        (false, "cafe", TextEncoding::Utf8),
        (false, "", TextEncoding::Utf8),
        (true, "caf\u{e9}", TextEncoding::Utf8),
    ] {
        // Act
        let encoding = EncodingDetection::new(western(), detects_utf8).encoding_of_new_file(text);

        // Assert
        assert_eq!(encoding, expected, "{text:?}, detects UTF-8: {detects_utf8}");
    }
}

proptest! {
    /// Hostile input: whatever stands in a declaration, reading the file ends and keeps its bytes.
    #[test]
    fn decode_file_when_the_declaration_is_any_should_read_what_can_be_written_again(rest in collection::vec(any::<u8>(), 0..60), label in "[ -~]{0,20}") {
        // Arrange
        let bytes = [format!("<?xml encoding='{label}'?>").as_bytes(), &rest].concat();

        // Act
        let decoded = EncodingDetection::new(western(), true).decode_file(Path::new("a.xml"), &bytes);

        // Assert
        if let Ok(read) = decoded {
            prop_assert_eq!(read.encoding.try_encode(&read.text), Ok(bytes));
        }
    }
}
