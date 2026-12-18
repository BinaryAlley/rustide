//! Integration tests for [`IndentationProvider`].

use std::sync::Arc;

use rustide_editor::{BraceIndentationProvider, EditorModel, EditorSettings, Indentation, IndentationProvider, Movement, Selection, SelectionMode};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

/// A type with a method whose body holds one empty line, line 4, inside the block opened on line 3.
const METHOD_WITH_EMPTY_BODY_LINE: &str = "class Sample\n{\n    void Run()\n    {\n\n    }\n}\n";

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_an_empty_line_is_inside_a_block_should_stand_at_the_indentation_the_provider_gives() {
    // Arrange
    let mut editor = EditorModel::new(METHOD_WITH_EMPTY_BODY_LINE, LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let empty_line_start = editor.snapshot().line_start(LineIndex::new(4)).expect("the text has a fifth line");

    // Act
    editor.set_selection(Selection::caret(empty_line_start));

    // Assert
    assert_eq!(editor.selection(), Selection::caret(empty_line_start));
    assert_eq!(editor.selections().primary_virtual_space().head, 8);
    assert_eq!(editor.caret_character_column(), 8);
    assert_eq!(editor.snapshot().to_text(), METHOD_WITH_EMPTY_BODY_LINE);
    assert!(!editor.is_modified());
    assert!(!editor.can_undo());
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn move_caret_when_moving_down_onto_an_empty_line_inside_a_block_should_stand_at_the_indentation_the_provider_gives() {
    // Arrange
    let mut editor = EditorModel::new(METHOD_WITH_EMPTY_BODY_LINE, LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let snapshot = editor.snapshot();
    let brace_line_end = snapshot.line_end(LineIndex::new(3)).expect("the text has a fourth line");
    let empty_line_start = snapshot.line_start(LineIndex::new(4)).expect("the text has a fifth line");
    editor.set_selection(Selection::caret(brace_line_end));

    // Act
    editor.move_caret(Movement::Down, SelectionMode::Move);

    // Assert
    assert_eq!(editor.selection(), Selection::caret(empty_line_start));
    assert_eq!(editor.selections().primary_virtual_space().head, 8);
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn move_caret_when_moving_up_onto_an_empty_line_inside_a_block_should_stand_at_the_indentation_the_provider_gives() {
    // Arrange
    let mut editor = EditorModel::new(METHOD_WITH_EMPTY_BODY_LINE, LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let snapshot = editor.snapshot();
    let closing_line_end = snapshot.line_end(LineIndex::new(5)).expect("the text has a sixth line");
    let empty_line_start = snapshot.line_start(LineIndex::new(4)).expect("the text has a fifth line");
    editor.set_selection(Selection::caret(closing_line_end));

    // Act
    editor.move_caret(Movement::Up, SelectionMode::Move);

    // Assert
    assert_eq!(editor.selection(), Selection::caret(empty_line_start));
    assert_eq!(editor.selections().primary_virtual_space().head, 8);
}

/// Covers EDITOR-066, EDITOR-129 and EDITOR-130.
#[test]
fn insert_newline_when_the_caret_ends_a_line_opening_a_block_should_leave_the_new_line_empty_with_the_caret_one_level_deeper() {
    // Arrange
    let text = "class Sample\n{\n    void Run()\n    {";
    let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let text_end = editor.snapshot().length();
    editor.set_selection(Selection::caret(text_end));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), format!("{text}\n"));
    assert_eq!(editor.caret_line(), LineIndex::new(4));
    assert_eq!(editor.selections().primary_virtual_space().head, 8);
}

/// Covers EDITOR-129, EDITOR-130 and EDITOR-131.
#[test]
fn insert_text_when_typing_at_the_indentation_in_a_file_indented_with_tabs_should_fill_it_with_tabs_as_one_undo_step() {
    // Arrange
    let text = "class Sample\n{\n\tvoid Run()\n\t{\n\n\t}\n}\n";
    let settings = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let mut editor = EditorModel::new(text, LineEnding::LineFeed, settings);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let empty_line_start = editor.snapshot().line_start(LineIndex::new(4)).expect("the text has a fifth line");
    editor.set_selection(Selection::caret(empty_line_start));

    // Act
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "class Sample\n{\n\tvoid Run()\n\t{\n\t\tx\n\t}\n}\n");
    assert_eq!(editor.selections().primary_virtual_space().head, 0);
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(editor.snapshot().to_text(), text, "one undo takes back the filling and the typed text together");
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_the_provider_puts_the_line_at_the_left_edge_should_leave_the_caret_at_the_line_start() {
    // Arrange
    let mut editor = EditorModel::new("    alpha\n\nbeta", LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    let empty_line_start = editor.snapshot().line_start(LineIndex::new(1)).expect("the text has a second line");

    // Act
    editor.set_selection(Selection::caret(empty_line_start));

    // Assert
    assert_eq!(editor.selection(), Selection::caret(empty_line_start));
    assert_eq!(editor.selections().primary_virtual_space().head, 0);
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_the_provider_was_removed_should_stand_at_the_indentation_of_the_nearest_line_above_with_text() {
    // Arrange
    let mut editor = EditorModel::new(METHOD_WITH_EMPTY_BODY_LINE, LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_indentation_provider(None);
    let empty_line_start = editor.snapshot().line_start(LineIndex::new(4)).expect("the text has a fifth line");

    // Act
    editor.set_selection(Selection::caret(empty_line_start));

    // Assert
    assert_eq!(editor.selection(), Selection::caret(empty_line_start));
    assert_eq!(editor.selections().primary_virtual_space().head, 4);
}

/// Covers EDITOR-066 and EDITOR-129.
#[test]
fn insert_newline_when_text_follows_the_caret_should_move_it_to_the_indentation_the_provider_gives() {
    // Arrange
    let mut editor = EditorModel::new("{a();\n}", LineEnding::LineFeed, EditorSettings::default());
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(1)));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "{\n    a();\n}");
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(6)));
    assert_eq!(editor.selections().primary_virtual_space().head, 0);
}
