//! Integration tests for the states `shell.undo-steps` and `shell.redo-steps`, read in parts (UNDOREDO-063, specs/shell/reading-long-state.md).

use rustide_user_interface::{StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::undo_shell::{FIELD_TEXT, Place, UNDO, UNDO_STEPS, UndoShell, names_in, texts};

/// The state of the steps that can be undone.
const UNDO_STATE: &str = "shell.undo-steps";

/// The state of the steps that can be redone.
const REDO_STATE: &str = "shell.redo-steps";

/// Returns the part of the state `id` that begins at step `start` and holds up to `count` steps; the usual start or count when left out.
fn part(shell: &UndoShell, id: &str, start: Option<usize>, count: Option<usize>) -> Value {
    shell.context.read(|app| StateRegistry::read_part(app, id, StatePart::new(start, count))).unwrap_or_default()
}

/// Returns the fields of the list of steps `state` that do not depend on whether the list is open.
fn summary(state: &Value) -> Value {
    json!({ "history": state.get("history"), "stepCount": state.get("stepCount"), "firstStep": state.get("firstStep"), "steps": state.get("steps") })
}

/// Covers UNDOREDO-060 and UNDOREDO-063: both states are registered with the shell's commands, as long states.
#[test]
fn register_shell_commands_when_called_should_register_the_steps_as_long_states() {
    // Act
    let shell = UndoShell::new().expect("the shell can be set up");

    // Assert
    let long = [UNDO_STATE, REDO_STATE].map(|id| shell.context.read(|app| StateRegistry::is_long(app, id)));
    assert_eq!(long, [true, true]);
}

/// Covers UNDOREDO-020 and UNDOREDO-063: a document's steps, most recent first, and the undone ones in the order in which they would be redone.
#[test]
fn read_part_when_a_document_is_in_use_should_list_its_steps_in_order_with_its_path() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("states.txt");
    shell.edit(&document, &["Typing", "Delete", "Delete", "Paste", "New Line"]);
    shell.run(UNDO_STEPS, &[("count", "2")]);

    // Act
    let (undo, redo) = (part(&shell, UNDO_STATE, None, None), part(&shell, REDO_STATE, None, None));

    // Assert
    let history = json!({ "kind": "document", "path": document });
    let steps = |names: &[&str]| names.iter().map(|name| json!({ "name": name })).collect::<Vec<Value>>();
    let expected_undo = json!({ "history": history, "stepCount": 3, "firstStep": 0, "steps": steps(&["Delete", "Delete", "Typing"]) });
    let expected_redo = json!({ "history": history, "stepCount": 2, "firstStep": 0, "steps": steps(&["Paste", "New Line"]) });
    assert_eq!((summary(&undo), summary(&redo)), (expected_undo, expected_redo));
}

/// Covers UNDOREDO-010 and UNDOREDO-063: the states say what the history belongs to: nothing, a document or a text field.
#[test]
fn read_part_when_the_history_in_use_changes_should_say_what_it_belongs_to() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let nothing = part(&shell, UNDO_STATE, None, None);
    let document = shell.open("belongs.txt");
    let in_document = part(&shell, REDO_STATE, None, None);
    shell.focus(&mut window, Place::Field);
    window.simulate_input("x");
    let in_field = part(&shell, UNDO_STATE, None, None);
    shell.run(UNDO, &[]);
    let redo_in_field = part(&shell, REDO_STATE, None, None);

    // Assert
    let step = json!([{ "name": "Typing" }]);
    let field = json!({ "kind": "textField" });
    assert_eq!(summary(&nothing), json!({ "history": null, "stepCount": 0, "firstStep": 0, "steps": [] }));
    assert_eq!(summary(&in_document), json!({ "history": { "kind": "document", "path": document }, "stepCount": 0, "firstStep": 0, "steps": [] }));
    assert_eq!(summary(&in_field), json!({ "history": field, "stepCount": 1, "firstStep": 0, "steps": step }));
    assert_eq!(summary(&redo_in_field), json!({ "history": field, "stepCount": 1, "firstStep": 0, "steps": step }));
    assert_eq!(shell.field().0, FIELD_TEXT);
}

/// Covers UNDOREDO-063, LONGSTATE-010 to LONGSTATE-013 and LONGSTATE-030: a part holds no more steps than asked for and allowed, and only their names are read.
#[test]
fn read_part_when_there_are_thousands_of_steps_should_return_that_part_and_read_only_its_names() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("parts.txt");
    shell.edit(&document, &vec!["Typing"; 4_998]);
    shell.edit(&document, &["Paste", "Cut"]);
    let cases = [
        (None, None, 200, vec!["Cut", "Paste", "Typing"]),
        (Some(1), Some(2), 2, vec!["Paste", "Typing"]),
        (Some(0), Some(0), 0, vec![]),
        (Some(4_999), Some(10), 1, vec!["Typing"]),
        (Some(0), Some(5_000), 1_000, vec!["Cut", "Paste", "Typing"]),
        (Some(5_000), None, 0, vec![]),
    ];

    for (start, count, length, first_names) in cases {
        let asked_before = shell.asked(&document).len();

        // Act
        let state = part(&shell, UNDO_STATE, start, count);

        // Assert
        let case = format!("start: {start:?}, count: {count:?}");
        let names = names_in(&state);
        assert_eq!(names.len(), length, "case: {case}");
        assert_eq!(names.get(..first_names.len()), Some(texts(&first_names).as_slice()), "case: {case}");
        assert_eq!((state.get("stepCount"), state.get("firstStep")), (Some(&json!(5_000)), Some(&json!(start.unwrap_or(0)))), "case: {case}");
        let read: usize = shell.asked(&document).iter().skip(asked_before).map(ExactSizeIterator::len).sum();
        assert!(read <= length, "case: {case}: the names of {read} steps were read");
    }
}

/// Covers UNDOREDO-063: the list can be read while it is open, and reading a part changes nothing about it.
#[test]
fn read_part_when_the_list_is_open_should_say_so_with_its_selected_rows() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let document = shell.open("open-list.txt");
    shell.edit(&document, &["Typing"; 12]);
    shell.run("edit.undo-list", &[]);
    window.simulate_keystrokes("down down");

    // Act
    let state = part(&shell, UNDO_STATE, Some(3), Some(1));

    // Assert
    let list = ["isListOpen", "selectedCount", "countLine", "firstStep"].map(|name| state.get(name).cloned().unwrap_or_default());
    assert_eq!(list, [json!(true), json!(3), json!("Undo 3 Actions"), json!(3)], "state: {state}");
    assert_eq!(part(&shell, REDO_STATE, None, None).get("isListOpen"), Some(&json!(false)));
}
