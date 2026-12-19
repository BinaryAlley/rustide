//! Integration tests for the box with the window that results are added to (FINDFILES-003, FINDFILES-073), with the keyboard and when windows go.

use rustide_user_interface::CLOSE_TOOL_WINDOW;
use serde_json::{Value, json};

use crate::{
    find_shell::{FindShell, SEARCH, places, refusal, value_at},
    results_window::searched,
    window_shell::{KEEP_RESULTS, SET_CHOICE, WindowShell, check_box, click, list_row, press},
};

/// Returns whether the box is enabled and what it shows.
fn box_state(windows: &WindowShell) -> (Value, Value) {
    (windows.control("appendWindow").get("isEnabled").cloned().unwrap_or_default(), windows.find_window("appendWindow"))
}

/// Returns the number of the window that the next search adds its results to, or null.
fn append_window(shell: &FindShell) -> Value {
    value_at(&shell.state(SEARCH), "/appendWindow").clone()
}

/// Covers FINDFILES-073 and FINDFILES-079: the box can be used while results are added. Tab goes there, arrow down opens its list, and Enter chooses.
#[test]
fn box_when_used_with_the_keyboard_should_choose_the_window() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let mut find_window = windows.open_find_window();
    let while_off = box_state(&windows);
    click(&mut find_window, check_box("appendResults"));
    let while_on = box_state(&windows);

    // Act
    press(&mut find_window, "tab");
    let focused = windows.find_window("focusedControl");
    press(&mut find_window, "down");
    let (open_list, is_row_there) = (windows.find_window("openList"), find_window.debug_bounds(list_row(1)).is_some());
    press(&mut find_window, "escape");
    press(&mut find_window, "down up enter");

    // Assert
    assert_eq!(while_off, (json!(false), json!("Find \"class\"")));
    assert_eq!(while_on, (json!(true), json!("Find \"class\"")));
    assert_eq!((focused, open_list, is_row_there), (json!("appendWindow"), json!("appendWindow"), true));
    assert_eq!((windows.find_window("openList"), append_window(&windows.shell)), (Value::Null, json!(1)));
    assert_eq!(box_state(&windows).1, "Find \"Total\"");
}

/// Covers FINDFILES-073: when the chosen window is closed, the box goes back to the one used last, also after another window has its number.
#[test]
fn box_when_the_chosen_window_is_closed_should_go_back_to_the_one_used_last() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.run(SET_CHOICE, &[("choice", "appendWindow"), ("value", "1")]);
    let chosen = append_window(&windows.shell);
    let first = windows.results_tool_window(1);

    // Act
    windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", first.as_str())]);
    let while_closed = append_window(&windows.shell);
    windows.shell.find("int", &[]);
    windows.show_results(2);

    // Assert
    assert_eq!((chosen, while_closed, append_window(&windows.shell)), (json!(1), json!(2), json!(2)));
    assert_eq!(windows.results_windows().len(), 2);
}

/// Covers FINDFILES-073: a window that is not there cannot be chosen, and the choice stays as it was.
#[test]
fn set_choice_when_the_window_is_not_there_should_refuse() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    for (choice, value) in [("appendWindow", "2"), ("appendWindow", "first"), ("appendWindow", ""), ("appendResults", "perhaps")] {
        // Act
        let outcome = windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{choice}, {value}: {outcome:?}");
        assert_eq!((append_window(&windows.shell), &windows.shell.state(SEARCH)["appendResults"]), (json!(1), &json!(false)));
    }
    assert_eq!(places(&windows.shell.results()).len(), 3);
}
