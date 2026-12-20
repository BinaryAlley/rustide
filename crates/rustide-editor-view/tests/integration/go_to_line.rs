//! Integration tests for going to a line by its number, at once and with the dialog (specs/editor/go-to-line.md): first by command, as automation uses it, then
//! with the keys and buttons of the dialog in a window.

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::{CommandAvailability, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// The command that goes to a line, or opens the dialog.
const GO_TO_LINE: &str = "edit.go-to-line";

/// The command that puts text in the dialog's box.
const SET_LINE: &str = "edit.set-line-to-go-to";

/// The command behind OK.
const CONFIRM: &str = "edit.confirm-go-to-line";

/// The command behind Cancel.
const CANCEL: &str = "edit.cancel-go-to-line";

/// Returns the dialog of the active document in `fixture`, as automation reads it, or text when the state says nothing about it.
fn dialog_state(fixture: &EditorFixture) -> Value {
    fixture.state().get("goToLine").cloned().unwrap_or_else(|| json!("missing"))
}

/// Returns the line and the character of the caret in `fixture`, counted from 1.
fn caret(fixture: &EditorFixture) -> Option<(u64, u64)> {
    let state = fixture.state();
    let part = |name: &str| state.get("caret")?.get(name)?.as_u64();
    Some((part("line")?, part("character")?))
}

/// Presses `keys` in the main window of `shell` and returns the dialog's window, if there is one then.
fn press_and_find_dialog(shell: &mut SurfaceShell, keys: &str) -> Option<VisualTestContext> {
    shell.window.simulate_keystrokes(keys);
    shell.window.run_until_parked();
    let main = shell.window.update(|window, _| window.window_handle());
    let handle = shell.fixture.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &shell.fixture.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element `selector` of `window`. A missing element is clicked nowhere, and the test then misses what the click does.
fn click(window: &mut VisualTestContext, selector: &'static str) {
    if let Some(bounds) = window.debug_bounds(selector) {
        window.simulate_click(bounds.center(), Modifiers::none());
    }
    window.run_until_parked();
}

/// Returns how many windows `shell` has.
fn window_count(shell: &SurfaceShell) -> usize {
    shell.fixture.context.windows().len()
}

/// Covers GOTOLINE-001.
#[test]
fn go_to_line_when_registered_should_be_available_only_with_a_text_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let command = fixture.command(GO_TO_LINE).expect("the command is registered");
    let is_enabled = || fixture.context.read(|app| CommandDispatcher::is_enabled(app, command.id));
    let before = is_enabled();
    let refused = fixture.run(GO_TO_LINE, &[]);

    // Act
    fixture.open("notes.txt", "one\ntwo").expect("the file can be opened");

    // Assert
    assert_eq!(command.label, "Go To Line...");
    assert_eq!(command.shortcut, Some("Ctrl+G"));
    assert_eq!(command.availability, CommandAvailability::Available);
    assert!(!before && is_enabled());
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
}

/// Covers GOTOLINE-003, GOTOLINE-004 and GOTOLINE-005.
#[test]
fn go_to_line_when_a_line_is_given_should_put_the_caret_at_its_beginning_without_a_dialog() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one\n  two\nthree\nfour").expect("the file can be opened");
    let cases = [("2", (2, 1)), (" 3 ", (3, 1)), ("1", (1, 1)), ("4", (4, 1)), ("5", (4, 1)), ("007", (4, 1)), ("99999999999999999999999999999999", (4, 1))];

    for (line, expected) in cases {
        fixture.run("edit.select-all", &[]);

        // Act
        let outcome = fixture.run(GO_TO_LINE, &[("line", line)]);

        // Assert
        let (anchor, head) = fixture.selection();
        assert_eq!(outcome, CommandOutcome::Completed, "case: {line}");
        assert_eq!(caret(&fixture), Some(expected), "case: {line}");
        assert_eq!(anchor, head, "case: {line}");
        assert_eq!(dialog_state(&fixture), Value::Null, "case: {line}");
    }
}

/// Covers GOTOLINE-005.
#[test]
fn go_to_line_when_the_line_is_no_number_should_fail_and_move_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one\ntwo\nthree").expect("the file can be opened");
    fixture.run(GO_TO_LINE, &[("line", "2")]);

    for line in ["", "  ", "0", "000", "-1", "+1", "1.5", "2 3", "two", "0x2", "\u{662}", "1\0"] {
        // Act
        let outcome = fixture.run(GO_TO_LINE, &[("line", line)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {line:?}: {outcome:?}");
        assert_eq!(caret(&fixture), Some((2, 1)), "case: {line:?}");
    }
}

/// Covers GOTOLINE-002 and GOTOLINE-003: the dialog works for automation without a window.
#[test]
fn go_to_line_when_no_line_is_given_should_ask_for_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one\ntwo\nthree\n").expect("the file can be opened");
    fixture.run(GO_TO_LINE, &[("line", "2")]);
    let before = dialog_state(&fixture);

    // Act
    let outcome = fixture.run(GO_TO_LINE, &[]);

    // Assert
    let opened = dialog_state(&fixture);
    fixture.run(SET_LINE, &[("text", "x")]);
    let wrong = dialog_state(&fixture);
    let refused = fixture.run(CONFIRM, &[]);
    let after_refusal = dialog_state(&fixture);
    fixture.run(SET_LINE, &[("text", " 3 ")]);
    let caret_before = caret(&fixture);
    let confirmed = fixture.run(CONFIRM, &[]);
    assert_eq!(before, Value::Null);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(opened, json!({ "text": "2", "lineCount": 4, "isOkEnabled": true }));
    assert_eq!(wrong, json!({ "text": "x", "lineCount": 4, "isOkEnabled": false }));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(after_refusal, wrong, "the dialog stays open");
    assert_eq!(caret_before, Some((2, 1)));
    assert_eq!(confirmed, CommandOutcome::Completed);
    assert_eq!(caret(&fixture), Some((3, 1)));
    assert_eq!(dialog_state(&fixture), Value::Null);
}

