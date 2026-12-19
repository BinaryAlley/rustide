//! Unit tests for [`ClassificationToUpdate`](crate::ClassificationToUpdate), which has to leave what [`EditorModel::apply_classification_update`] leaves.

use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

use crate::{EditorModel, EditorSettings};

/// Returns a document of three lines.
fn document() -> EditorModel {
    EditorModel::new("int a;\nint b;\nint c;", LineEnding::LineFeed, EditorSettings::default())
}

/// Returns an update that is about the whole text of `editor` and gives the first word of each line a color.
fn update_of(editor: &EditorModel) -> ClassificationUpdate {
    let spans =
        [0, 7, 14].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: Classification::new("keyword") });
    ClassificationUpdate { range: ByteOffset::new(0)..editor.snapshot().length(), spans: spans.to_vec() }
}

/// Returns where the colors of each line begin and end.
fn colors_of(editor: &EditorModel) -> Vec<Vec<(usize, usize)>> {
    let lines = (0..editor.snapshot().line_count()).map(LineIndex::new);
    lines.map(|line| editor.colored_spans_on_line(line).iter().map(|span| (span.range.start.get(), span.range.end.get())).collect()).collect()
}

#[test]
fn update_when_the_text_was_edited_since_the_classification_should_leave_what_updating_at_once_does() {
    for is_edited in [false, true] {
        // Arrange
        let mut editor = document();
        let (update, version) = (update_of(&editor), editor.version());
        if is_edited {
            editor.insert_text("// new\n").expect("the edit applies");
        }
        let mut at_once = editor.clone();
        at_once.apply_classification_update(update.clone(), version);

        // Act
        let updated = editor.classification_to_update().update(&update, version);
        let before = editor.put_classification(updated);

        // Assert
        assert!(before.is_some());
        assert_eq!(colors_of(&editor), colors_of(&at_once), "edited: {is_edited}");
        assert_eq!(colors_of(&editor).concat(), [(0, 3); 3], "edited: {is_edited}");
    }
}

#[test]
fn put_classification_when_the_text_was_edited_since_it_was_taken_should_take_nothing() {
    // Arrange
    let mut editor = document();
    let updated = editor.classification_to_update().update(&update_of(&editor), editor.version());
    editor.insert_text("x").expect("the edit applies");

    // Act
    let before = editor.put_classification(updated);

    // Assert
    assert!(before.is_none());
    assert_eq!(colors_of(&editor), vec![Vec::new(); 3]);
}

#[test]
fn update_when_the_version_is_unknown_should_change_no_colors() {
    // Arrange
    let mut editor = document();
    let mut newer = document();
    newer.insert_text("x").expect("the edit applies");

    // Act
    let updated = editor.classification_to_update().update(&update_of(&editor), newer.version());

    // Assert
    assert!(editor.put_classification(updated).is_some());
    assert_eq!(colors_of(&editor), vec![Vec::new(); 3]);
}
