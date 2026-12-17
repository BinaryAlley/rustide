//! Unit tests for [`LineReader`].

use std::io::{self, BufReader, Read};

use crate::{
    fixtures::FakeBrokenStream,
    line_reader::{Line, LineReader},
};

#[test]
fn next_line_when_lines_end_with_lf_or_crlf_should_return_them_without_their_line_endings() {
    // Arrange
    let mut reader = LineReader::new(&b"first\nsecond\r\n"[..], 16);

    // Act
    let first = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(first, Some(Line::Complete(b"first".to_vec())));
    assert_eq!(reader.next_line().expect("reading a slice cannot fail"), Some(Line::Complete(b"second".to_vec())));
}

#[test]
fn next_line_when_input_has_ended_should_return_none() {
    // Arrange
    let mut reader = LineReader::new(&b""[..], 16);

    // Act
    let line = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(line, None);
}

#[test]
fn next_line_when_last_line_has_no_newline_should_return_it() {
    // Arrange
    let mut reader = LineReader::new(&b"last"[..], 16);

    // Act
    let line = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(line, Some(Line::Complete(b"last".to_vec())));
}

#[test]
fn next_line_when_line_is_exactly_the_maximum_should_return_it() {
    // Arrange
    let mut reader = LineReader::new(&b"abcd\nnext\n"[..], 4);

    // Act
    let line = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(line, Some(Line::Complete(b"abcd".to_vec())));
}

#[test]
fn next_line_when_line_is_longer_than_the_maximum_should_skip_it_and_continue_with_the_next() {
    // Arrange
    let long_line = "x".repeat(100);
    let input = format!("{long_line}\nnext\n");
    // A small buffer makes skipping the rest of the long line take several reads.
    let mut reader = LineReader::new(BufReader::with_capacity(8, input.as_bytes()), 4);

    // Act
    let line = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(line, Some(Line::TooLong));
    assert_eq!(reader.next_line().expect("reading a slice cannot fail"), Some(Line::Complete(b"next".to_vec())));
}

#[test]
fn next_line_when_too_long_line_reaches_the_end_of_input_should_return_too_long_then_none() {
    // Arrange
    let mut reader = LineReader::new(&b"abcdefgh"[..], 4);

    // Act
    let line = reader.next_line().expect("reading a slice cannot fail");

    // Assert
    assert_eq!(line, Some(Line::TooLong));
    assert_eq!(reader.next_line().expect("reading a slice cannot fail"), None);
}

#[test]
fn next_line_when_input_fails_should_return_the_error() {
    // Arrange
    let mut reader = LineReader::new(BufReader::new(FakeBrokenStream), 16);

    // Act
    let result = reader.next_line();

    // Assert
    let error = result.expect_err("a broken input must fail");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn next_line_when_input_fails_while_skipping_a_long_line_should_return_the_error() {
    // Arrange
    let input = (&b"abcdefgh"[..]).chain(FakeBrokenStream);
    let mut reader = LineReader::new(BufReader::with_capacity(4, input), 2);

    // Act
    let result = reader.next_line();

    // Assert
    let error = result.expect_err("a broken input must fail");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}
