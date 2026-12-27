//! Unit tests for [`ReadyText`].

use rustide_editor::Indentation;
use rustide_text::{LineEnding, TextEncoding};
use rustide_workspace::TextFile;

use crate::ReadyText;

#[test]
fn from_when_given_a_file_should_have_its_text_and_how_it_is_written() {
    // Arrange
    let file = TextFile { text: "one\r\n\ttwo\r\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: Some(LineEnding::CarriageReturnLineFeed) };

    // Act
    let ready = ReadyText::from(file);

    // Assert
    assert_eq!(ready.snapshot.to_text(), "one\r\n\ttwo\r\n");
    assert_eq!((ready.indentation, ready.encoding), (Some(Indentation::Tabs), TextEncoding::Utf8));
    assert_eq!((ready.line_ending, ready.first_line_ending), (Some(LineEnding::CarriageReturnLineFeed), Some(LineEnding::CarriageReturnLineFeed)));
}

#[test]
fn from_when_the_file_is_empty_should_tell_no_indentation() {
    // Arrange
    let file = TextFile { text: String::new(), encoding: TextEncoding::Utf8, line_ending: None };

    // Act
    let ready = ReadyText::from(file);

    // Assert
    assert!(ready.snapshot.is_empty());
    assert_eq!((ready.indentation, ready.line_ending), (None, None));
}
