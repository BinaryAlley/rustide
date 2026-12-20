//! Integration tests for [`EditorModel::put_loaded_text`]: the text of the disk in an open document (specs/shell/changes-outside.md).

use rustide_editor::{EditorError, EditorModel, EditorSettings, Selection, StepId};
use rustide_text::{ByteOffset, LineComparison, LineEnding, TextSnapshot, TextVersion, edits_between};

/// What the steps of these tests are called.
const LOAD: &str = "Load from Disk";

/// Returns a document with the text `text`.
fn document(text: &str) -> EditorModel {
    EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default())
}

/// Puts `text` into `editor` as that of the disk.
///
/// # Errors
///
/// Returns why the document does not take it.
fn load(editor: &mut EditorModel, text: &str) -> Result<Option<StepId>, EditorError> {
    let before = editor.text_to_change();
    let after = TextSnapshot::new(text, TextVersion::default());
    let edits = edits_between(before.snapshot(), &after, &LineComparison::new(before.snapshot(), &after));
    editor.put_loaded_text(before.change(edits)?, LineEnding::LineFeed, LOAD)
}

/// Returns the text of `editor`, whether it counts as changed, and how many steps can be undone.
fn seen(editor: &EditorModel) -> (String, bool, usize) {
    (editor.snapshot().to_text(), editor.is_modified(), editor.undo_step_names(0..usize::MAX).len())
}

/// Covers OUTSIDE-013 and OUTSIDE-014: the loaded text counts as saved, Undo brings back what was there as an unsaved change, and Redo the loaded text.
#[test]
fn put_loaded_text_when_the_text_differs_should_be_one_step_and_count_as_saved() {
    // Arrange
    let mut editor = document("a\nb\nc");

    // Act
    let step = load(&mut editor, "a\nx\nc");

    // Assert
    assert!(matches!(step, Ok(Some(_))), "{step:?}");
    assert_eq!((seen(&editor), editor.undo_step_names(0..9)), (("a\nx\nc".to_owned(), false, 1), vec![LOAD]));
    assert!(matches!(editor.undo_steps(1), Ok(true)));
    assert_eq!(seen(&editor), ("a\nb\nc".to_owned(), true, 0));
    assert!(matches!(editor.redo_steps(1), Ok(true)));
    assert_eq!(seen(&editor), ("a\nx\nc".to_owned(), false, 1));
}

/// Covers OUTSIDE-013: loads in a row are one step, however often the carets moved between them, and an edit between two keeps them apart.
#[test]
fn put_loaded_text_when_the_step_before_loaded_too_should_join_it() {
    // Arrange
    let mut editor = document("one\ntwo\nthree");

    // Act
    for (number, text) in ["one\n2\nthree", "1\n2\nthree", "0\n1\n2\nthree\nfour"].into_iter().enumerate() {
        load(&mut editor, text).expect("the change fits");
        editor.set_selection(Selection::caret(ByteOffset::new(number)));
    }

    // Assert
    assert_eq!(seen(&editor), ("0\n1\n2\nthree\nfour".to_owned(), false, 1));
    editor.insert_text("!").expect("the text can be edited");
    load(&mut editor, "other").expect("the change fits");
    assert_eq!((editor.undo_step_names(0..9).len(), editor.is_modified()), (3, false));
    assert!(matches!(editor.undo_steps(3), Ok(true)));
    assert_eq!(editor.snapshot().to_text(), "one\ntwo\nthree");
    assert!(matches!(editor.redo_steps(3), Ok(true)));
    assert_eq!(editor.snapshot().to_text(), "other");
}

/// Covers OUTSIDE-025: equal texts make no step, but the document counts as saved.
#[test]
fn put_loaded_text_when_the_text_is_the_same_should_only_count_as_saved() {
    // Arrange
    let mut editor = document("a");
    editor.insert_text("b").expect("the text can be edited");

    // Act
    let step = load(&mut editor, "ba");

    // Assert
    assert!(matches!(step, Ok(None)), "{step:?}");
    assert_eq!(seen(&editor), ("ba".to_owned(), false, 1));
}

/// Covers OUTSIDE-011 and OUTSIDE-012: carets stay at their text, lines added above push them down, and inside replaced text they keep line and column.
#[test]
fn put_loaded_text_when_there_is_a_caret_should_keep_it_where_the_user_looks() {
    let cases = [
        ("on unchanged text", "a\nb\nc", 4, "x\ny\na\nb\nc", 8),
        ("where lines are added above", "a\nb", 2, "a\nnew\nb", 6),
        ("at the end of the file", "a\nb", 3, "a\nb\nc", 3),
        ("behind a last line break", "a\n", 2, "a\nb\n", 2),
        ("inside replaced text", "first\nsecond\nlast", 9, "first\n123456\nlast", 9),
        ("inside replaced text that gets shorter", "first\nsecond\nlast", 11, "first\n12\nlast", 8),
        ("at the end of a line whose break changes", "a\nb", 1, "a\r\nb", 1),
    ];
    for (case, before, caret, after, expected) in cases {
        // Arrange
        let mut editor = document(before);
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        load(&mut editor, after).expect("the change fits");

        // Assert
        assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(expected)), "{case}");
    }
}

/// Covers OUTSIDE-026: what was worked out for an older text is never put over an edit.
#[test]
fn put_loaded_text_when_the_text_was_edited_since_should_change_nothing() {
    // Arrange
    let mut editor = document("a");
    let change = editor.text_to_change().change(Vec::new()).expect("there is nothing that cannot fit");
    editor.insert_text("b").expect("the text can be edited");

    // Act
    let step = editor.put_loaded_text(change, LineEnding::CarriageReturnLineFeed, LOAD);

    // Assert
    assert!(matches!(step, Err(EditorError::ChangeOutdated)), "{step:?}");
    assert_eq!((seen(&editor), editor.line_ending()), (("ba".to_owned(), true, 1), LineEnding::LineFeed));
}
