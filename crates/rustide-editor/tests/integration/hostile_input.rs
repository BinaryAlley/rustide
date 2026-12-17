//! Hostile-input tests for `rustide-editor`: texts and positions that no well-behaved caller produces.

use rustide_editor::{BraceStructureProvider, DisplayMap, DisplayRow, EditorModel, EditorSettings, Movement, Selection, SelectionMode, StructureProvider};
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextSnapshot, TextVersion};

#[test]
fn regions_when_braces_nest_very_deeply_should_find_every_pair() {
    // Arrange
    let depth = 5_000;
    let text = format!("{}{}", "{\n".repeat(depth), "}\n".repeat(depth));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());

    // Act
    let regions = BraceStructureProvider.regions(&snapshot);

    // Assert
    assert_eq!(regions.len(), depth);
}

#[test]
fn regions_when_text_is_unterminated_or_unbalanced_should_not_fail() {
    // Arrange
    let cases = ["/* {\n\n", "\"{\n\n}", "'", "@\"", "}}}}{{{{\n", "\u{0}{\u{0}\n}\u{feff}", "'\\", "/", "//"];

    for text in cases {
        // Act
        let regions = BraceStructureProvider.regions(&TextSnapshot::new(text, TextVersion::default()));

        // Assert
        assert!(regions.len() <= 1, "text: {text:?} gave {regions:?}");
    }
}

#[test]
fn display_map_when_ranges_lie_past_the_end_or_are_inverted_should_stay_consistent() {
    // Arrange
    let hidden =
        [LineIndex::new(usize::MAX)..=LineIndex::new(usize::MAX), LineIndex::new(5)..=LineIndex::new(2), LineIndex::new(1)..=LineIndex::new(usize::MAX)];

    // Act
    let display = DisplayMap::new(4, hidden);

    // Assert
    assert_eq!(display.row_count(), 1);
    assert_eq!(display.line_of_row(DisplayRow::new(usize::MAX)), LineIndex::new(0));
    assert_eq!(display.row_of_line(LineIndex::new(usize::MAX)), DisplayRow::new(0));
}

#[test]
fn editor_model_when_selections_and_pages_are_out_of_range_should_stay_inside_the_text() {
    // Arrange
    let mut editor = EditorModel::new("a\nb\u{1f600}", LineEnding::LineFeed, EditorSettings { tab_size: 0, indent_size: 0, ..EditorSettings::default() });

    // Act
    editor.set_selection(Selection::new(ByteOffset::new(usize::MAX), ByteOffset::new(5)));
    let clamped = editor.selection();
    editor.move_caret(Movement::PageDown(usize::MAX), SelectionMode::Move);
    editor.move_caret(Movement::PageUp(usize::MAX), SelectionMode::Extend);
    let indented = editor.indent();

    // Assert
    assert_eq!(clamped, Selection::new(ByteOffset::new(7), ByteOffset::new(3)));
    assert_eq!(indented, Ok(()));
    assert!(editor.snapshot().is_character_boundary(editor.selection().head));
}

#[test]
fn editor_model_when_a_line_is_one_megabyte_long_should_edit_at_its_end() {
    // Arrange
    let text = "x".repeat(1_000_000);
    let mut editor = EditorModel::new(&text, LineEnding::LineFeed, EditorSettings::default());
    editor.move_caret(Movement::DocumentEnd, SelectionMode::Move);

    // Act
    let typed = editor.insert_text("y");
    editor.move_caret(Movement::WordLeft, SelectionMode::Move);

    // Assert
    assert_eq!(typed, Ok(()));
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(0)));
    assert_eq!(editor.caret_character_column(), 0);
}
