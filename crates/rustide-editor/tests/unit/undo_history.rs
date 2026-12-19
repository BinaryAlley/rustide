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

/// The number of an action stays the same however often it is undone and redone, and no other action gets it.
#[test]
fn step_ids_when_actions_are_undone_and_redone_should_stay_those_of_the_actions() {
    // Arrange
    let mut history = UndoHistory::default();
    for offset in 0..3 {
        history.record(typed(offset), EditKind::Other);
    }
    let made = history.undo_ids(0..3);

    // Act
    let _undone = history.take_undos(2);

    // Assert
    assert_eq!((history.undo_ids(0..9), history.redo_ids(0..9)), (vec![made[2]], vec![made[1], made[0]]));
    assert_eq!((history.newest(), history.redo_ids(1..2), history.redo_ids(2..9)), (Some(made[2]), vec![made[0]], vec![]));
    history.record(typed(1), EditKind::Other);
    assert!(history.newest().is_some_and(|newest| !made.contains(&newest)));
}

/// The text of a file without the change was never saved, but the text with it was.
#[test]
fn record_undone_when_the_text_was_saved_should_be_saved_again_after_redo() {
    for was_saved in [true, false] {
        // Arrange
        let mut history = UndoHistory::default();
        if !was_saved {
            history.record(typed(0), EditKind::Other);
            history.mark_saved();
            let _undone = history.take_undo();
        }

        // Act
        let step = history.record_undone(typed(0), "Replace");
        let is_modified_before = history.is_modified();
        let redone = history.take_redo();

        // Assert
        assert_eq!((is_modified_before, redone.is_some(), history.is_modified()), (true, true, !was_saved), "was saved: {was_saved}");
        assert_eq!((history.newest(), history.undo_names(0..1)), (Some(step), vec!["Replace"]), "was saved: {was_saved}");
    }
}
