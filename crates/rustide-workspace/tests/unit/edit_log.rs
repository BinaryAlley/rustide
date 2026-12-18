//! Unit tests for [`EditLog`].

use std::{ops::Range, path::Path};

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::{SourcePosition, document_edit::DocumentEdit, edit_log::EditLog};

/// Returns the edit that inserts `count` lines before the line `line`, counted from 0.
fn lines_inserted(line: usize, count: usize) -> DocumentEdit {
    DocumentEdit { replaced: start_of(line)..start_of(line), new_end: start_of(line + count) }
}

/// Returns the start of the line `line`, counted from 0.
fn start_of(line: usize) -> TextPosition {
    TextPosition::new(LineIndex::new(line), ByteOffset::new(0))
}

#[test]
fn map_when_given_the_number_of_an_edit_should_follow_it_and_later_ones_of_the_document_only() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 10)]);
    let first_number = log.next_number();
    log.record(path, &[lines_inserted(0, 1), lines_inserted(0, 2)]);
    log.record(Path::new("/shop/Other.cs"), &[lines_inserted(0, 100)]);

    // Act
    let mapped = log.map(path, SourcePosition { line: 5, column: None }, first_number);

    // Assert
    assert_eq!(mapped, SourcePosition { line: 8, column: None });
}

#[test]
fn map_when_the_replaced_text_ends_before_it_starts_should_leave_the_position() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let position = SourcePosition { line: 5, column: Some(0) };
    let mut log = EditLog::default();
    let backwards = Range { start: start_of(9), end: start_of(1) };
    log.record(path, &[DocumentEdit { replaced: backwards, new_end: start_of(3) }]);

    // Act
    let mapped = log.map(path, position, 0);

    // Assert
    assert_eq!(mapped, position);
}

#[test]
fn forget_when_called_should_drop_the_edits_of_that_document() {
    // Arrange
    let [path, other] = ["/shop/Customer.cs", "/shop/Other.cs"].map(Path::new);
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 1)]);
    log.record(other, &[lines_inserted(0, 1)]);

    // Act
    log.forget(path);

    // Assert
    let lines = [path, other].map(|known| log.map(known, SourcePosition { line: 5, column: None }, 0).line);
    assert_eq!(lines, [5, 6]);
}

#[test]
fn forget_before_when_called_should_drop_earlier_edits_only() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 10)]);
    let first_number = log.next_number();
    log.record(path, &[lines_inserted(0, 1)]);

    // Act
    log.forget_before(first_number);

    // Assert
    assert_eq!(log.map(path, SourcePosition { line: 5, column: None }, 0).line, 6);
}
