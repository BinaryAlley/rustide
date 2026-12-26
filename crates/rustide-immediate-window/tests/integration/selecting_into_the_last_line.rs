//! Integration tests for a selection that begins above the last line and ends in it, or at its very start (IMMEDIATE-008).

use crate::immediate_shell::ImmediateShell;

/// The keys that select from the start of the sheet, which has two lines above the last one, down to the start of the last line, and those that select the
/// same upwards.
const BOTH_WAYS: [&str; 2] = ["ctrl-home shift-down shift-down", "home shift-up shift-up"];

/// Covers IMMEDIATE-008: a selection that ends at the very start of the last line has nothing of it. Deleting and Cut then do nothing, and typed or pasted
/// text goes to that start, whichever end the caret is at. Nothing above changes.
#[test]
fn changing_when_the_selection_ends_at_the_start_of_the_last_line_should_remove_nothing() {
    let changes = [
        ("delete", "beta"),
        ("backspace", "beta"),
        ("ctrl-delete", "beta"),
        ("ctrl-backspace", "beta"),
        ("ctrl-x", "beta"),
        ("g", "gbeta"),
        ("ctrl-v", "COPIEDbeta"),
    ];
    let mut wrong = Vec::new();
    for selecting in BOTH_WAYS {
        for (change, expected) in changes {
            // Arrange
            let (mut shell, _program) = ImmediateShell::paused().expect("the program pauses");
            let mut window = shell.open_window();
            shell.enter("depth");
            shell.run("immediate.set-last-line", &[("text", "beta")]);
            let before = shell.lines();
            window.simulate_keystrokes(selecting);
            shell.run("immediate.copy", &[]);
            let selected = shell.clipboard();
            shell.set_clipboard("COPIED");

            // Act
            if change == "g" {
                window.simulate_input(change);
            } else {
                window.simulate_keystrokes(change);
            }

            // Assert
            assert_eq!(selected, "depth\n4\n", "{selecting}");
            assert_eq!((shell.lines(), shell.clipboard().as_str()), (before, "COPIED"), "{selecting}, then {change}");
            if shell.last_line() != expected {
                wrong.push((selecting, change, shell.last_line()));
            }
        }
    }
    assert!(wrong.is_empty(), "the last line is wrong after: {wrong:#?}");
}

/// Covers IMMEDIATE-008: of a selection that is only partly in the last line, deleting takes that part away, whichever end the caret is at.
#[test]
fn deleting_when_the_selection_is_partly_in_the_last_line_should_remove_that_part() {
    let mut wrong = Vec::new();
    for selecting in ["ctrl-home shift-down shift-down shift-right", "home right shift-up shift-up"] {
        for change in ["delete", "backspace", "ctrl-delete", "ctrl-backspace", "ctrl-x"] {
            // Arrange
            let (mut shell, _program) = ImmediateShell::paused().expect("the program pauses");
            let mut window = shell.open_window();
            shell.enter("depth");
            shell.run("immediate.set-last-line", &[("text", "beta")]);
            let before = shell.lines();
            window.simulate_keystrokes(selecting);

            // Act
            window.simulate_keystrokes(change);

            // Assert
            assert_eq!(shell.lines(), before, "{selecting}, then {change}");
            if shell.last_line() != "eta" {
                wrong.push((selecting, change, shell.last_line()));
            }
        }
    }
    assert!(wrong.is_empty(), "the last line is wrong after: {wrong:#?}");
}
