//! Unit tests for [`LogRows`].

use rustide_user_interface::ListRows as _;
use rustide_workspace::{OutputEntry, OutputLimits, OutputText};

use crate::log_rows::LogRows;

/// Adds `line` to `output`.
fn write(output: &OutputText, line: &str) {
    output.append([OutputEntry { text: line.to_owned(), project_number: None, message: None }]);
}

/// Covers COVERAGE-050: the rows are the lines of the output, and the widest is known also when others follow.
#[test]
fn followed_by_when_lines_were_added_should_have_them_and_know_the_widest() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    write(&output, "a short line");
    write(&output, "a line that is much longer");
    let first = LogRows::default().followed_by(output.snapshot());
    write(&output, "the last one");

    // Act
    let second = first.followed_by(output.snapshot());

    // Assert
    assert_eq!((first.row_count(), first.widest_row()), (2, Some(1)));
    assert_eq!((second.row_count(), second.widest_row(), second.text(2)), (3, Some(1), Some("the last one")));
    assert_eq!(second.key_at(2).and_then(|key| second.position(key)), Some(2));
}

/// Covers COVERAGE-050: an output that was emptied begins anew.
#[test]
fn followed_by_when_the_output_was_emptied_should_forget_the_old_lines() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    write(&output, "a line that is much longer");
    let before = LogRows::default().followed_by(output.snapshot());
    drop(output.clear());
    write(&output, "new");

    // Act
    let after = before.followed_by(output.snapshot());

    // Assert
    assert_eq!((after.row_count(), after.widest_row(), after.text(0)), (1, Some(0), Some("new")));
}
