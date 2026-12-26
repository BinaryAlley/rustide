//! Integration tests for the lists of the windows of Find in Files while they are open: what Tab does there (FINDFILES-084), and that the list of expressions
//! goes with its box and with regular expressions (FINDFILES-016).

use gpui::VisualTestContext;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::shop,
    window_keys::tab_to,
    window_shell::{FILTER_RESULTS, GROUP_BY, KEEP_RESULTS, SET_CHOICE, WINDOW, WindowShell, button, choice_row, click, press, type_text},
};

/// Opens the window on its second page (FINDFILES-001), which has every box.
const SHOW_REPLACE: &str = "edit.replace-in-files";

/// The debug selector of the button "(a)+" at the search text.
const TEXT_EXPRESSIONS: &str = "find-window-text-expressions-button";

/// The debug selector of the button "(a)+" at the new text.
const NEW_TEXT_EXPRESSIONS: &str = "find-window-new-text-expressions-button";

/// The choices of the window, then which list is open and which control has the focus.
type WindowFields = [Value; 7];

/// Returns the shell with the solution of [`shop`] open, where `Total` was found, and its window "Find and Replace" with regular expressions and Append
/// Results on.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.find("Total", &[]);
    windows.shell.run(SHOW_REPLACE, &[]);
    for choice in ["useRegularExpressions", "appendResults"] {
        choose(&windows, choice, "true");
    }
    let find_window = windows.floating_window().ok_or("the window does not open")?;
    Ok((windows, find_window, files))
}

/// Gives the choice `choice` of the window the value `value`.
fn choose(windows: &WindowShell, choice: &str, value: &str) {
    windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
}

/// Returns everything that the window says of itself.
fn window_state(windows: &WindowShell) -> Value {
    windows.shell.state(WINDOW)
}

/// Opens the list of the box `name` with the keyboard, goes `count` rows down, presses `keys`, and returns the choices of the window with what is open and
/// what has the focus then. Each box has several rows to choose from.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn after_keys_in_list(name: &str, count: usize, keys: &str) -> Result<WindowFields, String> {
    let (windows, mut find_window, files) = opened()?;
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    for (index, file_types) in ["*.cs", "*.md", "*.txt"].into_iter().enumerate() {
        let (text, new_text) = (format!("nowhere {index}"), format!("new {index}"));
        windows.shell.replace(&text, &new_text, &[("fileTypes", file_types)]);
        windows.shell.run(KEEP_RESULTS, &[]);
    }
    windows.shell.find("Total", &[]);
    choose(&windows, "appendResults", "true");
    find_window.run_until_parked();
    tab_to(&windows, &mut find_window, name);
    press(&mut find_window, "down");
    if windows.find_window("openList") != name {
        return Err(format!("the list of {name} does not open"));
    }
    for _ in 0..count {
        press(&mut find_window, if name == "appendWindow" { "up" } else { "down" });
    }
    press(&mut find_window, keys);
    Ok(["text", "newText", "lookIn", "fileTypes", "appendWindow", "openList", "focusedControl"].map(|field| windows.find_window(field)))
}

/// Returns what [`after_keys_in_list`] says of the box `name` for each of its first rows: first after Enter and then `key`, and second after `key` alone.
/// That takes two windows for each row, so each box has a test of its own.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn after_enter_and_without(name: &str, key: &str) -> Result<Vec<(WindowFields, WindowFields)>, String> {
    (0..=3).map(|count| Ok((after_keys_in_list(name, count, &format!("enter {key}"))?, after_keys_in_list(name, count, key)?))).collect()
}

/// Asserts for `rows`, which [`after_enter_and_without`] returned for the box `name` and `key`, that `key` took the row that Enter takes, closed the list and
/// went to another control.
fn assert_row_is_taken(name: &str, key: &str, rows: Vec<(WindowFields, WindowFields)>) {
    let mut taken = Vec::new();
    for (count, (expected, [choices @ .., open_list, focused])) in rows.into_iter().enumerate() {
        assert_eq!(open_list, Value::Null, "{key} in {name}, row {count}");
        assert!(focused.is_string() && focused != name, "{key} in {name}, row {count}: the focus is in {focused}");
        let [expected_choices @ .., _, expected_focus] = expected;
        assert_eq!((&choices, focused), (&expected_choices, expected_focus), "{key} in {name}, row {count}: not as with Enter before");
        taken.push(choices);
    }
    taken.dedup();
    assert!(taken.len() >= 2, "{key} in {name} takes the same row always: {taken:?}");
}

/// Covers FINDFILES-079 and FINDFILES-084 for the box of the search text.
#[test]
fn tab_when_the_list_of_the_search_text_is_open_should_take_the_row_and_go_on() {
    for key in ["tab", "shift-tab"] {
        // Act
        let rows = after_enter_and_without("text", key).expect("the shell can be set up");

        // Assert
        assert_row_is_taken("text", key, rows);
    }
}

