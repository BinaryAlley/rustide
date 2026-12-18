//! Integration tests for [`rustide_editor_view::LanguageSupport`]'s indentation provider, bracket pairs and opening brace
//! style, driven through the editor's commands as automation drives them (AGENTS.md rule 62).

use std::{path::Path, sync::Arc};

use rustide_editor::{BraceIndentationProvider, BracketPair, IndentationProvider, OpeningBraceStyle};
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A C# file of our own whose method body holds one empty line, line 5 (counted from 1), starting at byte 36.
const EMPTY_BODY_LINE_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n\n    }\n}\n";

/// Where the empty line of [`EMPTY_BODY_LINE_SAMPLE`] starts.
const EMPTY_BODY_LINE_START: usize = 36;

/// The pairs C# registers (EDITOR-124's introduction).
const CSHARP_PAIRS: &[BracketPair] = &[
    BracketPair { open: '(', close: ')' },
    BracketPair { open: '[', close: ']' },
    BracketPair { open: '{', close: '}' },
    BracketPair { open: '"', close: '"' },
    BracketPair { open: '\'', close: '\'' },
];

/// Returns how many columns past its line's end each caret stands, as automation reports it.
fn columns_past_line_end(fixture: &EditorFixture) -> Vec<u64> {
    let state = fixture.state();
    state
        .get("selections")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |all| all.iter().filter_map(|each| each.get("headColumnsPastLineEnd").and_then(Value::as_u64)).collect())
}

/// Returns whether `path` is a C# file, as the tests' own registrations decide it.
fn is_csharp_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns whether `path` is a plain text file.
fn is_text_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "txt")
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_an_empty_line_is_inside_a_block_of_a_brace_file_should_stand_at_its_indentation_without_editing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", EMPTY_BODY_LINE_SAMPLE).expect("the file opens");

    // Act
    fixture.run("editor.set-selection", &[("anchor", &EMPTY_BODY_LINE_START.to_string())]);

    // Assert
    let state = fixture.state();
    assert_eq!(fixture.selection(), (36, 36));
    assert_eq!(columns_past_line_end(&fixture), [8], "EDITOR-130: the built-in brace registration indents a method body two levels deep");
    assert_eq!(state.get("caret"), Some(&json!({ "line": 5, "character": 9 })), "EDITOR-132: Ch shows the column the caret stands in");
    assert_eq!(fixture.text(), EMPTY_BODY_LINE_SAMPLE);
    assert_eq!(state.get("isModified"), Some(&Value::Bool(false)));
}

/// Covers EDITOR-130.
#[test]
fn caret_down_when_moving_onto_an_empty_line_inside_a_block_should_stand_at_its_indentation() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", EMPTY_BODY_LINE_SAMPLE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "35")]);

    // Act
    fixture.run("editor.caret-down", &[]);

    // Assert
    assert_eq!((fixture.selection(), columns_past_line_end(&fixture)), ((36, 36), vec![8]));
}

/// Covers EDITOR-131.
#[test]
fn insert_text_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_fill_it_and_undo_as_one_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", EMPTY_BODY_LINE_SAMPLE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", &EMPTY_BODY_LINE_START.to_string())]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    let typed = fixture.text();
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(typed, "class Shelf\n{\n    void Fill()\n    {\n        x\n    }\n}\n");
    assert_eq!(fixture.text(), EMPTY_BODY_LINE_SAMPLE, "one undo takes back the filling and the typed text together");
}

/// Covers EDITOR-066 and EDITOR-130.
#[test]
fn new_line_when_the_caret_ends_a_line_opening_a_block_should_leave_the_new_line_empty_with_the_caret_one_level_deeper() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", "class Shelf\n{\n    void Fill()\n    {\n    }\n}\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "35")]);

    // Act
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!(fixture.text(), EMPTY_BODY_LINE_SAMPLE);
    assert_eq!((fixture.selection(), columns_past_line_end(&fixture)), ((36, 36), vec![8]));
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_a_registration_gives_plain_text_files_an_indentation_provider_should_use_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    fixture.register_editing(is_text_file, Some(provider), None);
    fixture.open("notes.txt", "{\n\n}\n").expect("the file opens");

    // Act
    fixture.run("editor.set-selection", &[("anchor", "2")]);

    // Assert
    assert_eq!(columns_past_line_end(&fixture), [4]);
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_no_language_serves_the_file_should_stand_at_the_indentation_of_the_nearest_line_above_with_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "    {\n\n\n}\n").expect("the file opens");

    // Act
    fixture.run("editor.set-selection", &[("anchor", "7")]);

    // Assert
    assert_eq!(columns_past_line_end(&fixture), [4], "Block indenting: like the line above that holds text, not one level deeper");
}

