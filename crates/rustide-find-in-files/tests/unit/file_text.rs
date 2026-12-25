//! Unit tests for [`FileText`].

use std::fs;

use rustide_text::{EncodingDetection, TextEncoding};
use tempfile::TempDir;

use crate::file_text::FileText;

/// Covers FINDFILES-012 and FINDFILES-018, on both sides of the part that is read first.
#[test]
fn read_when_called_should_tell_texts_from_binary_files_and_unread_ones() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let filler = "x".repeat(8 * 1024 - 1);
    let cases = [
        ("an empty file", Vec::new(), Some("")),
        ("a character over the end of the first part", format!("{filler}\u{e9}").into_bytes(), Some("x\u{e9}")),
        ("a zero in a text", b"a\0b".to_vec(), Some("a\0b")),
        ("a zero far behind what is wrong", [b"\xFF".as_slice(), filler.as_bytes(), b"more\0"].concat(), None),
        ("a zero at the beginning", b"\0\xFF".to_vec(), None),
    ];

    for (case, bytes, expected) in cases {
        let path = folder.path().join("file");
        fs::write(&path, bytes).expect("the file can be written");

        // Act
        let read = FileText::read(&path, EncodingDetection::default());

        // Assert
        match expected {
            Some(end) => assert!(matches!(&read, FileText::Text(text) if text.ends_with(end)), "{case}"),
            None => assert_eq!(read, FileText::Binary, "{case}"),
        }
    }
    assert!(matches!(FileText::read(folder.path(), EncodingDetection::default()), FileText::Unread(_)), "a folder is no text");
    assert!(matches!(FileText::read(&folder.path().join("gone"), EncodingDetection::default()), FileText::Unread(_)), "a file that is gone is no text");
}

/// Covers ENCODING-020 and ENCODING-021: a search finds in a JSON file what a document has, whatever the encoding of the system is.
#[test]
fn read_when_the_format_says_the_encoding_should_read_the_file_as_a_document_does() {
    let detection = EncodingDetection::new(TextEncoding::of_code_page(1252), false);
    for (name, expected) in [("notes.json", "\u{e9}"), ("notes.txt", "\u{c3}\u{a9}")] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join(name);
        fs::write(&path, b"\xC3\xA9").expect("the file can be written");

        // Act
        let read = FileText::read(&path, detection);

        // Assert
        assert_eq!(read, FileText::Text(expected.to_owned()), "{name}");
    }
}
