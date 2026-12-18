//! Integration tests for [`BraceIndentationProvider`].

use rustide_editor::{BraceIndentationProvider, EditorSettings, Indentation, IndentationProvider};
use rustide_text::{LineIndex, TextSnapshot, TextVersion};

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_line_is_inside_a_block_should_be_one_level_deeper_than_the_line_holding_its_brace() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("an empty line in a method body", "class Sample\n{\n    void Run()\n    {\n\n    }\n}\n", 4, 8),
        ("a member line in a type body", "class Sample\n{\n    void Run()\n    {\n\n    }\n}\n", 2, 4),
        ("a block opened at the end of its header line", "fn run() {\n    if ready {\n\n    }\n}\n", 2, 8),
        ("a brace line indented off the levels", "  {\n\n  }\n", 1, 6),
        ("a brace line indented with a tab", "\t{\n\n}\n", 1, 8),
        ("two blocks opened on one line", "{ {\n\n} }\n", 1, 4),
        ("the last line, after an opened block", "class Sample\n{\n", 2, 4),
        ("a line after a closed inner block", "{\n    {\n    }\n\n}\n", 3, 4),
        ("a line holding text that is not indented", "{\nalpha\n}\n", 1, 4),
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
fn indentation_when_the_line_is_outside_every_block_should_be_the_left_edge() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("the first line", "\n{\n}\n", 0),
        ("a line between two blocks", "{\n}\n\n{\n}\n", 2),
        ("the last line, after every block closed", "{\n}\n", 2),
        ("a line below indented text without braces", "    alpha\n\n", 1),
    ];

    for (case, text, line) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

        // Assert
        assert_eq!(indentation, 0, "case: {case}");
    }
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_the_line_starts_with_a_closing_brace_should_match_the_line_holding_its_opening_brace() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("a method's closing brace", "class Sample\n{\n    void Run()\n    {\n    }\n}\n", 4, 4),
        ("a type's closing brace", "class Sample\n{\n    void Run()\n    {\n    }\n}\n", 5, 0),
        ("a closing brace indented too deep", "{\n        }\n", 1, 0),
        ("a closing brace followed by more text", "  {\n};\n", 1, 2),
        ("the closing brace of a block opened at the end of its header line", "fn run() {\n    if ready {\n        go();\n}\n", 3, 4),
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
fn indentation_when_braces_are_in_comments_strings_or_character_literals_should_not_count_them() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = [
        ("an opening brace in a line comment", "{\n    // {\n\n}\n", 2, 4),
        ("a closing brace in a line comment", "{\n    // }\n\n}\n", 2, 4),
        ("an opening brace in a block comment", "{\n    /* { */\n\n}\n", 2, 4),
        ("an opening brace in a block comment over several lines", "/*\n{\n*/\n\n", 3, 0),
        ("a closing brace starting a line inside a block comment", "{\n    /*\n}\n    */\n}\n", 2, 4),
        ("an opening brace in a string", "{\n    s = \"{\";\n\n}\n", 2, 4),
        ("a closing brace in a string", "{\n    s = \"}\";\n\n}\n", 2, 4),
        ("an opening brace after an escaped quote in a string", "{\n    s = \"\\\"{\";\n\n}\n", 2, 4),
        ("an opening brace in a character literal", "{\n    c = '{';\n\n}\n", 2, 4),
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
fn indentation_when_the_settings_change_should_count_in_the_indent_size_and_the_tab_size() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let cases = [
        ("an indent size of 2", EditorSettings { indent_size: 2, ..EditorSettings::default() }, "{\n\n}\n", 2),
        ("a tab size of 8 under a tab-indented brace", EditorSettings { tab_size: 8, ..EditorSettings::default() }, "\t{\n\n\t}\n", 12),
        ("a file indented with tabs", EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() }, "{\n\n}\n", 4),
    ];

    for (case, settings, text, expected) in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let indentation = provider.indentation(&snapshot, LineIndex::new(1), &settings);

        // Assert
        assert_eq!(indentation, expected, "case: {case}");
    }
}
