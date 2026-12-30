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

/// Something that changes a history.
type HistoryChange = fn(&mut TextHistory);

/// Returns how many steps of `history` can be taken back, and made again.
const fn counts(history: &TextHistory) -> (usize, usize) {
    (history.steps(UndoDirection::Undo).len(), history.steps(UndoDirection::Redo).len())
}

/// Takes the last step of `history` back and makes it again.
fn undo_and_redo(history: &mut TextHistory) {
    drop((take(history, UndoDirection::Undo), take(history, UndoDirection::Redo)));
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

/// Covers UNDOREDO-012 with EDITOR-069: characters typed one after the other are one step, which is taken back and made again as a whole, with what the first
/// one replaced.
#[test]
fn record_typing_when_characters_follow_each_other_should_make_one_step() {
    // Arrange
    let mut history = TextHistory::default();

    // Act
    for typed in [step("Typing", 1, "old", "a"), step("Typing", 2, "", "ü"), step("Typing", 4, "", " "), step("Typing", 5, "", "b")] {
        history.record_typing(typed);
    }
    let made = counts(&history);
    let undone = take(&mut history, UndoDirection::Undo);
    let redone = take(&mut history, UndoDirection::Redo);

    // Assert
    assert_eq!(made, (1, 0));
    assert_eq!(undone, Some((1..6, "old".to_owned(), (1, 4))));
    assert_eq!(redone, Some((1..4, "aü b".to_owned(), (6, 6))));
}

/// Covers UNDOREDO-012 with EDITOR-069: a run of typing ends when the caret moves, when something else is a step, and with Undo and Redo. A character
/// elsewhere, one that replaces something, several at once and a line break join nothing, and nothing joins the last two.
#[test]
fn record_typing_when_the_run_has_ended_should_start_a_step_of_its_own() {
    let cases: [(&str, HistoryChange, HistoryStep); 9] = [
        ("the caret was moved", TextHistory::end_typing, step("Typing", 1, "", "b")),
        ("something was pasted", |history| history.record(step("Paste", 1, "", "p")), step("Typing", 2, "", "b")),
        ("it was undone and made again", undo_and_redo, step("Typing", 1, "", "b")),
        ("something was composed", |history| assert!(history.compose(&(0..1), "k")), step("Typing", 1, "", "b")),
        ("several characters came at once", |history| history.record_typing(step("Typing", 1, "", "xy")), step("Typing", 3, "", "b")),
        ("a line break was typed", |history| history.record_typing(step("Typing", 1, "", "\n")), step("Typing", 2, "", "b")),
        ("it goes elsewhere", |_| (), step("Typing", 0, "", "b")),
        ("it replaces something", |_| (), step("Typing", 1, "z", "b")),
        ("it is several characters", |_| (), step("Typing", 1, "", "bc")),
    ];
    for (case, end, typed) in cases {
        // Arrange
        let mut history = TextHistory::default();
        history.record_typing(step("Typing", 0, "", "a"));
        end(&mut history);
        let before = counts(&history).0;

        // Act
        history.record_typing(typed.clone());

        // Assert
        assert_eq!(counts(&history), (before + 1, 0), "{case}");
        assert!(history.steps(UndoDirection::Undo).last() == Some(&typed), "{case}");
    }
}

/// Covers UNDOREDO-013: typing after an undo forgets what was taken back.
#[test]
fn record_typing_when_steps_were_taken_back_should_forget_them() {
    // Arrange
    let mut history = TextHistory::default();
    history.record_typing(step("Typing", 0, "", "a"));
    take(&mut history, UndoDirection::Undo);

    // Act
    history.record_typing(step("Typing", 0, "", "b"));

    // Assert
    assert_eq!(counts(&history), (1, 0));
}

/// Covers UNDOREDO-028: the version tells that the steps have changed, also when typing goes on in the last one and there are as many as before.
#[test]
fn version_when_the_steps_change_should_differ_each_time() {
    // Arrange
    let mut history = TextHistory::default();
    let mut versions = vec![history.version()];
    let changes: [HistoryChange; 6] = [
        |changed| changed.record_typing(step("Typing", 0, "", "a")),
        |changed| changed.record_typing(step("Typing", 1, "", "b")),
        |changed| changed.record(step("Paste", 2, "", "c")),
        |changed| assert!(changed.compose(&(2..3), "d")),
        |changed| assert!(changed.take(UndoDirection::Undo).is_some()),
        TextHistory::clear,
    ];

    // Act
    for change in changes {
        change(&mut history);
        versions.push(history.version());
    }
    history.end_typing();

    // Assert
    assert!(versions.windows(2).all(|pair| pair[0] != pair[1]), "{versions:?}");
    assert_eq!(versions.last(), Some(&history.version()), "moving the caret changes no step");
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
