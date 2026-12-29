//! Integration tests for the Breakpoints window as it is drawn: the mouse, the keys, its menus and its dialog (BREAKPOINT-041, BREAKPOINT-042, BREAKPOINT-062,
//! BREAKPOINT-064, BREAKPOINT-066, BREAKPOINT-067, BREAKPOINT-069).

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext};
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, draw};

/// Returns the shell with breakpoints on the lines 5 and 7, the second in the group `Slow`, and its main window with the Breakpoints window in it. The rows are
/// line 5, the group and line 7.
fn shell_with_window() -> Result<(BreakpointsShell, VisualTestContext), String> {
    let mut shell = BreakpointsShell::new()?;
    for line in [5, 7] {
        shell.run_at("debug.set-breakpoint", &shell.cart(), line);
    }
    shell.run_at("debug.add-to-new-breakpoint-group", &shell.cart(), 7);
    shell.run("breakpoints.set-dialog-text", &[("text", "Slow")]);
    shell.run("breakpoints.confirm-dialog", &[]);
    let mut window = shell.open_window();
    shell.run("view.breakpoints", &[]);
    draw(&mut window);
    Ok((shell, window))
}

/// Returns the middle of the part `selector` of the window, or its corner when that part is not drawn.
fn middle(window: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    window.debug_bounds(selector).map_or_default(|bounds| bounds.center())
}

/// Presses `button` on the part `selector`, `clicks` times in a row.
fn press(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, clicks: usize) {
    let position = middle(window, selector);
    window.simulate_mouse_move(position, None, Modifiers::none());
    for click_count in 1..=clicks {
        window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button, click_count });
    }
    draw(window);
}

/// Presses the keys `keys`.
fn keys(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    draw(window);
}

/// Returns the field `pointer` of the window's state.
fn field(shell: &BreakpointsShell, pointer: &str) -> Value {
    shell.state("breakpoints.window").pointer(pointer).cloned().unwrap_or_default()
}

/// Covers BREAKPOINT-040 and BREAKPOINT-066: a click on a check box switches a breakpoint, and that of a group all in it. The arrow closes the group.
#[test]
fn check_boxes_and_arrow_when_clicked_should_switch_and_fold() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");

    // Act
    press(&mut window, "breakpoints-row-0-check", MouseButton::Left, 1);
    let single = shell.lines();
    press(&mut window, "breakpoints-row-1-check", MouseButton::Left, 1);
    let group = shell.lines();
    press(&mut window, "breakpoints-row-1-fold", MouseButton::Left, 1);

    // Assert
    assert_eq!((single, group), (vec![(5, false), (7, true)], vec![(5, false), (7, false)]));
    assert_eq!(shell.rows(), ["Cart.cs, line 5 character 9", "Slow"]);
    assert!(window.debug_bounds("breakpoints-row-2").is_none());
}

/// Covers BREAKPOINT-069: a click on Add puts the typed label into the list, a click on a check box takes one away, Space in the list turns the chosen one
/// around, and Enter in the box is OK, with the text in it.
#[test]
fn labels_dialog_when_used_with_the_mouse_and_the_keys_should_change_the_labels() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    press(&mut window, "breakpoints-row-0-name-text", MouseButton::Left, 1);
    shell.run("breakpoints.edit-labels", &[]);
    let mut dialog = shell.newest_window().expect("the dialog has a window");
    draw(&mut dialog);
    let checks = || field(&shell, "/dialog/labels").as_array().map_or_default(|rows| rows.iter().map(|row| row["check"].clone()).collect::<Vec<_>>());

    // Act
    for label in ["alpha", "beta"] {
        dialog.simulate_input(label);
        draw(&mut dialog);
        press(&mut dialog, "dialog-button-Add", MouseButton::Left, 1);
    }
    let added = checks();
    press(&mut dialog, "breakpoints-dialog-label-0-check", MouseButton::Left, 1);
    let clicked = checks();
    // From the box, whose text is empty, so that Add is no stop.
    press(&mut dialog, "dialog-text-box", MouseButton::Left, 1);
    keys(&mut dialog, "tab end space");
    let with_keys = checks();
    keys(&mut dialog, "shift-tab");
    dialog.simulate_input("gamma");
    let list = dialog.debug_bounds("breakpoints-dialog-labels");
    // The key closes the window that it is pressed in, so that this one cannot be drawn again.
    dialog.simulate_keystrokes("enter");

    // Assert
    assert_eq!((added, clicked, with_keys), (vec![json!("on"), json!("on")], vec![json!("off"), json!("on")], vec![json!("off"), json!("off")]));
    assert!(list.is_some(), "the list is drawn");
    assert_eq!(field(&shell, "/dialog"), Value::Null);
    assert_eq!(shell.breakpoints().first().and_then(|entry| entry.get("labels").cloned()), Some(json!(["gamma"])));
}

/// Covers BREAKPOINT-042: Space switches, Left and Right fold, Ctrl+A selects all and Del deletes what is selected.
#[test]
fn keys_when_pressed_in_the_list_should_do_what_the_commands_do() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    press(&mut window, "breakpoints-row-0-name-text", MouseButton::Left, 1);

    // Act
    keys(&mut window, "space");
    let switched = shell.lines();
    keys(&mut window, "down");
    keys(&mut window, "left");
    let closed = shell.rows().len();
    keys(&mut window, "right");
    let opened = shell.rows().len();
    keys(&mut window, "ctrl-a");
    keys(&mut window, "delete");

    // Assert
    assert_eq!(switched, [(5, false), (7, true)]);
    assert_eq!((closed, opened), (2, 3));
    assert_eq!(shell.rows(), Vec::<String>::new());
}