/// Covers GOTOLINE-003.
#[test]
fn cancel_go_to_line_when_the_dialog_is_open_should_close_it_and_move_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one\ntwo\nthree\n").expect("the file can be opened");
    fixture.run("edit.select-all", &[]);
    let selected = fixture.selection();
    fixture.run(GO_TO_LINE, &[]);
    fixture.run(SET_LINE, &[("text", "1")]);

    // Act
    let outcome = fixture.run(CANCEL, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(dialog_state(&fixture), Value::Null);
    assert_eq!(fixture.selection(), selected);
    for id in [CANCEL, CONFIRM, SET_LINE] {
        let without_dialog = fixture.run(id, &[("text", "1")]);
        assert!(matches!(without_dialog, CommandOutcome::Failed { .. }), "{id}: {without_dialog:?}");
    }
}

/// Covers GOTOLINE-004.
#[test]
fn go_to_line_when_a_collapsed_region_hides_the_line_should_open_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Crate.cs", "class Crate\n{\n    void Lift()\n    {\n        return;\n    }\n}\n").expect("the file can be opened");
    fixture.wait_for_structure();
    fixture.run("edit.toggle-all-outlining", &[]);
    let collapsed = || fixture.state()["regions"].as_array().map(|all| all.iter().filter(|one| one["isCollapsed"] == true).count());
    let before = collapsed();

    // Act
    fixture.run(GO_TO_LINE, &[("line", "5")]);

    // Assert
    assert!(before > Some(0), "something is collapsed: {}", fixture.state()["regions"]);
    assert_eq!(collapsed(), Some(0));
    assert_eq!(caret(&fixture), Some((5, 1)));
}

/// Covers GOTOLINE-004: Back.
#[test]
fn navigate_backward_when_a_line_was_gone_to_should_return_to_where_the_caret_was() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(60)).expect("the file can be opened");
    fixture.run(GO_TO_LINE, &[("line", "20")]);
    fixture.run(GO_TO_LINE, &[("line", "50")]);

    // Act
    let outcome = fixture.run("view.navigate-backward", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(caret(&fixture), Some((20, 1)));
}

/// Covers GOTOLINE-004: a line out of view comes into the middle, one in view leaves the view where it is.
#[test]
fn go_to_line_when_the_line_is_out_of_view_should_show_it_in_the_middle() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(900)).expect("the window can be opened");
    let (_, last) = shell.lines_in_view();
    let near = (last / 2).to_string();

    for line in [500_u64, 200] {
        // Act
        shell.run(GO_TO_LINE, &[("line", &line.to_string())]);

        // Assert
        let (first_shown, last_shown) = shell.lines_in_view();
        let (above, below) = (line.saturating_sub(first_shown), last_shown.saturating_sub(line));
        assert!(above > 2 && above.abs_diff(below) <= 2, "{line} in {first_shown} to {last_shown}");
    }
    shell.run(GO_TO_LINE, &[("line", "1")]);
    shell.run(GO_TO_LINE, &[("line", &near)]);
    assert_eq!(shell.lines_in_view().0, 1);
}

/// Covers GOTOLINE-001, GOTOLINE-002, GOTOLINE-003 and GOTOLINE-004: the number is selected, so typing replaces it.
#[test]
fn go_to_line_when_its_keys_are_pressed_should_open_a_window_that_takes_the_number() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(60)).expect("the window can be opened");
    shell.run(GO_TO_LINE, &[("line", "7")]);

    // Act
    let mut dialog = press_and_find_dialog(&mut shell, "ctrl-g").expect("the dialog has a window");

    // Assert
    let opened = dialog_state(&shell.fixture);
    let (label, field) = (dialog.debug_bounds("go-to-line-label"), dialog.debug_bounds("dialog-text-box"));
    let (ok, cancel) = (dialog.debug_bounds("dialog-button-OK"), dialog.debug_bounds("dialog-button-Cancel"));
    dialog.simulate_input("40");
    dialog.run_until_parked();
    let typed = dialog_state(&shell.fixture);
    dialog.simulate_keystrokes("enter");
    shell.draw();
    assert_eq!(opened, json!({ "text": "7", "lineCount": 61, "isOkEnabled": true }));
    assert_eq!(typed.get("text"), Some(&json!("40")));
    assert_eq!(window_count(&shell), 1);
    assert_eq!(caret(&shell.fixture), Some((40, 1)));
    let (label, field, ok, cancel) = (label.expect("a label"), field.expect("a box"), ok.expect("an OK button"), cancel.expect("a Cancel button"));
    assert!(label.bottom() <= field.top() && field.bottom() < ok.top());
    assert!(ok.right() < cancel.left() && cancel.right() == field.right());
    shell.window.simulate_input("typed ");
    shell.draw();
    assert!(shell.fixture.text().contains("\ntyped line 40\n"), "the text has the focus");
}

