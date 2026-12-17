//! Unit tests for reading bounded lines from a connection.

use std::io::{BufReader, Cursor, Read as _};

use crate::{
    AutomationError,
    automation_listener::{MAXIMUM_LINE_LENGTH, read_bounded_line},
};

#[test]
fn read_bounded_line_when_lines_are_short_should_read_them_then_report_the_end() {
    // Arrange
    let mut reader = BufReader::new(Cursor::new("first\nsecond"));
    let mut first = String::new();
    let mut second = String::new();
    let mut end = String::new();

    // Act
    let results = [read_bounded_line(&mut reader, &mut first), read_bounded_line(&mut reader, &mut second), read_bounded_line(&mut reader, &mut end)];

    // Assert
    assert_eq!(results, [Ok(true), Ok(true), Ok(false)]);
    assert_eq!((first.as_str(), second.as_str(), end.as_str()), ("first\n", "second", ""));
}

#[test]
fn read_bounded_line_when_a_line_is_too_long_should_fail() {
    // Arrange
    let long_line = Cursor::new(vec![b'a'; MAXIMUM_LINE_LENGTH]).chain(Cursor::new(b"a\n".to_vec()));
    let mut reader = BufReader::new(long_line);
    let mut line = String::new();

    // Act
    let result = read_bounded_line(&mut reader, &mut line);

    // Assert
    assert!(matches!(result, Err(AutomationError::InvalidMessage { .. })));
}

#[test]
fn read_bounded_line_when_bytes_are_not_text_should_fail() {
    // Arrange
    let mut reader = BufReader::new(Cursor::new(vec![0xFF, 0xFE, b'\n']));
    let mut line = String::new();

    // Act
    let result = read_bounded_line(&mut reader, &mut line);

    // Assert
    assert!(matches!(result, Err(AutomationError::Disconnected { .. })));
}
