//! Unit tests for [`CopyContent`].

use std::time::{Duration, SystemTime};

use proptest::{collection::vec, prelude::*};

use crate::{
    copy_content::{CURRENT_FORMAT, CopyContent, LONGEST_HEADER, PREFIX_LENGTH, bytes_of, bytes_with},
    fixtures::CopiedDocumentFixture,
};

/// Reads `bytes` as the file of a copy.
fn read(bytes: &[u8]) -> CopyContent {
    CopyContent::read(bytes, bytes.len() as u64).expect("reading from memory never fails")
}

/// Returns a time that a copy can hold.
fn moment() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_123)
}

#[test]
fn read_when_nothing_is_damaged_should_return_what_was_written() {
    for document in CopiedDocumentFixture::default().create_many(20) {
        // Arrange
        let bytes = bytes_of(&document, "caf\u{e9}\r\n\0", moment());

        // Act
        let content = read(&bytes);

        // Assert
        let CopyContent::Whole { header, text } = content else { panic!("unexpected content: {content:?}") };
        assert_eq!((header.document, header.written_at, text.as_str()), (document, moment(), "caf\u{e9}\r\n\0"));
    }
}

/// Covers RECOVER-030: right checksums alone do not make a copy good.
#[test]
fn read_when_the_checksums_are_right_but_the_rest_is_made_up_should_be_damaged() {
    // Arrange
    let nested = [vec![b'['; 1_000], vec![b']'; 1_000]].concat();
    let good = br#"{"encoding":"UTF-8","name":"a.cs","writtenAt":1}"#;
    let cases: [(&str, &[u8], &[u8]); 11] = [
        ("an empty header", b"", b""),
        ("no object", b"[]", b""),
        ("no JSON", b"{\"name\":", b""),
        ("deep nesting", &nested, b""),
        ("no name", br#"{"encoding":"UTF-8","writtenAt":1}"#, b""),
        ("a name that is no text", br#"{"encoding":"UTF-8","name":5,"writtenAt":1}"#, b""),
        ("an unknown encoding", br#"{"encoding":"UTF-9","name":"a.cs","writtenAt":1}"#, b""),
        ("a path that is not full", br#"{"encoding":"UTF-8","name":"a.cs","path":"a.cs","writtenAt":1}"#, b""),
        ("a time that is none", br#"{"encoding":"UTF-8","name":"a.cs","writtenAt":-1}"#, b""),
        ("a base without a length", br#"{"base":{"checksum":1},"encoding":"UTF-8","name":"a.cs","writtenAt":1}"#, b""),
        ("a text that is none", good, b"\xff\xfe"),
    ];

    for (case, header, text) in cases {
        // Act
        let content = read(&bytes_with(CURRENT_FORMAT, header, text));

        // Assert
        assert!(matches!(content, CopyContent::Damaged { .. }), "{case}: {content:?}");
    }
    assert!(matches!(read(&bytes_with(CURRENT_FORMAT, good, b"text")), CopyContent::Whole { .. }));
}

/// The last one of two values with one name counts, as everywhere in Rustide's own files.
#[test]
fn read_when_a_name_is_given_twice_should_take_the_last_value() {
    // Arrange
    let header = br#"{"encoding":"UTF-8","name":"first.cs","name":"last.cs","writtenAt":1}"#;

    // Act
    let content = read(&bytes_with(CURRENT_FORMAT, header, b""));

    // Assert
    assert!(matches!(&content, CopyContent::Whole { header: known, .. } if known.document.name == "last.cs"), "{content:?}");
}

/// Covers RECOVER-031.
#[test]
fn read_when_a_newer_rustide_wrote_the_copy_should_say_so_and_not_call_it_damaged() {
    // Act
    let content = read(&bytes_with(CURRENT_FORMAT + 1, b"whatever comes", b"text"));

    // Assert
    assert!(matches!(content, CopyContent::Newer), "{content:?}");
}

/// Covers RECOVER-030: when only the text is damaged, the name is known all the same.
#[test]
fn read_when_only_the_text_is_damaged_should_still_name_the_document() {
    // Arrange
    let document = CopiedDocumentFixture::default().create();
    let whole = bytes_of(&document, "some text", moment());
    let mut zeros_at_the_end = whole.clone();
    let text_start = whole.len() - "some text".len();
    zeros_at_the_end[text_start..].fill(0);
    let longer = [whole.as_slice(), b"more"].concat();

    for (case, bytes) in [("zeros", zeros_at_the_end.as_slice()), ("cut off", &whole[..text_start + 2]), ("longer", &longer)] {
        // Act
        let content = read(bytes);

        // Assert
        let CopyContent::Damaged { header, .. } = content else { panic!("{case}: {content:?}") };
        assert_eq!(header.map(|known| known.document), Some(document.clone()), "{case}");
    }
}

/// Lengths that no file has must not make Rustide take the memory for them.
#[test]
fn read_when_a_length_is_made_up_should_be_damaged_without_reading_that_much() {
    // Arrange
    let whole = bytes_of(&CopiedDocumentFixture::default().create(), "text", moment());
    let with = |start: usize, value: &[u8]| {
        let mut bytes = whole.clone();
        bytes[start..start + value.len()].copy_from_slice(value);
        bytes
    };
    let cases = [
        ("header", with(20, &u32::MAX.to_le_bytes())),
        ("header over the limit", with(20, &(LONGEST_HEADER + 1).to_le_bytes())),
        ("text", with(24, &u64::MAX.to_le_bytes())),
    ];

    for (case, bytes) in cases {
        // Act
        let content = read(&bytes);

        // Assert
        assert!(matches!(content, CopyContent::Damaged { header: None, .. }), "{case}: {content:?}");
    }
}

/// A file that says itself that it is as large as a drive is not read.
#[test]
fn read_when_the_file_is_huge_should_be_damaged() {
    // Arrange
    let whole = bytes_of(&CopiedDocumentFixture::default().create(), "text", moment());

    // Act
    let content = CopyContent::read(whole.as_slice(), u64::MAX).expect("reading from memory never fails");

    // Assert
    assert!(matches!(content, CopyContent::Damaged { .. }), "{content:?}");
}

proptest! {
    /// Covers RECOVER-030.
    #[test]
    fn read_when_any_byte_is_different_should_never_be_whole(text in "\\PC{0,64}", place in 0..=usize::MAX, change in 1..=u8::MAX) {
        // Arrange
        let mut bytes = bytes_of(&CopiedDocumentFixture::default().create(), &text, moment());
        let index = place % bytes.len();
        bytes[index] ^= change;

        // Act
        let content = read(&bytes);

        // Assert
        prop_assert!(!matches!(content, CopyContent::Whole { .. }), "byte {}: {:?}", index, content);
    }

    /// Covers RECOVER-030.
    #[test]
    fn read_when_the_end_is_missing_or_zeros_should_never_be_whole(text in "[a-z]{1,64}", place in 0..=usize::MAX) {
        // Arrange
        let bytes = bytes_of(&CopiedDocumentFixture::default().create(), &text, moment());
        let length = place % bytes.len();
        let mut zeros = bytes.clone();
        zeros[length..].fill(0);

        // Act
        let contents = [read(&bytes[..length]), read(&zeros)];

        // Assert
        for content in contents {
            prop_assert!(!matches!(content, CopyContent::Whole { .. }), "length {}: {:?}", length, content);
        }
    }

    #[test]
    fn read_when_the_bytes_are_anything_should_never_be_whole(bytes in vec(any::<u8>(), 0..=4 * PREFIX_LENGTH)) {
        // Act
        let content = read(&bytes);

        // Assert
        prop_assert!(!matches!(content, CopyContent::Whole { .. }), "{:?}", content);
    }
}
