//! Unit tests for the indentation helpers of [`crate::IndentationProvider`].

use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::{EditorSettings, indentation_provider::block_indentation};

#[test]
fn block_indentation_when_the_line_with_text_is_further_back_than_the_reading_bound_should_be_the_left_edge() {
    // Arrange
    let text = format!("    alpha\n{}", "\n".repeat(300_000));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let last_line = LineIndex::new(snapshot.line_count().saturating_sub(1));

    // Act
    let indentation = block_indentation(&snapshot, last_line, &EditorSettings::default());

    // Assert
    assert_eq!(indentation, 0);
}

#[test]
fn block_indentation_when_lines_above_hold_only_white_space_should_skip_them() {
    // Arrange
    let snapshot = TextSnapshot::new("\talpha\n  \n\t\n\n", TextVersion::default());

    // Act
    let indentation = block_indentation(&snapshot, LineIndex::new(3), &EditorSettings::default());

    // Assert
    assert_eq!(indentation, 4);
}
