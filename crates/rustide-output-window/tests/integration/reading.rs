//! Integration tests for moving, selecting and copying in [`rustide_output_window::OutputWindow`], and for its context menu (OUTPUT-030, OUTPUT-031).

use std::{path::Path, time::Duration};

use gpui::{ClipboardItem, Modifiers, Window, px};
use rustide_platform::caret_blink_interval;
use rustide_workspace::{OutputEntry, Severity};
use serde_json::{Value, json};

use crate::output_window_shell::{OutputWindowShell, entry_of, message, numbered, plain};

/// What the user does in the window.
type Step = fn(&mut OutputWindowShell);

/// Returns three lines with words.
fn words() -> [OutputEntry; 3] {
    [plain("alpha beta gamma"), plain("one two"), plain("restored all packages")]
}

/// Covers OUTPUT-030: the text cannot be changed, whatever is typed, pasted or deleted.
#[test]
fn press_when_keys_would_change_a_text_should_change_nothing() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");
    shell.drag((0, 6), (1, 3));
    shell.context.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
    let before = shell.field("lines");

    for keys in ["x", "shift-x", "ctrl-v", "ctrl-x", "delete", "backspace", "tab", "enter", "ctrl-z", "ctrl-backspace", "ctrl-delete"] {
        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.field("lines"), before, "keys: {keys}");
    }
    assert!(before.as_array().is_some_and(|lines| lines.len() == 3), "lines: {before}");
}

/// Covers OUTPUT-030: the mouse selects as in the editor, in both directions, and Ctrl+C copies it.
#[test]
fn copy_when_text_was_selected_with_the_mouse_should_put_exactly_that_on_the_clipboard() {
    let selections: [(&str, Step, &str); 5] = [
        ("drag", |shell| shell.drag((0, 6), (0, 10)), "beta"),
        ("drag back over lines", |shell| shell.drag((2, 8), (0, 11)), "gamma\none two\nrestored"),
        ("drag back within a line", |shell| shell.drag((1, 7), (1, 4)), "two"),
        (
            "Shift+click",
            |shell| {
                shell.click_text((0, 0), Modifiers::none());
                shell.click_text((1, 3), Modifiers::shift());
            },
            "alpha beta gamma\none",
        ),
        ("double click", |shell| shell.double_click_text((0, 7)), "beta"),
    ];

    for (name, select, expected) in selections {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");
        select(&mut shell);

        // Act
        let copied = shell.copy();

        // Assert
        assert_eq!(copied, expected, "{name}");
    }
}

/// Covers OUTPUT-030: the keys select as in the editor, from where the user clicked, and Ctrl+C copies it.
#[test]
fn copy_when_text_was_selected_with_keys_should_put_exactly_that_on_the_clipboard() {
    let selections = [
        ((0, 14), "shift-right shift-right shift-right shift-right", "ma\no"),
        ((0, 6), "shift-down shift-end", "beta gamma\none two"),
        ((2, 8), "shift-home", "restored"),
        ((1, 7), "ctrl-shift-left", "two"),
        ((1, 4), "ctrl-shift-end", "two\nrestored all packages"),
        ((1, 3), "ctrl-shift-home", "alpha beta gamma\none"),
        ((1, 3), "ctrl-a", "alpha beta gamma\none two\nrestored all packages"),
    ];

    for (start, keys, expected) in selections {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");
        shell.click_text(start, Modifiers::none());
        shell.press(keys);

        // Act
        let copied = shell.copy();

        // Assert
        assert_eq!(copied, expected, "keys: {keys}");
    }
}

