//! Integration tests for the windows Locals and Autos as a person uses them (VARIABLES-001 to VARIABLES-004, VARIABLES-032, VARIABLES-067, VARIABLES-089).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::variables_shell::{AUTOS, LOCALS, VariablesShell, plain, press_on, text_in, with_members};

/// Returns the field `field` of each item in the list `list` of `state`.
fn texts(state: &Value, list: &str, field: &str) -> Vec<String> {
    state.get(list).and_then(Value::as_array).into_iter().flatten().map(|item| text_in(item, field)).collect()
}

/// Covers VARIABLES-001 to VARIABLES-003: both windows open by their shortcuts, with the same columns and the same toolbar, whose controls are not implemented
/// yet.
#[test]
fn windows_when_opened_by_their_shortcuts_should_have_the_same_columns_and_toolbar() {
    // Arrange
    let mut shell = VariablesShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let is_shown = |shown: &VariablesShell, state: &str| shown.state(state).get("isShown") == Some(&json!(true));
    let locals_first = (is_shown(&shell, LOCALS), is_shown(&shell, AUTOS));

    // Act
    window.simulate_keystrokes("ctrl-d a");
    window.run_until_parked();
    let autos_then = (is_shown(&shell, LOCALS), is_shown(&shell, AUTOS));
    window.simulate_keystrokes("ctrl-d l");
    window.run_until_parked();

    // Assert
    assert_eq!((locals_first, autos_then), ((true, false), (false, true)));
    assert!(is_shown(&shell, LOCALS));
    let [locals, autos] = [LOCALS, AUTOS].map(|state| shell.state(state));
    assert_eq!(texts(&locals, "columns", "column"), ["name", "value", "type"]);
    assert_eq!(texts(&autos, "columns", "column"), ["name", "value", "type"]);
    let commands = texts(&locals, "toolbar", "command");
    assert_eq!(commands, texts(&autos, "toolbar", "command"));
    assert!(commands.iter().any(|command| command == "variables.search-depth"), "{commands:?}");
    let implemented =
        locals.get("toolbar").and_then(Value::as_array).into_iter().flatten().filter(|control| control.get("isImplemented") == Some(&json!(true)));
    assert_eq!(implemented.count(), 0);
}

/// Covers VARIABLES-004 and VARIABLES-067: a click selects, the arrow, a double click, Enter, Right and Left open and close, and Ctrl+C copies the row.
#[test]
fn rows_when_clicked_and_with_keys_should_be_selected_opened_and_copied() {
    // Arrange
    let (mut shell, _program) = VariablesShell::paused_with(vec![with_members("cart", "Cart", 2, 1), plain("price", "4", "int")]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    let mut window = shell.open_window();
    let count = |shown: &VariablesShell| {
        shown.wait_until(VariablesShell::is_settled);
        shown.rows(LOCALS).len()
    };
    let mut counts = Vec::new();

    // Act
    press_on(&mut window, "locals-row-0-fold", MouseButton::Left, 1);
    counts.push(count(&shell));
    press_on(&mut window, "locals-row-0", MouseButton::Left, 1);
    press_on(&mut window, "locals-row-0", MouseButton::Left, 2);
    counts.push(count(&shell));
    for key in ["enter", "left", "left", "right", "right"] {
        window.simulate_keystrokes(key);
        window.run_until_parked();
        counts.push(count(&shell));
    }
    window.simulate_keystrokes("down down ctrl-c");
    window.run_until_parked();

    // Assert
    assert_eq!(counts, [3, 2, 3, 2, 2, 3, 3]);
    assert_eq!(shell.names_with("isSelected"), ["price"]);
    assert_eq!(shell.clipboard(), "price\t4\tint");
}

/// Covers VARIABLES-032: the context menu has the rows of the observation in their order, acts on the row that was clicked, and Hexadecimal Display has a check
/// mark while it is on.
#[test]
fn context_menu_when_opened_on_a_row_should_have_the_observed_rows() {
    // Arrange
    let (mut shell, _program) = VariablesShell::paused_with(vec![plain("name", "null", "string"), plain("price", "4", "int")]).expect("the program pauses");
    let mut window = shell.open_window();

    // Act
    press_on(&mut window, "locals-row-1", MouseButton::Right, 1);
    let opened = shell.state(LOCALS);
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let switched = shell.run("variables.toggle-hexadecimal", &[]);
    let after = shell.state(LOCALS);

    // Assert
    let expected = [
        "Copy",
        "",
        "Edit Value",
        "Copy Value",
        "Add Watch",
        "Select All",
        "",
        "Insert Conditional Breakpoint",
        "Insert Tracepoint",
        "Break When Value Changes",
        "",
        "Pin Member as Favorite",
        "Show Only Pinned Members",
        "Show Pinned Member Names in Values",
        "",
        "Hexadecimal Display",
        "",
        "Collapse Parent",
        "",
        "Go To Source Code",
    ];
    assert_eq!(texts(&opened, "contextMenu", "label"), expected);
    assert_eq!((opened.get("isContextMenuOpen"), after.get("isContextMenuOpen")), (Some(&json!(true)), Some(&json!(false))));
    assert_eq!(shell.names_with("isSelected"), ["price"]);
    let is_checked = |state: &Value| state.pointer("/contextMenu/15/isChecked").cloned();
    assert_eq!((is_checked(&opened), switched, is_checked(&after)), (Some(json!(false)), CommandOutcome::Completed, Some(json!(true))));
}

/// Covers VARIABLES-032: Shift+F10 and the menu key open the context menu in both windows, for the row that is selected.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_act_on_the_selected_row() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (mut shell, _program) = VariablesShell::paused_with(vec![plain("name", "null", "string"), plain("price", "4", "int")]).expect("the program pauses");
        let mut window = shell.open_window();
        let is_open = |shown: &VariablesShell, state: &str| shown.state(state).get("isContextMenuOpen").cloned();
        press_on(&mut window, "locals-row-1", MouseButton::Left, 1);

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();
        let in_locals = is_open(&shell, LOCALS);
        window.simulate_keystrokes("down enter");
        window.run_until_parked();
        window.simulate_keystrokes("ctrl-d a");
        window.run_until_parked();
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        assert_eq!((in_locals, is_open(&shell, AUTOS)), (Some(json!(true)), Some(json!(true))), "{key}");
        assert_eq!(shell.clipboard(), "price\t4\tint", "{key}: the first row of the menu copies");
    }
}

