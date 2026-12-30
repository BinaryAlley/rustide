//! Integration tests for Undo and Redo in the whole workbench: the text editor, its zoom box and the Solution Explorer's search box
//! (specs/shell/undo-redo.md).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// Returns the names in the list of steps `state`, in order.
fn steps(shell: &EditShell, state: &str) -> Vec<String> {
    let value = shell.state(state);
    let steps = value.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    steps.iter().map(|step| step.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Returns the number in the field `name` of the active editor's state.
fn number(shell: &EditShell, name: &str) -> Option<u64> {
    shell.editor().get(name).and_then(Value::as_u64)
}

/// Returns whether the line with the active editor's caret is among the lines in view.
fn is_caret_in_view(shell: &EditShell) -> Option<bool> {
    let line = shell.editor().pointer("/caret/line").and_then(Value::as_u64)?;
    let (first, count) = (number(shell, "firstVisibleLine")?, number(shell, "visibleRowCount")?);
    Some(line >= first && line < first + count)
}

/// Covers UNDOREDO-009, UNDOREDO-010 and UNDOREDO-012 with the real editor and search box: the keys act on the one that has the focus, and in the tree on the
/// document.
#[test]
fn simulate_keystrokes_when_undo_is_pressed_should_act_on_what_has_the_focus() {
    let cases = [(Place::Document, "", "xy"), (Place::Tree, "", "xy"), (Place::SearchBox, "ab", "")];

    for (place, expected_text, expected_search) in cases {
        for (undo, redo) in [("ctrl-z", "ctrl-y"), ("alt-backspace", "ctrl-shift-z"), ("ctrl-z", "shift-alt-backspace")] {
            // Arrange
            let mut shell = EditShell::new().expect("the workbench opens");
            shell.open("notes.txt", "").expect("the file opens");
            shell.window.simulate_input("ab");
            shell.focus(Place::SearchBox);
            shell.window.simulate_input("xy");
            shell.focus(place);

            // Act
            shell.press(undo);
            let undone = (shell.text(), shell.search_text());
            shell.press(redo);

            // Assert
            assert_eq!(undone, (expected_text.to_owned(), expected_search.to_owned()), "case: {place:?}: {undo}");
            assert_eq!((shell.text().as_str(), shell.search_text().as_str()), ("ab", "xy"), "case: {place:?}: {redo}");
        }
    }
}

/// Covers UNDOREDO-010 and UNDOREDO-012: the zoom box is a text field with a history of its own.
#[test]
fn simulate_keystrokes_when_undo_is_pressed_in_the_zoom_box_should_take_back_what_was_typed_there() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "").expect("the file opens");
    shell.window.simulate_input("ab");
    let is_drawn = shell.click("editor-zoom-box");
    shell.window.simulate_input("150");
    shell.press("left right 0");

    // Act
    shell.press("ctrl-z");
    let names = (steps(&shell, "shell.undo-steps"), steps(&shell, "shell.redo-steps"));
    shell.press("enter");

    // Assert
    assert!(is_drawn);
    assert_eq!((names.0.len(), names.1.len()), (1, 1), "{names:?}");
    assert_eq!((number(&shell, "zoomPercent"), shell.text().as_str()), (Some(150), "ab"));
}

/// Covers UNDOREDO-037: undoing scrolls to the caret when it is out of view, also when several steps are taken at once, and otherwise leaves the view alone.
#[test]
fn run_when_the_caret_is_out_of_view_after_undoing_should_scroll_to_it_and_otherwise_stay() {
    for (id, pairs) in [("edit.undo", [].as_slice()), ("edit.undo-steps", [("count", "2")].as_slice())] {
        // Arrange
        let shell = EditShell::new().expect("the workbench opens");
        shell.open("long.txt", &"line\n".repeat(400)).expect("the file opens");
        shell.window.run_until_parked();
        shell.run("editor.new-line", &[]);
        shell.run("editor.new-line", &[]);
        shell.run("editor.caret-document-end", &[]);
        shell.window.run_until_parked();
        let at_end = number(&shell, "firstVisibleLine");

        // Act
        let outcome = shell.run(id, pairs);
        let at_start = number(&shell, "firstVisibleLine");
        let is_in_view = is_caret_in_view(&shell);
        shell.run("editor.scroll-line-down", &[]);
        shell.run("editor.caret-down", &[]);
        shell.run("editor.caret-down", &[]);
        shell.run("editor.insert-text", &[("text", "a")]);
        let before = number(&shell, "firstVisibleLine");
        shell.run("edit.undo", &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {id}");
        assert!(at_end > Some(100), "case: {id}: {at_end:?}");
        assert!(at_start < at_end, "case: {id}: {at_start:?}");
        assert_eq!(is_in_view, Some(true), "case: {id}");
        assert!(before > Some(0), "case: {id}: {before:?}");
        assert_eq!(number(&shell, "firstVisibleLine"), before, "case: {id}: the caret was in view, so the view stays still");
    }
}

/// Covers UNDOREDO-037: a collapsed region that hides the caret after undoing is expanded.
#[test]
fn run_when_undoing_leaves_the_caret_in_a_collapsed_region_should_expand_it() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let text = "class Shelf\n{\n    void Fill()\n    {\n        Count = 1;\n    }\n}\n";
    shell.open("Shelf.cs", text).expect("the file opens");
    let inside = text.find("Count").unwrap_or_default().to_string();
    shell.run("editor.set-selection", &[("anchor", &inside)]);
    shell.run("editor.insert-text", &[("text", "x")]);
    shell.run("edit.toggle-all-outlining", &[]);
    let collapsed = |current: &EditShell| {
        let regions = current.editor().get("regions").and_then(Value::as_array).cloned().unwrap_or_default();
        regions.iter().filter(|region| region.get("isCollapsed") == Some(&json!(true))).count()
    };
    let before = collapsed(&shell);

    // Act
    shell.run("edit.undo", &[]);

    // Assert
    assert!(before > 0, "{}", shell.editor());
    assert_eq!((collapsed(&shell), shell.text().as_str()), (0, text));
}

/// Covers UNDOREDO-020, UNDOREDO-023 and UNDOREDO-063 with the real editor: choosing the third row of the list takes three steps and puts the caret back.
#[test]
fn simulate_click_when_the_third_row_of_the_undo_list_is_clicked_should_undo_three_edits() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "").expect("the file opens");
    shell.window.simulate_input("ab");
    shell.press("enter backspace");
    shell.window.simulate_input("c");
    let names = steps(&shell, "shell.undo-steps");

    // Act
    let was_open = shell.click("edit.undo-list-drop-down");
    let was_row_drawn = shell.click("undo-list-row-2");
    let undone = shell.text();
    shell.window.simulate_input("d");

    // Assert
    assert!(was_open && was_row_drawn);
    assert_eq!(names, ["Typing", "Delete", "New Line", "Typing"]);
    assert_eq!((undone.as_str(), shell.text().as_str()), ("ab", "abd"), "the focus and the caret are back where they were");
    assert_eq!(steps(&shell, "shell.redo-steps"), Vec::<String>::new());
}