/// Covers OUTPUT-030 and BUILDBASE-050: the commands behind the keys work for an agent too while the window is in use, and Select All covers lines that are
/// not drawn.
#[test]
fn run_when_the_window_is_in_use_should_select_and_copy_all_of_a_long_text() {
    // Arrange
    let (shell, _output) = OutputWindowShell::with_lines(numbered(3_000)).expect("the shell can be set up");

    // Act
    shell.run("edit.select-all", &[]);
    shell.run("edit.copy", &[]);

    // Assert
    let expected: Vec<String> = (0..3_000).map(|index| format!("line {index}")).collect();
    let copied = shell.clipboard();
    assert_eq!(copied.lines().count(), expected.len());
    assert_eq!(copied, expected.join("\n"));
}

/// Covers OUTPUT-030: the keys of the editor move the caret, and what they go to is in view.
#[test]
fn press_when_keys_move_the_caret_should_go_where_they_go_in_the_editor() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(words().into_iter().chain(numbered(500))).expect("the shell can be set up");
    let cases = [
        ("ctrl-home", (0, 0)),
        ("right", (0, 1)),
        ("ctrl-right", (0, 6)),
        ("end", (0, 16)),
        ("right", (1, 0)),
        ("left", (0, 16)),
        ("home", (0, 0)),
        ("down", (1, 0)),
        ("ctrl-right", (1, 4)),
        ("ctrl-left", (1, 0)),
        ("up", (0, 0)),
        ("ctrl-end", (502, 8)),
        ("up", (501, 8)),
        ("ctrl-home", (0, 0)),
    ];

    for (step, (keys, expected)) in cases.into_iter().enumerate() {
        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.caret(), Some(expected), "step {step}, keys: {keys}");
        assert!(shell.wholly_visible_lines().contains(&expected.0), "step {step}, keys: {keys}: the caret is not in view");
    }
}

/// Covers OUTPUT-030: a page is about what is visible, and goes back as far as it went.
#[test]
fn press_when_page_keys_are_pressed_should_move_by_what_is_visible() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(500)).expect("the shell can be set up");
    shell.press("ctrl-home");
    let visible_count = shell.wholly_visible_lines().len();

    // Act
    shell.press("pagedown");
    let (down, _) = shell.caret().expect("there is a caret");
    shell.press("pageup");

    // Assert
    assert!(down > visible_count / 2 && down <= visible_count + 1, "a page is {down} lines, while {visible_count} are visible");
    assert_eq!(shell.caret(), Some((0, 0)));
}

/// Covers OUTPUT-030 and THEMEDARK-210: the fill of selected text is drawn exactly where text is selected.
#[test]
fn render_when_text_is_selected_should_fill_exactly_the_selection() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");

    // Act
    shell.drag((0, 6), (0, 10));

    // Assert
    let (selected, fill) = (shell.color(|theme| theme.colors.selection_fill), shell.color(|theme| theme.colors.output_fill));
    for (place, expected) in [((0, 4), fill), ((0, 6), selected), ((0, 9), selected), ((0, 11), fill), ((1, 6), fill)] {
        let position = shell.point_in(place);
        assert_eq!(shell.color_at(position), Some(expected), "place: {place:?}");
    }
}

/// Covers OUTPUT-030: the caret blinks while the window has the focus, and is not there while it has not.
#[test]
fn render_when_the_window_has_the_focus_should_show_a_blinking_caret() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");
    shell.click_text((0, 3), Modifiers::none());
    let watch = |watched: &mut OutputWindowShell| -> Vec<bool> {
        (0..30)
            .map(|_| {
                watched.context.executor().advance_clock(Duration::from_millis(100));
                watched.window.run_until_parked();
                watched.is_caret_painted()
            })
            .collect()
    };

    // Act
    let with_focus = watch(&mut shell);
    shell.window.update(Window::blur);
    shell.window.run_until_parked();
    let without_focus = watch(&mut shell);

    // Assert
    assert!(with_focus.contains(&true), "with the focus: {with_focus:?}");
    assert_eq!(
        with_focus.contains(&false),
        caret_blink_interval().is_some(),
        "the caret blinks unless the user of this computer turned that off: {with_focus:?}"
    );
    assert!(!without_focus.contains(&true), "without the focus: {without_focus:?}");
}