/// Covers EDITOR-129.
#[test]
fn set_selection_when_a_later_registration_gives_no_indentation_provider_should_keep_the_earlier_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", EMPTY_BODY_LINE_SAMPLE).expect("the file opens");

    // Act
    fixture.run("editor.set-selection", &[("anchor", &EMPTY_BODY_LINE_START.to_string())]);

    // Assert
    assert_eq!(columns_past_line_end(&fixture), [8]);
}

/// Covers EDITOR-124 and EDITOR-125.
#[test]
fn insert_text_when_the_language_registers_pairs_should_insert_the_closer_and_step_over_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", "Fill;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "4")]);

    // Act
    fixture.run("editor.insert-text", &[("text", "(")]);
    let paired = (fixture.text(), fixture.selection());
    fixture.run("editor.insert-text", &[("text", ")")]);

    // Assert
    assert_eq!(paired, ("Fill();\n".to_owned(), (5, 5)), "EDITOR-124");
    assert_eq!((fixture.text(), fixture.selection()), ("Fill();\n".to_owned(), (6, 6)), "EDITOR-125");
}

/// Covers EDITOR-124 and EDITOR-128.
#[test]
fn insert_text_when_text_is_selected_should_wrap_it_in_the_pair_keep_it_selected_and_undo_in_one_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", "Fill(count);\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "5"), ("head", "10")]);

    // Act
    fixture.run("editor.insert-text", &[("text", "\"")]);
    let wrapped = (fixture.text(), fixture.selection());
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(wrapped, ("Fill(\"count\");\n".to_owned(), (6, 11)), "EDITOR-124");
    assert_eq!((fixture.text(), fixture.selection()), ("Fill(count);\n".to_owned(), (5, 10)), "EDITOR-128: one undo step");
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_the_caret_is_inside_an_empty_inserted_pair_should_delete_both_characters() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", "Fill;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "4")]);
    fixture.run("editor.insert-text", &[("text", "[")]);

    // Act
    fixture.run("editor.delete-backward", &[]);

    // Assert
    assert_eq!((fixture.text(), fixture.selection()), ("Fill;\n".to_owned(), (4, 4)));
}

/// Covers EDITOR-127.
#[test]
fn new_line_when_the_caret_is_between_braces_should_open_the_block() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", "class Shelf\n{}\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "13")]);

    // Act
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!(fixture.text(), "class Shelf\n{\n\n}\n");
    assert_eq!((fixture.selection(), columns_past_line_end(&fixture)), ((14, 14), vec![4]));
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_caret_is_inside_a_classified_string_or_comment_should_insert_only_the_typed_character() {
    // Arrange
    let cases = [
        ("a string", "s = \"x, y\";\n", "\"x, y\"", Classification::STRING, 7, "s = \"x,( y\";\n"),
        ("a comment", "// x, y\n", "// x, y", Classification::COMMENT, 5, "// x,( y\n"),
    ];

    for (case, text, classified, classification, caret, expected) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let classifier = Arc::new(FakeClassifier::default());
        classifier.classify_word(classified, classification);
        fixture.classify_csharp_with(&classifier);
        fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
        fixture.open("Shelf.cs", text).expect("the file opens");
        fixture.wait_for_classifications();
        fixture.run("editor.set-selection", &[("anchor", &caret.to_string())]);

        // Act
        fixture.run("editor.insert-text", &[("text", "(")]);

        // Assert
        assert_eq!(fixture.text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-124 and EDITOR-127.
#[test]
fn insert_text_and_new_line_when_only_the_built_in_brace_registration_serves_the_file_should_pair_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", "class Shelf\n\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12")]);

    // Act
    fixture.run("editor.insert-text", &[("text", "{")]);
    let typed = fixture.text();
    fixture.run("editor.insert-text", &[("text", "}")]);
    fixture.run("editor.caret-left", &[]);
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!(typed, "class Shelf\n{\n", "EDITOR-124: the built-in registration registers no pairs");
    assert_eq!(fixture.text(), "class Shelf\n{\n}\n", "EDITOR-127: without a `{{ }}` pair, Enter between braces is a plain Enter");
}

/// A C# file of our own whose method body holds `if (true) {}` at column 8.
const BRACES_AFTER_STATEMENT_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true) {}\n    }\n}\n";

