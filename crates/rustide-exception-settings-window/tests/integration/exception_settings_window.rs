//! Integration tests for the window Exception Settings as a person uses it (DEBUGRUN-064 to DEBUGRUN-067).

use std::slice;

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::exception_settings_shell::{ExceptionShell, click, press_on, text_in};

/// The row of the group.
const GROUP: &str = ".NET Runtime Exceptions";

/// Covers DEBUGRUN-064: the window opens with its toolbar in the order of the captures, its columns without the hidden one, and the group collapsed.
#[test]
fn window_when_first_shown_should_have_its_toolbar_columns_and_the_collapsed_group() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let toolbar = shell.window_state("toolbar").as_array().cloned().unwrap_or_default();
    let commands: Vec<String> = toolbar.iter().map(|control| text_in(control, "command")).collect();
    let expected = [
        "exception-settings.show-only-enabled",
        "",
        "exception-settings.add",
        "exception-settings.delete",
        "exception-settings.edit-conditions",
        "debug.restore-exception-defaults",
        "exception-settings.search",
    ];
    assert_eq!(commands, expected);
    let without_tooltip = toolbar.iter().filter(|control| text_in(control, "kind") == "button" && text_in(control, "tooltip").is_empty()).count();
    assert_eq!(without_tooltip, 0);
    let columns = shell.window_state("columns").as_array().cloned().unwrap_or_default();
    assert_eq!(columns.iter().map(|column| text_in(column, "column")).collect::<Vec<_>>(), ["break-when-thrown", "conditions"]);
    assert_eq!(shell.row_texts(), [GROUP]);
    assert!(window.debug_bounds("exception-settings-row-0-check").is_some(), "the group has a box");
    assert!(window.debug_bounds("exception-settings-name-line").is_none());
}

/// Covers DEBUGRUN-064 and DEBUGRUN-065: a click on a box checks the row and selects it; that of the group checks all, and unchecks all when all are checked.
#[test]
fn check_box_when_clicked_should_turn_the_row_around() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let breaks = || shell.group().get("breaks").cloned().unwrap_or_default();

    // Act
    click(&mut window, "exception-settings-row-0-fold");
    click(&mut window, "exception-settings-row-1-check");
    let (others, selected, some) = (shell.types_with("breaks"), shell.selected(), breaks());
    let has_square = window.debug_bounds("exception-settings-row-0-check-some").is_some();
    click(&mut window, "exception-settings-row-0-check");
    let all = breaks();
    click(&mut window, "exception-settings-row-0-check");

    // Assert
    assert_eq!((others, selected), (vec!["*".to_owned()], Some("*".to_owned())));
    assert_eq!((some, has_square, all, breaks()), (json!("some"), true, json!("all"), json!("none")));
}

/// Covers DEBUGRUN-064: Right and Left expand and collapse the group, Enter does so too, Space turns the box of the selected row around, and Del deletes a type
/// but not a group.
#[test]
fn keys_when_a_row_is_selected_should_act_on_it() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, "exception-settings-row-0");
    let mut counts = Vec::new();

    // Act
    for key in ["right", "right", "left", "left", "enter", "delete"] {
        window.simulate_keystrokes(key);
        window.run_until_parked();
        counts.push(shell.window_state("rowCount").as_u64().unwrap_or_default());
    }
    window.simulate_keystrokes("down down");
    window.run_until_parked();
    let chosen = shell.selected().unwrap_or_default();
    window.simulate_keystrokes("space");
    window.run_until_parked();
    let checked = shell.types_with("breaks");
    window.simulate_keystrokes("delete");
    window.run_until_parked();

    // Assert
    let all = counts.first().copied().unwrap_or_default();
    assert!(all > 100, "{counts:?}");
    assert_eq!(counts, [all, all, 1, 1, all, all]);
    assert_eq!(checked, slice::from_ref(&chosen), "the third row is a type");
    assert_eq!(shell.window_state("rowCount"), json!(all - 1));
    assert!(!shell.row_texts().contains(&chosen), "{chosen}");
}

/// Covers DEBUGRUN-064: what is typed in the search box is searched for at once, with the group expanded, and Esc empties the box.
#[test]
fn search_box_when_typed_into_should_show_the_types_with_the_text() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, "exception-settings.search-button");
    window.simulate_input("uriformat");
    window.run_until_parked();
    let found = shell.row_texts();
    window.simulate_keystrokes("delete space");
    window.run_until_parked();
    let searched = shell.window_state("search");
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert_eq!(found, [GROUP, "System.UriFormatException"]);
    assert_eq!(searched, json!("uriformat "), "the keys of the list belong to the box");
    assert_eq!(shell.window_state("search"), json!(""));
    assert_eq!(shell.types_with("breaks").len(), 0);
}

