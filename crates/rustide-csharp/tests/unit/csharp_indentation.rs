//! Unit tests for [`CSharpIndentationProvider`].

use rustide_editor::{EditorSettings, IndentationProvider};
use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::csharp_indentation::CSharpIndentationProvider;

/// A method of our own whose `switch` has two sections, each with an empty line: line 8 under `case 1:` and line 12
/// under `default:`, both at 12 columns deep labels, and an empty line 5 in the `switch` body before any label.
const SWITCH_SAMPLE: &str = "class Shelf\n{\n    void Fill(int kind)\n    {\n        switch (kind)\n\n        {\n            case 1:\n\n                Run();\n\n            default:\n\n                break;\n        }\n\n    }\n}\n";

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_line_is_inside_a_switch_section_should_be_one_level_deeper_than_its_label() {
    // Arrange
    let provider = CSharpIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("an empty line right under a case label", SWITCH_SAMPLE, 8, 16),
        ("an empty line after a statement of the section", SWITCH_SAMPLE, 10, 16),
        ("an empty line right under the default label", SWITCH_SAMPLE, 12, 16),
        ("a statement line of the section", SWITCH_SAMPLE, 9, 16),
        ("a line under a label followed by a statement on its own line", "switch (kind)\n{\n    case 1: Run();\n\n}\n", 3, 8),
        ("a line under a pattern label with a condition", "switch (kind)\n{\n    case int count when count > 0:\n\n}\n", 3, 8),
        ("a label indented off the levels", "switch (kind)\n{\n  case 1:\n\n}\n", 3, 6),
    ];

    for (case, text, line, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_line_is_in_a_switch_body_outside_every_section_or_closes_it_should_follow_the_brace_rule() {
    // Arrange
    let provider = CSharpIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("an empty line in the switch body before any label", "switch (kind)\n{\n\n    case 1:\n        break;\n}\n", 2, 4),
        ("the switch body's closing brace", SWITCH_SAMPLE, 14, 8),
        ("an empty line after the switch closed", SWITCH_SAMPLE, 15, 8),
        ("an empty line between the switch header and its brace", SWITCH_SAMPLE, 5, 8),
    ];

    for (case, text, line, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_line_is_inside_a_braced_block_should_be_one_level_deeper_than_the_line_holding_its_brace() {
    // Arrange
    let provider = CSharpIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("a member line in a type body", "class Shelf\n{\n\n}\n", 2, 4),
        ("an empty line in a method body", "class Shelf\n{\n    void Fill()\n    {\n\n    }\n}\n", 4, 8),
        ("an empty line in a block of a case section", "switch (kind)\n{\n    case 1:\n    {\n\n    }\n}\n", 4, 8),
        ("a line outside every block", "using System;\n\nclass Shelf\n{\n}\n", 1, 0),
        ("a type's closing brace", "class Shelf\n{\n    void Fill()\n    {\n    }\n}\n", 5, 0),
    ];

    for (case, text, line, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_a_label_or_a_brace_is_only_written_in_a_comment_a_string_or_an_expression_should_not_count_it() {
    // Arrange
    let provider = CSharpIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("a case label in a line comment", "{\n    // case 1:\n\n}\n", 2, 4),
        ("a case label in a string", "{\n    s = \"case 1:\";\n\n}\n", 2, 4),
        ("a default expression", "{\n    x = default(int);\n\n}\n", 2, 4),
        ("a goto case statement", "switch (kind)\n{\n    case 1:\n        goto case 2;\n\n}\n", 4, 8),
        ("an opening brace in a block comment", "{\n    /* { */\n\n}\n", 2, 4),
        ("a closing brace in a character literal", "{\n    c = '}';\n\n}\n", 2, 4),
    ];

    for (case, text, line, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_indent_size_is_two_should_count_a_section_level_as_two_columns() {
    // Arrange
    let provider = CSharpIndentationProvider::default();
    let settings = EditorSettings { indent_size: 2, ..EditorSettings::default() };
    let snapshot = TextSnapshot::new("switch (kind)\n{\n  case 1:\n\n}\n", TextVersion::default());

    // Act
    let indentation = provider.indentation(&snapshot, LineIndex::new(3), &settings);

    // Assert
    assert_eq!(indentation, 4);
}
