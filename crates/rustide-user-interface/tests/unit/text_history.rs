//! Unit tests for [`TextHistory`].

use super::*;

/// Returns a step that put `inserted` in the place of `removed` at `start`, where that was selected with the caret behind it.
fn step(name: &'static str, start: usize, removed: &str, inserted: &str) -> HistoryStep {
    HistoryStep { name, start, removed: removed.to_owned(), inserted: inserted.to_owned(), anchor: start, head: start + removed.len() }
}

/// Takes a step of `history` in `direction` and returns the bytes that it replaces, what it puts there, and the selection afterwards.
fn take(history: &mut TextHistory, direction: UndoDirection) -> Option<(Range<usize>, String, (usize, usize))> {
    history.take(direction).map(|taken| (taken.replaced, taken.inserted.to_owned(), (taken.anchor, taken.head)))
}

/// Returns how many steps of `history` can be taken back, and made again.
const fn counts(history: &TextHistory) -> (usize, usize) {
    (history.steps(UndoDirection::Undo).len(), history.steps(UndoDirection::Redo).len())
}

/// Covers UNDOREDO-012 and UNDOREDO-030: the newest change is taken back first, with the selection before it, and made again with the caret behind it.
#[test]
fn take_when_there_are_steps_should_go_through_them_and_back() {
    // Arrange
    let mut history = TextHistory::default();
    history.record(step("Typing", 0, "", "ab"));
    history.record(step("Cut", 1, "b", ""));
    let names = history.names(UndoDirection::Undo, 0..9);

    // Act
    let undone = take(&mut history, UndoDirection::Undo);
    let between = counts(&history);
    let redone = take(&mut history, UndoDirection::Redo);
    let nothing = take(&mut history, UndoDirection::Redo);

    // Assert
    assert_eq!(names, ["Cut", "Typing"]);
    assert_eq!(undone, Some((1..1, "b".to_owned(), (1, 2))));
    assert_eq!(redone, Some((1..2, String::new(), (1, 1))));
    assert_eq!((between, nothing, counts(&history)), ((1, 1), None, (2, 0)));
}

/// Covers UNDOREDO-013: a new change ends what could be made again, and emptying ends everything.
#[test]
fn record_when_steps_were_taken_back_should_forget_them() {
    // Arrange
    let mut history = TextHistory::default();
    history.record(step("Typing", 0, "", "a"));
    take(&mut history, UndoDirection::Undo);
    let before = counts(&history);

    // Act
    history.record(step("Paste", 0, "", "b"));
    let after = counts(&history);
    let was_empty = history.is_empty();
    history.clear();

    // Assert
    assert_eq!((before, after), ((0, 1), (1, 0)));
    assert_eq!((was_empty, history.is_empty()), (false, true));
}

/// Covers UNDOREDO-012: what an input method composes stays one step however often it changes, and none when nothing is left of it.
#[test]
fn compose_when_the_last_step_is_composed_anew_should_change_it() {
    // Arrange
    let mut history = TextHistory::default();
    let without_a_step = history.compose(&(0..0), "a");
    history.record(step("Typing", 2, "x", "a"));

    // Act
    let elsewhere = history.compose(&(0..1), "b");
    let anew = history.compose(&(2..3), "bc");
    let inserted = history.steps(UndoDirection::Undo).last().map(|last| last.inserted.clone());
    let back = history.compose(&(2..4), "x");

    // Assert
    assert_eq!((without_a_step, elsewhere, anew, back), (false, false, true, true));
    assert_eq!(inserted.as_deref(), Some("bc"));
    assert!(history.is_empty());
}

/// Covers DEBUGRUN-082: the text can be kept from AI agents, so the forms for debugging do not have it.
#[test]
fn fmt_when_the_steps_have_text_should_leave_it_out() {
    // Arrange
    let mut history = TextHistory::default();
    let secret = step("Typing", 0, "wombat", "wombat");
    history.record(secret.clone());

    // Act
    let shown = [format!("{history:?}"), format!("{secret:?}"), format!("{:?}", history.take(UndoDirection::Undo))];

    // Assert
    assert!(shown.iter().all(|text| !text.contains("wombat")), "{shown:?}");
}
