//! Integration tests for the commands that change the last line and that select and copy, without a window (IMMEDIATE-008, IMMEDIATE-009, IMMEDIATE-020).

use rustide_commands::CommandOutcome;

use crate::immediate_shell::{ImmediateShell, line};

/// Covers IMMEDIATE-008 and IMMEDIATE-020: the whole sheet is selected and copied, the last line with it, and Cut takes only what is selected in the last line.
/// Copy and Cut are disabled while they have nothing to do.
#[test]
fn copy_when_everything_is_selected_should_copy_the_whole_sheet() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    let of_empty = [shell.is_enabled("immediate.copy"), shell.is_enabled("immediate.cut")];
    shell.enter("depth");
    shell.run("immediate.set-last-line", &[("text", "name")]);

    // Act
    let selected = shell.run("immediate.select-all", &[]);
    let copied = (shell.run("immediate.copy", &[]), shell.clipboard());
    let cut = (shell.run("immediate.cut", &[]), shell.clipboard());

    // Assert
    assert_eq!((of_empty, selected), ([false, false], CommandOutcome::Completed));
    assert_eq!(copied, (CommandOutcome::Completed, "depth\n4\nname".to_owned()));
    assert_eq!(cut, (CommandOutcome::Completed, "name".to_owned()));
    assert_eq!((shell.lines(), shell.last_line()), (vec![line("depth", "input"), line("4", "answer")], String::new()));
}

/// Covers IMMEDIATE-009 and IMMEDIATE-020: one line on the clipboard goes into the last line at the caret and is not run, also with a line break at its end.
#[test]
fn paste_when_the_text_has_one_line_should_put_it_into_the_last_line() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    shell.run("immediate.set-last-line", &[("text", "name")]);

    for (copied, expected) in [(".Length", "name.Length"), (" + 1\r\n", "name.Length + 1"), ("\n", "name.Length + 1"), ("", "name.Length + 1")] {
        shell.set_clipboard(copied);

        // Act
        let outcome = shell.run("immediate.paste", &[]);

        // Assert
        assert_eq!((outcome, shell.last_line().as_str()), (CommandOutcome::Completed, expected), "{copied:?}");
    }
    assert_eq!(shell.lines(), Vec::new());
}

/// Covers IMMEDIATE-020: the text of the last line is replaced, and emptied also when it is empty already.
#[test]
fn clear_last_line_when_it_is_empty_or_not_should_leave_it_empty() {
    // Arrange
    let shell = ImmediateShell::new().expect("the shell can be set up");
    let texts = ["depth", "name"].map(|text| {
        shell.run("immediate.set-last-line", &[("text", text)]);
        shell.last_line()
    });

    for case in ["with a text", "without one"] {
        // Act
        let outcome = shell.run("immediate.clear-last-line", &[]);

        // Assert
        assert_eq!((outcome, shell.last_line()), (CommandOutcome::Completed, String::new()), "{case}");
    }
    assert_eq!(texts, ["depth", "name"]);
}