/// Where the caret stands between the braces of [`BRACES_AFTER_STATEMENT_SAMPLE`].
const BETWEEN_BRACES_AFTER_STATEMENT: usize = 55;

/// [`BRACES_AFTER_STATEMENT_SAMPLE`] after Enter between its braces in the own-line style (EDITOR-127).
const OPENED_OWN_LINE_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true)\n        {\n\n        }\n    }\n}\n";

/// Where the empty line of [`OPENED_OWN_LINE_SAMPLE`] starts.
const OPENED_OWN_LINE_EMPTY_LINE_START: u64 = 64;

/// Covers EDITOR-127.
#[test]
fn new_line_when_the_language_registers_the_own_line_style_should_put_both_braces_on_lines_of_their_own() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing_in_brace_style(is_csharp_file, None, Some(CSHARP_PAIRS), Some(OpeningBraceStyle::OwnLine));
    fixture.open("Shelf.cs", BRACES_AFTER_STATEMENT_SAMPLE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", &BETWEEN_BRACES_AFTER_STATEMENT.to_string())]);

    // Act
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!(fixture.text(), OPENED_OWN_LINE_SAMPLE);
    assert_eq!((fixture.selection(), columns_past_line_end(&fixture)), ((OPENED_OWN_LINE_EMPTY_LINE_START, OPENED_OWN_LINE_EMPTY_LINE_START), vec![12]));
}

/// Covers EDITOR-124, EDITOR-127 and EDITOR-128.
#[test]
fn undo_when_a_statement_and_its_brace_were_typed_and_the_block_opened_in_the_own_line_style_should_take_four_steps_back_to_the_typed_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing_in_brace_style(is_csharp_file, None, Some(CSHARP_PAIRS), Some(OpeningBraceStyle::OwnLine));
    fixture.open("Shelf.cs", EMPTY_BODY_LINE_SAMPLE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", &EMPTY_BODY_LINE_START.to_string())]);
    for character in "if (true) {".chars() {
        fixture.run("editor.insert-text", &[("text", &character.to_string())]);
    }
    fixture.run("editor.new-line", &[]);
    let opened = fixture.text();

    // Act
    let texts: Vec<String> = (0..4)
        .map(|_| {
            fixture.run("edit.undo", &[]);
            fixture.text()
        })
        .collect();

    // Assert
    assert_eq!(opened, "class Shelf\n{\n    void Fill()\n    {\n        if (true)\n        {\n\n        }\n    }\n}\n");
    let expected = [
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n        }\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {}\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) \n    }\n}\n",
    ];
    assert_eq!(texts, expected, "the brace layout, the line break, the closer, then the opening brace");
}

/// Covers EDITOR-127.
#[test]
fn new_line_when_the_language_registers_no_brace_style_should_leave_the_brace_after_the_statement() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing(is_csharp_file, None, Some(CSHARP_PAIRS));
    fixture.open("Shelf.cs", "if (ready) {}\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12")]);

    // Act
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!((fixture.text(), fixture.selection()), ("if (ready) {\n\n}\n".to_owned(), (13, 13)));
}

/// Covers EDITOR-127.
#[test]
fn new_line_when_a_later_registration_gives_no_brace_style_should_keep_the_earlier_registrations_style() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_editing_in_brace_style(is_csharp_file, None, Some(CSHARP_PAIRS), Some(OpeningBraceStyle::OwnLine));
    fixture.register_editing(is_csharp_file, None, None);
    fixture.open("Shelf.cs", "x {}\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "3")]);

    // Act
    fixture.run("editor.new-line", &[]);

    // Assert
    assert_eq!(fixture.text(), "x\n{\n\n}\n");
}