/// Covers DEBUGRUN-066: Add opens the line for the name with the focus in it, a wrong name stays there with the reason in the status bar, Enter adds the type
/// checked and selected and closes the line, and Esc closes it without adding.
#[test]
fn add_when_a_name_is_entered_should_add_the_type_and_close_the_line() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, "exception-settings-row-0");
    let is_open = |shown: &ExceptionShell| shown.window_state("isNameLineOpen");

    // Act
    click(&mut window, "exception-settings.add-button");
    let opened = (is_open(&shell), window.debug_bounds("exception-settings-name-line").is_some());
    window.simulate_input("Shop,App");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let refused = (is_open(&shell), shell.status());
    window.simulate_keystrokes("ctrl-a");
    window.simulate_input("Shop.App.CartException");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let added = (is_open(&shell), shell.types_with("breaks"), shell.selected());
    // The list has the focus again, so that Space acts on the new row.
    window.simulate_keystrokes("space");
    window.run_until_parked();
    let unchecked = shell.types_with("breaks");
    click(&mut window, "exception-settings.add-button");
    window.simulate_input("Shop.App.Another");
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert_eq!(opened, (json!(true), true));
    assert!(refused.0 == json!(true) && refused.1.contains("\",\""), "{refused:?}");
    let name = "Shop.App.CartException".to_owned();
    assert_eq!(added, (json!(false), vec![name.clone()], Some(name.clone())));
    assert_eq!(unchecked, Vec::<String>::new());
    assert_eq!((is_open(&shell), shell.types_with("isAdded")), (json!(false), vec![name]));
}

/// Covers DEBUGRUN-064 and DEBUGRUN-067: the context menu has the rows of the captures for the row that was clicked, and Continue When Unhandled in User Code
/// gets a check mark and is named in the column Additional Actions, once that is shown.
#[test]
fn context_menu_when_opened_on_a_row_should_act_on_that_row() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, "exception-settings-row-0-fold");

    // Act
    press_on(&mut window, "exception-settings-row-1", MouseButton::Right, 1);
    let (is_open, selected) = (shell.window_state("isContextMenuOpen"), shell.selected());
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let continued = shell.run("exception-settings.continue-when-unhandled", &[]);
    let toggled = shell.run("exception-settings.toggle-column", &[("column", "additional-actions")]);
    let menu = shell.window_state("contextMenu").as_array().cloned().unwrap_or_default();

    // Assert
    assert_eq!((is_open, selected), (json!(true), Some("*".to_owned())));
    assert_eq!((continued, toggled), (CommandOutcome::Completed, CommandOutcome::Completed));
    let labels: Vec<String> = menu.iter().map(|row| text_in(row, "label")).collect();
    let expected =
        ["Add", "Delete", "Edit Conditions...", "Restore Defaults", "", "Continue When Unhandled in User Code", "", "Show Columns"].map(str::to_owned);
    assert_eq!(labels, expected);
    assert_eq!(menu.get(5).and_then(|row| row.get("isChecked")), Some(&json!(true)), "{menu:?}");
    let actions: Vec<Value> = shell.rows().iter().take(3).map(|row| row.get("additional-actions").cloned().unwrap_or_default()).collect();
    assert_eq!(actions, ["", "Continue When Unhandled in User Code", ""].map(Value::from));
    let columns = shell.window_state("columns").as_array().cloned().unwrap_or_default();
    assert_eq!(columns.iter().map(|column| text_in(column, "column")).collect::<Vec<_>>(), ["break-when-thrown", "conditions", "additional-actions"]);
    assert_eq!(shell.setting("debug.exception-settings-columns").pointer("/shown"), Some(&json!(["additional-actions"])));
}

/// Covers DEBUGRUN-064 with LISTCOL-011: the columns are moved and made wider by command, and Restore Defaults leaves them as they are (DEBUGRUN-066).
#[test]
fn column_commands_when_run_should_arrange_the_columns_for_good() {
    // Arrange
    let mut shell = ExceptionShell::new().expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let moved = shell.run("exception-settings.move-column", &[("column", "conditions"), ("before", "break-when-thrown")]);
    let widened = shell.run("exception-settings.set-column-width", &[("column", "conditions"), ("width", "300")]);
    shell.run("debug.restore-exception-defaults", &[]);

    // Assert
    assert_eq!((moved, widened), (CommandOutcome::Completed, CommandOutcome::Completed));
    let columns = shell.window_state("columns").as_array().cloned().unwrap_or_default();
    assert_eq!(columns.iter().map(|column| text_in(column, "column")).collect::<Vec<_>>(), ["conditions", "break-when-thrown"]);
    assert_eq!(shell.setting("debug.exception-settings-columns").pointer("/widths/conditions"), Some(&json!(300.0)));
}

/// Covers DEBUGRUN-064 and CTXMENU-010: Shift+F10 and the menu key open the context menu for the selected row.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_for_the_selected_row() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let mut shell = ExceptionShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        click(&mut window, "exception-settings-row-0-fold");
        click(&mut window, "exception-settings-row-1");

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        assert_eq!((shell.window_state("isContextMenuOpen"), shell.selected()), (json!(true), Some("*".to_owned())), "case: {key}");
    }
}
