//! Unit tests for [`OutputText`].

use std::path::{Path, PathBuf};

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::{FilePlace, OutputEntry, OutputLimits, OutputText};

/// The file the places are in.
const FILE: &str = "/shop/Customer.cs";

/// Tells `output` that `count` lines were inserted at the top of [`FILE`].
fn insert_lines(output: &OutputText, count: usize) {
    let start_of = |line: usize| TextPosition::new(LineIndex::new(line), ByteOffset::new(0));
    output.map_through_edit(Path::new(FILE), start_of(0)..start_of(0), start_of(count));
}

/// Returns the line that `output` finds the code of line 5 of [`FILE`] in.
fn line_now(output: &OutputText) -> u32 {
    output.current_position(&FilePlace { path: PathBuf::from(FILE), line: 5, column: None }).line
}

/// Covers OUTPUT-052 and ERRORLIST-033: the tool read the file when its work began, which is when the output was emptied.
#[test]
fn current_position_when_the_output_was_emptied_should_follow_the_edits_since_then() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    insert_lines(&output, 10);
    output.clear();
    insert_lines(&output, 1);
    output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: None }]);
    insert_lines(&output, 2);

    // Act
    let line = line_now(&output);

    // Assert
    assert_eq!(line, 8);
}

/// Covers OUTPUT-052 and ERRORLIST-033: the edits of a document that was closed without saving are gone.
#[test]
fn forget_edits_when_called_should_put_places_back_to_where_they_were_reported() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    insert_lines(&output, 10);

    // Act
    output.forget_edits(Path::new(FILE));

    // Assert
    assert_eq!(line_now(&output), 5);
}

#[test]
fn clear_when_there_is_text_should_return_it() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    output.append(["one", "two"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));

    // Act
    let cleared = output.clear();

    // Assert
    assert_eq!((cleared.line_count(), output.snapshot().line_count()), (2, 0));
    assert!(format!("{output:?}").contains("line_count: 0"), "unexpected description: {output:?}");
}