/// Covers VARIABLES-002 and VARIABLES-068: both windows share the arrangement of their columns, which is kept as a setting.
#[test]
fn column_commands_when_run_should_arrange_the_columns_of_both_windows() {
    // Arrange
    let mut shell = VariablesShell::new().expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let moved = shell.run("variables.move-column", &[("column", "type"), ("before", "value")]);
    let widened = shell.run("variables.set-column-width", &[("column", "name"), ("width", "300")]);

    // Assert
    assert_eq!((moved, widened), (CommandOutcome::Completed, CommandOutcome::Completed));
    for state in [LOCALS, AUTOS] {
        assert_eq!(texts(&shell.state(state), "columns", "column"), ["name", "type", "value"], "{state}");
    }
    assert_eq!(shell.setting("debug.variables-columns").pointer("/widths/name"), Some(&json!(300.0)));
}

/// Covers VARIABLES-003: the search box stands at the left end of the toolbar, before the buttons.
#[test]
fn toolbar_when_drawn_should_begin_with_the_search_box() {
    // Arrange
    let mut shell = VariablesShell::new().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();
    let search_box = window.debug_bounds("variables.search-button").expect("the search box is drawn");
    let heading = window.debug_bounds("locals-heading-name").expect("the first heading is drawn");
    let pinned = window.debug_bounds("variables.show-only-pinned-button").expect("the button is drawn");

    // Assert
    assert!(search_box.left() - heading.left() < search_box.size.width / 4.0, "search box {search_box:?}, heading {heading:?}");
    assert!(search_box.right() < pinned.left(), "search box {search_box:?}, button {pinned:?}");
}

/// Covers VARIABLES-089: the headings of both windows are dimmed while the program runs, and only then.
#[test]
fn headings_when_the_program_runs_should_be_dimmed_until_it_pauses() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    let dimmed = |of: &VariablesShell| [LOCALS, AUTOS].map(|state| of.state(state).get("areHeadingsDimmed").cloned());
    let both = |is_dimmed: bool| [Some(json!(is_dimmed)), Some(json!(is_dimmed))];
    let without_a_session = dimmed(&shell);

    // Act
    let program = shell.begin().expect("the program runs");
    let while_running = dimmed(&shell);
    shell.pause(&program).expect("the program pauses");
    let while_paused = dimmed(&shell);
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let runs_on = shell.wait_until(|waiting| dimmed(waiting) == both(true));
    program.exit(0);
    let has_ended = shell.wait_until(|waiting| dimmed(waiting) == both(false));

    // Assert
    assert_eq!([without_a_session, while_running, while_paused], [both(false), both(true), both(false)]);
    assert_eq!((runs_on, has_ended), (true, true));
}
