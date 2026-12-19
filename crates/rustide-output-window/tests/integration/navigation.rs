//! Integration tests for returning to a line of an output through the navigation history (BUILDBASE-005, NAVHIST-024).

use rustide_workspace::Severity;

use crate::output_window_shell::{OutputWindowShell, message, numbered, plain};

/// Returns the shell with a message in line 2 of the output "Build", whose place was opened, and an output "Tests" with three lines.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_after_opening() -> Result<(OutputWindowShell, rustide_workspace::OutputText), String> {
    let mut shell = OutputWindowShell::new()?;
    let path = shell.write_file("Customer.txt", "one\ntwo\n")?;
    let (builds, tests) = (shell.register("Build")?, shell.register("Tests")?);
    builds.append(numbered(2).chain([message("Customer.txt(2): broken", Severity::Error, &path, 2, None)]).chain(numbered(300)));
    tests.append(numbered(3));
    shell.settle();
    shell.window.run_until_parked();
    shell.press("ctrl-home");
    shell.double_click_text((2, 3));
    shell.wait_for_document();
    Ok((shell, builds))
}

/// Covers BUILDBASE-005: the line is found again in its own output and comes into view, also when the user has gone elsewhere since.
#[test]
fn navigate_backward_when_another_output_was_chosen_should_return_to_the_line_in_its_output() {
    // Arrange
    let (mut shell, builds) = shell_after_opening().expect("the shell can be set up");
    shell.run("output.select-source", &[("name", "Build")]);
    builds.append([plain("one more")]);
    shell.settle();
    for _ in 0..40 {
        shell.turn_wheel(-5.0);
    }
    let scrolled_to = shell.number("firstVisibleLine");
    shell.run("output.select-all", &[]);
    shell.run("output.select-source", &[("name", "Tests")]);

    // Act
    shell.run("view.navigate-backward", &[]);

    // Assert
    assert!(scrolled_to > Some(2), "the line is still in view: {scrolled_to:?}");
    assert_eq!((shell.field("selected"), shell.caret()), (serde_json::json!("Build"), Some((2, 0))));
    assert!(shell.wholly_visible_lines().contains(&2), "the line is not in view");
}

/// Covers BUILDBASE-005: a line that is gone, since the output was emptied, is not mistaken for the one that has its position now.
#[test]
fn navigate_backward_when_the_output_was_emptied_should_leave_the_caret_where_it_is() {
    // Arrange
    let (shell, builds) = shell_after_opening().expect("the shell can be set up");
    drop(builds.clear());
    builds.append(numbered(5));
    shell.settle();
    let before = shell.caret();

    // Act
    shell.run("view.navigate-backward", &[]);

    // Assert
    assert_eq!(shell.caret(), before);
}
