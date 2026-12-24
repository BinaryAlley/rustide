//! Integration tests for deleting, disabling and enabling all breakpoints (BREAKPOINT-005, BREAKPOINT-054, BREAKPOINT-057).

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::breakpoints_shell::BreakpointsShell;

/// Deletes all breakpoints.
const DELETE_ALL: &str = "debug.delete-all-breakpoints";
/// Switches all breakpoints off.
const DISABLE_ALL: &str = "debug.disable-all-breakpoints";
/// Switches all breakpoints on.
const ENABLE_ALL: &str = "debug.enable-all-breakpoints";

/// Returns the shell with breakpoints on the lines 5 and 7.
fn shell_with_two() -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    for line in [5, 7] {
        shell.run_at("debug.set-breakpoint", &shell.cart(), line);
    }
    Ok(shell)
}

/// Covers BREAKPOINT-005: Delete All asks, No leaves everything and Yes deletes them.
#[test]
fn delete_all_when_run_should_ask_first() {
    // Arrange
    let shell = shell_with_two().expect("the shell can be set up");

    for (answer, left) in [("no", 2), ("yes", 0)] {
        // Act
        let outcome = shell.run(DELETE_ALL, &[]);
        let while_asking = shell.lines().len();
        let CommandOutcome::Asked { question } = &outcome else { panic!("{outcome:?}") };
        shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]);

        // Assert
        assert_eq!(while_asking, 2);
        assert_eq!(shell.lines().len(), left, "answer: {answer}");
    }
}

/// Covers BREAKPOINT-057: with the setting off, Delete All asks nothing.
#[test]
fn delete_all_when_the_user_wants_no_question_should_delete_at_once() {
    // Arrange
    let shell = shell_with_two().expect("the shell can be set up");
    shell.choose_setting("debug.ask-before-deleting-all-breakpoints", json!(false));

    // Act
    let outcome = shell.run(DELETE_ALL, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.lines(), []);
}

/// Covers BREAKPOINT-005: Disable All becomes Enable All when all are disabled, and without breakpoints neither has a row and Delete All is dimmed.
#[test]
fn disable_all_and_enable_all_when_run_should_take_each_others_place() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let rows = || (shell.offers(DISABLE_ALL).1, shell.offers(ENABLE_ALL).1);
    let without = (rows(), shell.offers(DELETE_ALL).0);
    for line in [5, 7] {
        shell.run_at("debug.set-breakpoint", &shell.cart(), line);
    }
    shell.run_at("debug.disable-breakpoint", &shell.cart(), 5);

    // Act
    let mixed = (rows(), shell.offers(DELETE_ALL).0);
    shell.run(DISABLE_ALL, &[]);
    let disabled = (rows(), shell.lines());
    shell.run(ENABLE_ALL, &[]);
    let enabled = (rows(), shell.lines());

    // Assert
    assert_eq!(without, ((false, false), false));
    assert_eq!(mixed, ((true, false), true));
    assert_eq!(disabled, ((false, true), vec![(5, false), (7, false)]));
    assert_eq!(enabled, ((true, false), vec![(5, true), (7, true)]));
}
