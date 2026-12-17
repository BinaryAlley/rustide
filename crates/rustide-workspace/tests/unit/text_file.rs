//! Unit tests for [`TextFile`].

use std::fs;

use rustide_text::{ByteOffset, LineEnding, TextEncoding, TextError};

use crate::{TextFile, TextFileError};

#[test]
fn read_when_the_file_is_text_should_keep_its_encoding_and_line_ending() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Program.cs");
    fs::write(&path, [0xEF, 0xBB, 0xBF, b'a', b'\r', b'\n', b'b']).expect("the file can be written");

    // Act
    let file = TextFile::read(&path);

    // Assert
    assert_eq!(
        file,
        Ok(TextFile { text: "a\r\nb".to_owned(), encoding: TextEncoding::Utf8WithByteOrderMark, line_ending: Some(LineEnding::CarriageReturnLineFeed) })
    );
}

#[test]
fn read_when_the_file_is_missing_or_not_text_should_say_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let binary = folder.path().join("image.bin");
    fs::write(&binary, [0x89, b'P', b'N', b'G', 0xFF]).expect("the file can be written");
    let missing = folder.path().join("missing.cs");

    // Act
    let not_text = TextFile::read(&binary);
    let unreadable = TextFile::read(&missing);

    // Assert
    assert_eq!(not_text, Err(TextFileError::NotText { path: binary, source: TextError::InvalidUtf8 { offset: ByteOffset::new(0) } }));
    assert!(matches!(unreadable, Err(TextFileError::Unreadable { .. })), "{unreadable:?}");
}

#[test]
fn write_when_read_back_should_give_the_same_text_in_the_same_encoding() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    fs::write(&path, "old").expect("the file can be written");

    // Act
    let written = TextFile::write(&path, "new\n\u{e9}", TextEncoding::Utf16LittleEndian);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(TextFile::read(&path).map(|file| (file.text, file.encoding)), Ok(("new\n\u{e9}".to_owned(), TextEncoding::Utf16LittleEndian)));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "no temporary file is left behind");
}

#[test]
fn write_when_the_folder_is_missing_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("missing").join("file.txt");

    // Act
    let written = TextFile::write(&path, "text", TextEncoding::Utf8);

    // Assert
    assert!(matches!(written, Err(TextFileError::Unwritable { .. })), "{written:?}");
}