/// Covers BREAKPOINT-042: a double click on a breakpoint shows its statement in the editor.
#[test]
fn double_click_when_on_a_breakpoint_should_go_to_its_statement() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    shell.put_caret("class");

    // Act
    press(&mut window, "breakpoints-row-2-name-text", MouseButton::Left, 2);
    shell.run("debug.remove-breakpoint", &[]);

    // Assert
    assert_eq!(shell.lines(), [(5, true)], "the caret was on line 7");
}

/// Covers BREAKPOINT-064: Ctrl+E goes to the search box, what is typed there is searched for, Del belongs to the text there, and Esc empties the box and then
/// leaves it.
#[test]
fn search_box_when_typed_into_should_search_and_let_go() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    press(&mut window, "breakpoints-row-0-name-text", MouseButton::Left, 1);

    // Act
    keys(&mut window, "ctrl-e");
    window.simulate_input("line 7");
    draw(&mut window);
    let found = shell.rows();
    keys(&mut window, "delete");
    keys(&mut window, "escape");
    let emptied = (field(&shell, "/search"), shell.rows().len());
    keys(&mut window, "escape");
    keys(&mut window, "ctrl-a");
    keys(&mut window, "space");

    // Assert
    assert_eq!(found, ["Slow", "  Cart.cs, line 7 character 9"]);
    assert_eq!(emptied, (json!(""), 3));
    assert_eq!(shell.lines(), [(5, false), (7, false)], "the keys belong to the list again");
}

/// Covers BREAKPOINT-062: a right click selects the row alone unless it is selected, and opens the menu.
#[test]
fn right_click_when_on_a_row_should_select_it_and_open_the_menu() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    let selected = || (0..3).filter(|row| field(&shell, &format!("/rows/{row}/isSelected")) == json!(true)).collect::<Vec<_>>();
    shell.run("breakpoints.select-all", &[]);

    // Act
    press(&mut window, "breakpoints-row-2-name-text", MouseButton::Right, 1);
    let of_all = (selected(), field(&shell, "/isContextMenuOpen"));
    keys(&mut window, "escape");
    let closed = field(&shell, "/isContextMenuOpen");
    shell.run("breakpoints.select-row", &[("group", "Slow")]);
    draw(&mut window);
    press(&mut window, "breakpoints-row-0-name-text", MouseButton::Right, 1);

    // Assert
    assert_eq!((of_all, closed), ((vec![0, 1, 2], json!(true)), json!(false)));
    assert_eq!((selected(), field(&shell, "/isContextMenuOpen")), (vec![0], json!(true)));
}

/// Covers BREAKPOINT-062: Shift+F10 and the menu key open the menu for the selected rows, and do nothing while none is selected.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_act_on_the_selected_rows() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (shell, mut window) = shell_with_window().expect("the shell can be set up");

        // Act
        keys(&mut window, key);
        let without_selection = field(&shell, "/isContextMenuOpen");
        press(&mut window, "breakpoints-row-0-name-text", MouseButton::Left, 1);
        keys(&mut window, key);
        let with_selection = field(&shell, "/isContextMenuOpen");
        keys(&mut window, "down");
        keys(&mut window, "enter");

        // Assert
        assert_eq!((without_selection, with_selection), (json!(false), json!(true)), "{key}");
        assert_eq!(shell.lines(), [(7, true)], "{key}: the first row of the menu deletes");
    }
}

/// Covers BREAKPOINT-041 and BREAKPOINT-063: the button New opens its menu and closes it, and a click on a heading sorts.
#[test]
fn toolbar_and_headings_when_clicked_should_open_and_sort() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    let is_open = || field(&shell, "/toolbar/0/dropDown/isOpen");

    // Act
    press(&mut window, "breakpoints.open-new-menu-button", MouseButton::Left, 1);
    let opened = is_open();
    keys(&mut window, "escape");
    let closed = is_open();
    press(&mut window, "breakpoints-heading-name", MouseButton::Left, 1);

    // Assert
    assert_eq!((opened, closed), (json!(true), json!(false)));
    assert_eq!(field(&shell, "/sorting"), json!({ "column": "name", "direction": "down" }));
}

/// Covers BREAKPOINT-067: Ctrl+G opens the dialog over the main window, what is typed becomes the name, and Enter makes the group.
#[test]
fn dialog_when_a_name_is_typed_should_make_the_group() {
    // Arrange
    let (shell, mut window) = shell_with_window().expect("the shell can be set up");
    press(&mut window, "breakpoints-row-0-name-text", MouseButton::Left, 1);

    // Act
    keys(&mut window, "ctrl-g");
    let mut dialog = shell.newest_window().expect("the dialog has a window");
    draw(&mut dialog);
    let has_check_box = dialog.debug_bounds("breakpoints-dialog-depends").is_some();
    dialog.simulate_input("Fast");
    let typed = field(&shell, "/dialog/text");
    // The key closes the window that it is pressed in, so that this one cannot be drawn again.
    dialog.simulate_keystrokes("enter");

    // Assert
    assert_eq!((has_check_box, typed), (true, json!("Fast")));
    assert_eq!(field(&shell, "/dialog"), Value::Null);
    assert_eq!(shell.rows(), ["Cart.cs, line 5 character 9", "Fast", "Slow", "  Cart.cs, line 7 character 9"]);
}
