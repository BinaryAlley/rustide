//! Integration tests for the numbers of warnings and errors at the right end of the status line, and for the command that a click on them runs (TESTEXP-004).

use std::{cell::Cell, rc::Rc};

use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler, OutputService};
use serde_json::json;

use crate::{
    running_tests::shell_with_found_tests,
    test_explorer_shell::{TestExplorerShell, bounds_of},
};

/// The command that shows the output of the tests.
const SHOW_OUTPUT: &str = "test.show-output";

/// Adds a command that stands for the one that shows the Output window, and returns how often it ran.
///
/// # Errors
///
/// Returns why the command could not be registered.
fn add_output_window(shell: &TestExplorerShell) -> Result<Rc<Cell<usize>>, String> {
    let shown_count: Rc<Cell<usize>> = Rc::default();
    let counted = Rc::clone(&shown_count);
    let show: CommandHandler = Rc::new(move |_, _| {
        counted.set(counted.get().saturating_add(1));
        Ok(())
    });
    shell
        .context
        .update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("view.output"), "Output"), Some(show)))
        .map_err(|error| error.to_string())?;
    Ok(shown_count)
}

/// Covers TESTEXP-004: the command chooses the output of the tests and shows the Output window.
#[test]
fn show_output_when_tests_were_found_should_choose_their_output_and_show_the_window() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let shown_count = add_output_window(&shell).expect("nothing else shows the Output window");
    shell.context.update(|app| OutputService::register(app, "Build").map(drop)).expect("nothing else has the name");
    let is_other_chosen = shell.context.update(|app| OutputService::choose(app, "Build"));

    // Act
    let outcome = shell.run(SHOW_OUTPUT, &[]);

    // Assert
    assert!(is_other_chosen);
    assert_eq!((outcome, shown_count.get()), (CommandOutcome::Completed, 1));
    assert_eq!(shell.state("output.text").get("selected"), Some(&json!("Tests")));
}

/// Covers TESTEXP-004: before tests were looked for or run there is no output of them. The command says so and shows no window.
#[test]
fn show_output_when_no_tests_were_looked_for_should_fail_and_show_nothing() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let shown_count = add_output_window(&shell).expect("nothing else shows the Output window");

    // Act
    let outcome = shell.run(SHOW_OUTPUT, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.ends_with('.')), "{outcome:?}");
    assert_eq!(shown_count.get(), 0);
}

/// Covers TESTEXP-004: the glyph of a warning and that of an error stand in the status line, the warning's first.
#[test]
fn window_when_it_is_drawn_should_have_the_glyphs_of_a_warning_and_an_error_in_the_status_line() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();
    let mut window = shell.open_window();

    // Act
    let [line, warning, error] = ["test-explorer-status-line", "icon-warning", "icon-error"].map(|name| bounds_of(&mut window, name));

    // Assert
    assert!(line.contains(&warning.center()) && line.contains(&error.center()), "{line:?}, {warning:?}, {error:?}");
    assert!(warning.right() < error.left(), "{warning:?}, {error:?}");
}