/// Covers FINDFILES-079 and FINDFILES-084 for the box of the new text.
#[test]
fn tab_when_the_list_of_the_new_text_is_open_should_take_the_row_and_go_on() {
    for key in ["tab", "shift-tab"] {
        // Act
        let rows = after_enter_and_without("newText", key).expect("the shell can be set up");

        // Assert
        assert_row_is_taken("newText", key, rows);
    }
}

/// Covers FINDFILES-079 and FINDFILES-084 for the box of the places to look in.
#[test]
fn tab_when_the_list_of_the_places_to_look_in_is_open_should_take_the_row_and_go_on() {
    for key in ["tab", "shift-tab"] {
        // Act
        let rows = after_enter_and_without("lookIn", key).expect("the shell can be set up");

        // Assert
        assert_row_is_taken("lookIn", key, rows);
    }
}

/// Covers FINDFILES-079 and FINDFILES-084 for the box of the file types.
#[test]
fn tab_when_the_list_of_the_file_types_is_open_should_take_the_row_and_go_on() {
    for key in ["tab", "shift-tab"] {
        // Act
        let rows = after_enter_and_without("fileTypes", key).expect("the shell can be set up");

        // Assert
        assert_row_is_taken("fileTypes", key, rows);
    }
}

/// Covers FINDFILES-079 and FINDFILES-084 for the box of the window that results are appended to.
#[test]
fn tab_when_the_list_of_the_window_to_append_to_is_open_should_take_the_row_and_go_on() {
    for key in ["tab", "shift-tab"] {
        // Act
        let rows = after_enter_and_without("appendWindow", key).expect("the shell can be set up");

        // Assert
        assert_row_is_taken("appendWindow", key, rows);
    }
}

/// Covers FINDFILES-084: Tab and Shift+Tab do nothing in an open list of expressions, and Esc still closes it.
#[test]
fn tab_when_a_list_of_expressions_is_open_should_do_nothing() {
    for (opener, name) in [(TEXT_EXPRESSIONS, "textExpressions"), (NEW_TEXT_EXPRESSIONS, "newTextExpressions")] {
        for key in ["tab", "shift-tab"] {
            // Arrange
            let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
            click(&mut find_window, opener);
            let before = window_state(&windows);

            // Act
            press(&mut find_window, key);

            // Assert
            assert_eq!(before["openList"], name, "{key}");
            assert_eq!(window_state(&windows), before, "{key} in {name}");
            press(&mut find_window, "escape");
            assert_eq!(windows.find_window("openList"), Value::Null, "{key} in {name}, then Esc");
            assert!(!windows.find_window("focusedControl").is_null(), "{key} in {name}: no control has the focus after Esc");
        }
    }
}

/// Covers FINDFILES-084: Tab and Shift+Tab do nothing in the open lists above the results either.
#[test]
fn tab_when_a_list_above_the_results_is_open_should_do_nothing() {
    for (command, name) in [(FILTER_RESULTS, "filter"), (GROUP_BY, "grouping")] {
        for key in ["tab", "shift-tab"] {
            // Arrange
            let files = shop();
            let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
            windows.shell.find("Total", &[]);
            let mut main = windows.main.clone();
            click(&mut main, button(command));
            let before = (windows.results_window("openList"), main.debug_bounds(choice_row(0)));

            // Act
            press(&mut main, key);

            // Assert
            assert_eq!((&before.0, before.1.is_some()), (&json!(name), true), "{key}");
            assert_eq!((windows.results_window("openList"), main.debug_bounds(choice_row(0))), before, "{key} in {name}");
            press(&mut main, "escape");
            assert_eq!(windows.results_window("openList"), Value::Null, "{key} in {name}, then Esc");
        }
    }
}

/// Covers FINDFILES-016: an open list of expressions closes when regular expressions are switched off, and the one of the new text also when the page has no
/// such box. The focus is in the box then, where typing goes on.
#[test]
fn expressions_list_when_there_are_no_expressions_any_more_should_close() {
    for (opener, name, choice, value, field) in [
        (TEXT_EXPRESSIONS, "textExpressions", "useRegularExpressions", "false", "text"),
        (NEW_TEXT_EXPRESSIONS, "newTextExpressions", "useRegularExpressions", "false", "newText"),
        (NEW_TEXT_EXPRESSIONS, "newTextExpressions", "page", "find", "text"),
    ] {
        // Arrange
        let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
        click(&mut find_window, opener);
        let before = windows.find_window("openList");

        // Act
        choose(&windows, choice, value);
        find_window.run_until_parked();

        // Assert
        assert_eq!(before, name, "{choice}");
        let after = ["openList", "expressions", "focusedControl"].map(|shown| windows.find_window(shown));
        assert_eq!(after, [Value::Null, Value::Null, json!(field)], "{name} after {choice}");
        press(&mut find_window, "end");
        type_text(&mut find_window, "q");
        assert!(windows.find_window(field).as_str().is_some_and(|text| text.ends_with('q')), "{name} after {choice}: typing goes elsewhere");
    }
}
