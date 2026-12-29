//! Integration tests for the window Processes as a person uses it (specs/debugger/processes-window.md).

use gpui::{Modifiers, MouseButton};
use serde_json::{Value, json};

use crate::processes_shell::{NORTH, ProcessesShell, SOUTH, list, press_on};

/// Returns the commands of the controls in the field `field` of `state` that are told as implemented.
fn implemented(state: &Value, field: &str) -> Vec<Value> {
    let controls = list(state, field);
    controls.iter().filter(|control| control.get("isImplemented") == Some(&json!(true))).filter_map(|control| control.get("command").cloned()).collect()
}

/// Covers PROCESSES-001, PROCESSES-002, PROCESSES-003 and PROCESSES-004: Ctrl+D, P opens the window with its toolbar, in which only Terminate Process is
/// implemented, and its columns, and without a session it has no row.
#[test]
fn window_when_opened_by_its_shortcut_should_have_the_columns_and_the_toolbar() {
    // Arrange
    let mut shell = ProcessesShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("window.close-tool-window", &[]);
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("ctrl-d p");
    window.run_until_parked();
    let state = shell.window_state();

    // Assert
    let texts = |field: &str, name: &str| -> Vec<Value> { list(&state, field).iter().filter_map(|item| item.get(name).cloned()).collect() };
    assert_eq!((state.get("isShown"), list(&state, "rows").len()), (Some(&json!(true)), 0));
    assert_eq!(texts("columns", "heading"), ["", "Name", "ID", "Path", "State", "Debugging", "Connection"]);
    let commands: Vec<Value> = texts("toolbar", "command").into_iter().filter(|command| !command.is_null()).collect();
    assert_eq!(commands, ["processes.detach", "processes.terminate", "debug.attach-to-process"]);
    assert_eq!(implemented(&state, "toolbar"), ["processes.terminate"]);
    assert_eq!(state.get("sorting"), Some(&json!({"column": "name", "direction": "up"})));
}

/// Covers PROCESSES-003 to PROCESSES-006: both programs have a row, sorted by name, and only while they are paused the current one has the mark.
#[test]
fn rows_when_two_programs_are_debugged_should_say_how_they_are() {
    // Arrange
    let (mut shell, programs) = ProcessesShell::with_two_programs().expect("both programs run");
    let mut window = shell.open_window();
    let running = [shell.rows("processId"), shell.rows("state"), shell.rows("mark")];

    // Act
    shell.pause(&programs).expect("both pause");
    window.run_until_parked();

    // Assert
    assert_eq!(running, [json!([NORTH, SOUTH]), json!(["Running", "Running"]), json!(["", ""])]);
    assert_eq!((shell.rows("state"), shell.rows("mark")), (json!(["Break", "Break"]), json!(["", "current process"])));
    assert_eq!(shell.rows("path"), json!(["North.dll", "South.dll"]));
    assert!(window.debug_bounds("icon-current-process").is_some(), "the arrow is not drawn");
}

/// Covers PROCESSES-010 and PROCESSES-011: a click only selects the row, and a double click and Enter make its program the current one.
#[test]
fn row_when_double_clicked_and_with_enter_should_become_the_current_program() {
    // Arrange
    let (mut shell, programs) = ProcessesShell::with_two_programs().expect("both programs run");
    shell.pause(&programs).expect("both pause");
    let mut window = shell.open_window();

    // Act
    press_on(&mut window, "processes-row-0", MouseButton::Left, 1, Modifiers::none());
    let clicked = (shell.rows("isSelected"), shell.current());
    press_on(&mut window, "processes-row-0", MouseButton::Left, 2, Modifiers::none());
    let double_clicked = (shell.rows("mark"), shell.current());
    window.simulate_keystrokes("end enter");
    window.run_until_parked();

    // Assert
    assert_eq!(clicked, (json!([true, false]), Some(SOUTH)));
    assert_eq!(double_clicked, (json!(["current process", ""]), Some(NORTH)));
    assert_eq!((shell.rows("isSelected"), shell.current()), (json!([false, true]), Some(SOUTH)));
}

/// Covers PROCESSES-012: a right click on a row selects it and opens the menu, whose rows are in the observed order, those about detaching and attaching as not
/// implemented.
#[test]
fn context_menu_when_a_row_is_right_clicked_should_open_for_that_row() {
    // Arrange
    let (mut shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
    let mut window = shell.open_window();

    // Act
    press_on(&mut window, "processes-row-1", MouseButton::Right, 1, Modifiers::none());
    let state = shell.window_state();

    // Assert
    assert_eq!((state.get("isContextMenuOpen"), shell.rows("isSelected")), (Some(&json!(true)), json!([false, true])));
    let commands: Vec<Value> = list(&state, "contextMenu").iter().filter_map(|row| row.get("command").cloned()).filter(|command| !command.is_null()).collect();
    let expected =
        ["processes.copy", "processes.select-all", "processes.detach", "processes.terminate", "processes.detach-when-stopped", "debug.attach-to-process"];
    assert_eq!(commands, expected);
    assert_eq!(implemented(&state, "contextMenu"), ["processes.copy", "processes.select-all", "processes.terminate"]);
}

/// Covers PROCESSES-004 and PROCESSES-010: the row of a program that ends goes away with its selection, and the selected row of the other stays selected.
#[test]
fn rows_when_a_program_ends_should_lose_its_row_and_keep_the_selection_of_the_other() {
    // Arrange
    let (mut shell, programs) = ProcessesShell::with_two_programs().expect("both programs run");
    let window = shell.open_window();
    shell.run("processes.select-all", &[]);

    // Act
    programs.north.exit(0);
    let has_ended = shell.wait_until(|waiting| waiting.programs().len() == 1);
    window.run_until_parked();

    // Assert
    assert!(has_ended, "the session still has both");
    assert_eq!((shell.rows("processId"), shell.rows("isSelected")), (json!([SOUTH]), json!([true])));
}