/// Covers OUTPUT-031 and BUILDBASE-040: the rows, and which can be chosen on a line with a place and on one without.
#[test]
fn context_menu_when_opened_should_list_its_rows_and_follow_the_line_that_was_clicked() {
    for (line, has_place) in [(0, false), (1, true)] {
        // Arrange
        let entries = [plain("a plain line"), message("a.cs(3,5): error CS0103: broken", Severity::Error, Path::new("/shop/a.cs"), 3, Some(5))];
        let (mut shell, _output) = OutputWindowShell::with_lines(entries).expect("the shell can be set up");
        let was_open = shell.field("isContextMenuOpen");

        // Act
        shell.right_click_text((line, 4));

        // Assert
        assert_eq!((was_open, shell.field("isContextMenuOpen")), (json!(false), json!(true)), "line {line}");
        assert_eq!(shell.caret(), Some((line, 4)), "a right-click moves the caret");
        let menu = shell.field("contextMenu");
        let rows: Vec<String> =
            menu.as_array().into_iter().flatten().map(|row| row.get("label").and_then(Value::as_str).unwrap_or_default().to_owned()).collect();
        let labels = ["Copy", "Select All", "", "Find Message in Code", "Go to Previous Message", "Go to Next Message", "", "Clear All", "Word Wrap"];
        assert_eq!(rows, labels, "line {line}");
        let shortcuts = [0, 1].map(|index| menu.get(index).and_then(|row| row.get("shortcut")).cloned().unwrap_or_default());
        assert_eq!(shortcuts, [json!("Ctrl+C"), json!("Ctrl+A")], "line {line}");
        assert_eq!(entry_of(&menu, "output.go-to-message").get("isEnabled"), Some(&json!(has_place)), "line {line}");
        for later in ["output.previous-message", "output.next-message", "output.clear", "output.toggle-word-wrap"] {
            assert_eq!(entry_of(&menu, later).get("isImplemented"), Some(&json!(false)), "line {line}: {later}");
        }
    }
}

/// Covers OUTPUT-031: Select All and Copy of the menu act on the window the menu was opened in. A right-click on selected text keeps the selection, so that the
/// menu can copy it.
#[test]
fn context_menu_when_its_rows_are_clicked_should_select_and_copy() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(words()).expect("the shell can be set up");
    shell.right_click_text((0, 1));

    // Act
    shell.click("menu-0-row-1");
    let is_open = shell.field("isContextMenuOpen");
    shell.right_click_text((1, 1));
    shell.click("menu-0-row-0");

    // Assert
    assert_eq!(is_open, json!(false));
    assert_eq!(shell.clipboard(), "alpha beta gamma\none two\nrestored all packages");
}

/// Covers OUTPUT-031 and CTXMENU-010: Shift+F10 and the menu key open the context menu below the caret, which is scrolled into view first and stays where it is
/// in the text. With other keys held none opens.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_stand_below_the_caret() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines(numbered(300)).expect("the shell can be set up");
        shell.press("ctrl-home down");
        shell.turn_wheel(-100.0);
        let was_in_view = shell.wholly_visible_lines().contains(&1);
        shell.press("ctrl-shift-f10 alt-menu");
        let with_other_keys = shell.field("isContextMenuOpen");

        // Act
        shell.press(key);

        // Assert
        assert_eq!((was_in_view, with_other_keys, shell.field("isContextMenuOpen")), (false, json!(false), json!(true)), "case: {key}");
        assert_eq!(shell.caret(), Some((1, 0)), "case: {key}");
        assert!(shell.wholly_visible_lines().contains(&1), "case: {key}: the line with the caret is not in view");
        let (row, menu) = (shell.row(1).expect("the line is drawn"), shell.bounds("menu-0"));
        assert!((menu.top() - row.bottom()).abs() < px(2.0), "case: {key}: {menu:?} is not below {row:?}");
    }
}
