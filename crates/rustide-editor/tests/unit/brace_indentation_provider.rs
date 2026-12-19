//! Unit tests for [`BraceIndentationProvider`].

use proptest::prelude::*;
use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::{
    BraceIndentationProvider, EditorSettings, IndentationProvider,
    brace_indentation_provider::{LineComments, scan_line},
};

/// Returns whether `text` starts with a `case` label, as a language with sections would say.
fn is_case_label(text: &str) -> bool {
    text.starts_with("case ")
}

#[test]
fn indentation_when_the_block_brace_is_further_back_than_the_reading_bound_should_indent_like_the_line_above() {
    // Arrange
    let text = format!("{{\n{}\n", "        statement();\n".repeat(20_000));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let last_line = LineIndex::new(snapshot.line_count().saturating_sub(1));

    // Act
    let indentation = BraceIndentationProvider::default().indentation(&snapshot, last_line, &EditorSettings::default());

    // Assert
    assert_eq!(indentation, 8, "past the bound, the block rule's 4 gives way to the indentation of the line above");
}

#[test]
fn indentation_when_block_comments_close_and_open_again_on_one_line_should_not_count_their_braces() {
    // Arrange
    let snapshot = TextSnapshot::new("{\n    /* {\n    */ x /* {\n    */\n\n}\n", TextVersion::default());

    // Act
    let indentation = BraceIndentationProvider::default().indentation(&snapshot, LineIndex::new(4), &EditorSettings::default());

    // Assert
    assert_eq!(indentation, 4);
}

#[test]
fn indentation_when_the_line_is_in_a_section_should_be_one_level_deeper_than_its_label() {
    // Arrange
    let provider = BraceIndentationProvider::with_section_labels(is_case_label);
    let settings = EditorSettings::default();
    let cases = [
        ("a line under a label", "{\n    case 1:\n\n}\n", 2, 8),
        ("the label line itself", "{\n    case 1:\n    case 2:\n}\n", 2, 4),
        ("a line closing the block", "{\n    case 1:\n}\n", 2, 0),
        ("a line after a block closed in the section", "{\n    case 1:\n    {\n    }\n\n}\n", 4, 8),
        ("a line in a comment that looks like a label", "{\n    /*\n    case 1:\n    */\n\n}\n", 4, 4),
    ];

    for (case, text, line, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}

#[test]
fn indentation_when_the_line_is_past_the_text_should_read_only_the_text() {
    // Arrange
    let snapshot = TextSnapshot::new("{\n", TextVersion::default());

    // Act
    let indentation = BraceIndentationProvider::default().indentation(&snapshot, LineIndex::new(usize::MAX), &EditorSettings::default());

    // Assert
    assert_eq!(indentation, 4);
}

proptest! {
    #[test]
    fn scan_line_when_the_line_has_no_brace_or_star_should_find_nothing(line in "[^{}*\n]{0,60}") {
        // Arrange
        let mut braces = Vec::new();

        // Act
        let comments = scan_line(&line, &mut braces);

        // Assert
        prop_assert_eq!((comments, braces), (LineComments::default(), vec![]));
    }
}