/// Covers GOTOLINE-003.
#[test]
fn go_to_line_when_its_buttons_and_escape_are_used_should_confirm_or_give_up() {
    // Arrange
    type Press = fn(&mut VisualTestContext);
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(60)).expect("the window can be opened");
    let cases: [(&str, &str, Press, Option<u64>); 6] = [
        ("OK", "30", |dialog| click(dialog, "dialog-button-OK"), Some(30)),
        ("Cancel", "20", |dialog| click(dialog, "dialog-button-Cancel"), Some(30)),
        ("Escape", "20", |dialog| dialog.simulate_keystrokes("escape"), Some(30)),
        ("the close button", "20", |dialog| click(dialog, "dialog-close"), Some(30)),
        ("Tab to Cancel", "20", |dialog| dialog.simulate_keystrokes("tab tab enter"), Some(30)),
        ("Tab to OK", "999", |dialog| dialog.simulate_keystrokes("tab enter"), Some(61)),
    ];

    for (case, text, press, expected) in cases {
        let mut dialog = press_and_find_dialog(&mut shell, "ctrl-g").expect("the dialog has a window");
        dialog.simulate_input(text);

        // Act
        press(&mut dialog);

        // Assert
        shell.draw();
        assert_eq!(window_count(&shell), 1, "case: {case}");
        assert_eq!(caret(&shell.fixture).map(|place| place.0), expected, "case: {case}");
    }
}

/// Covers GOTOLINE-003: OK and Enter do nothing while the box has no line number.
#[test]
fn confirm_go_to_line_when_the_box_has_no_number_should_leave_the_dialog_open() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(60)).expect("the window can be opened");
    let mut dialog = press_and_find_dialog(&mut shell, "ctrl-g").expect("the dialog has a window");
    dialog.simulate_input("0");
    assert!(dialog.debug_bounds("dialog-button-OK").is_some(), "there is a button to click");

    // Act
    dialog.simulate_keystrokes("enter");
    click(&mut dialog, "dialog-button-OK");

    // Assert
    shell.draw();
    assert_eq!(dialog_state(&shell.fixture), json!({ "text": "0", "lineCount": 61, "isOkEnabled": false }));
    assert_eq!(window_count(&shell), 2);
    assert_eq!(caret(&shell.fixture), Some((1, 1)));
}

/// Covers GOTOLINE-002: there is one dialog, and it goes with its document.
#[test]
fn go_to_line_when_the_document_is_closed_should_close_the_dialog() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(60)).expect("the window can be opened");
    press_and_find_dialog(&mut shell, "ctrl-g").expect("the dialog has a window");
    shell.run(GO_TO_LINE, &[]);
    let opened_twice = window_count(&shell);

    // Act
    shell.run("window.close-document", &[]);

    // Assert
    assert_eq!(opened_twice, 2);
    assert_eq!(shell.fixture.active_path(), None);
    assert_eq!(window_count(&shell), 1);
}

/// Covers EDITOR-037: the caret's line in the scroll bar is at the middle of the thumb after going to a line out of view, in a long text too.
#[test]
fn go_to_line_when_the_line_comes_into_the_middle_should_show_it_at_the_middle_of_the_thumb() {
    for (lines, line) in [(820, "590"), (6_000, "1500"), (6_000, "5200")] {
        // Arrange
        let mut shell = SurfaceShell::new("Shop.txt", &numbered_lines(lines)).expect("the window opens");

        // Act
        shell.run(GO_TO_LINE, &[("line", line)]);

        // Assert
        let case = format!("line {line} of {lines}");
        let mark = shell.painted(|colors| colors.scroll_bar_caret_mark).into_iter().map(|quad| quad.bounds).max_by(|one, other| one.left().cmp(&other.left()));
        let mark = mark.expect("the caret's line is in the scroll bar");
        let thumbs = shell.painted(|colors| colors.scroll_bar_thumb);
        let thumb = thumbs.iter().map(|quad| quad.bounds).find(|bounds| mark.left() <= bounds.left() && bounds.right() <= mark.right());
        let thumb = thumb.expect("the thumb is in the scroll bar");
        let distance = (mark.center().y - thumb.center().y).as_f32().abs();
        assert!(distance <= 3.0, "{case}: {distance} from the middle of {thumb:?}");
    }
}
