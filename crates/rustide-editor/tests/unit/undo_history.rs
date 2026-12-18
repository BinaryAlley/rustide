//! Unit tests for [`UndoHistory`].

use rustide_text::{ByteOffset, TextEdit};

use crate::{
    Selection, Selections,
    undo_history::{EditKind, UndoHistory, UndoStep},
};

/// Returns a step inserting one character at `offset`.
fn typed(offset: usize) -> UndoStep {
    let at = ByteOffset::new(offset);
    let next = ByteOffset::new(offset + 1);
    UndoStep {
        edits: vec![TextEdit::insert(at, "x")],
        inverse: vec![TextEdit::delete(at..next)],
        before: Selections::new(Selection::caret(at)),
        after: Selections::new(Selection::caret(next)),
    }
}

#[test]
fn record_when_typing_follows_typing_should_join_one_entry_until_merging_breaks() {
    // Arrange
    let mut history = UndoHistory::default();

    // Act
    history.record(typed(0), EditKind::Typing);
    history.record(typed(1), EditKind::Typing);
    history.break_merging();
    history.record(typed(2), EditKind::Typing);
    let newest = history.take_undo();
    let older = history.take_undo();

    // Assert
    assert_eq!(newest.map(|entry| entry.steps.len()), Some(1));
    assert_eq!(
        older.map(|entry| (entry.steps.len(), entry.before, entry.after)),
        Some((2, Selections::new(Selection::caret(ByteOffset::new(0))), Selections::new(Selection::caret(ByteOffset::new(2)))))
    );
    assert!(!history.can_undo() && history.can_redo());
}

#[test]
fn is_modified_when_undone_back_to_the_saved_state_should_be_false() {
    // Arrange
    let mut history = UndoHistory::default();
    history.record(typed(0), EditKind::Other);
    history.mark_saved();

    // Act
    history.record(typed(1), EditKind::Typing);
    let modified_after_typing = history.is_modified();
    let _undone = history.take_undo();
    let modified_after_undo = history.is_modified();
    let _undone_again = history.take_undo();

    // Assert
    assert!(modified_after_typing);
    assert!(!modified_after_undo);
    assert!(history.is_modified(), "undoing past the save changes the text again");
    assert!(history.take_redo().is_some());
}

#[test]
fn record_when_something_was_undone_should_drop_the_redo_list() {
    // Arrange
    let mut history = UndoHistory::default();
    history.record(typed(0), EditKind::Other);
    let _undone = history.take_undo();

    // Act
    history.record(typed(0), EditKind::Other);

    // Assert
    assert!(!history.can_redo());
    assert!(history.take_redo().is_none());
}

#[test]
fn record_when_a_continuation_follows_another_action_should_join_its_entry() {
    // Arrange
    let mut history = UndoHistory::default();
    history.record(typed(0), EditKind::Other);

    // Act
    history.record(typed(1), EditKind::Continuation);
    let entry = history.take_undo();

    // Assert
    assert_eq!(entry.map(|joined| joined.steps.len()), Some(2));
    assert!(!history.can_undo());
}
