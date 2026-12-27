//! Integration tests for what copied text is colored by (EDITOR-145).

use std::{borrow::Cow, ops::Range};

use rustide_editor::{ColoredCopy, EditorModel, EditorSettings, RectangleEditing, Selection};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

/// Returns a model of `text` whose bytes `keywords` are a keyword.
fn model(text: &str, keywords: Range<usize>) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let span = ClassifiedSpan { range: ByteOffset::new(keywords.start)..ByteOffset::new(keywords.end), classification: Classification::KEYWORD };
    let update = ClassificationUpdate { range: ByteOffset::default()..ByteOffset::new(text.len()), spans: vec![span] };
    model.apply_classification_update(update, model.version());
    model
}

/// Returns the lines of `copy`, with brackets around what is a keyword.
fn marked(copy: &ColoredCopy) -> Vec<String> {
    let mark = |(text, classification): (Cow<'_, str>, Option<Classification>)| {
        if classification == Some(Classification::KEYWORD) { format!("[{text}]") } else { text.into_owned() }
    };
    copy.lines().into_iter().map(|line| line.into_iter().map(mark).collect()).collect()
}

/// Covers EDITOR-145: a selection gives its own part of each line, a keyword only as far as it is selected, and nothing outside it.
#[test]
fn colored_copy_when_text_is_selected_should_give_the_selected_part_of_each_line() {
    for (selected, expected) in
        [(0..9, vec!["ab [key] cd"]), (4..11, vec!["[ey] cd", "e"]), (0..5, vec!["ab [ke]"]), (7..9, vec!["cd"]), (9..12, vec!["", "ef"])]
    {
        // Arrange
        let mut editor = model("ab key cd\nef", 3..6);
        editor.set_selection(Selection::new(ByteOffset::new(selected.start), ByteOffset::new(selected.end)));

        // Act
        let lines = marked(&editor.colored_copy(false));

        // Assert

        assert_eq!(lines, expected, "{selected:?}");
    }
}

/// Covers EDITOR-145: whole lines end with a line break, and what was asked for before a cut still has the text after it.
#[test]
fn colored_copy_when_the_line_is_cut_afterwards_should_still_have_the_whole_line() {
    // Arrange
    let mut editor = model("ab\nkey cd", 3..6);
    editor.set_selection(Selection::caret(ByteOffset::new(5)));

    // Act
    let copy = editor.colored_copy(true);
    let cut = editor.cut_lines().map(|copied| copied.text);

    // Assert
    assert_eq!(cut.as_deref().ok(), Some("key cd\n"));
    assert_eq!(marked(&copy), ["[key] cd", ""]);
}

/// Covers EDITOR-145 and EDITOR-144: each row of a box is a line, also one without text.
#[test]
fn colored_copy_when_a_box_is_selected_should_give_a_line_for_each_row() {
    // Arrange
    let mut editor = model("key\n\nabc", 0..3);
    editor.set_rectangle_editing(RectangleEditing::Box);
    editor.select_column_rectangle((LineIndex::new(0), 1), (LineIndex::new(2), 3));

    // Act
    let copy = editor.colored_copy(false);

    // Assert
    assert_eq!(marked(&copy).join("\n"), "[ey]\n\nbc");
    assert_eq!(editor.copy().text, "ey\n\nbc");
}
