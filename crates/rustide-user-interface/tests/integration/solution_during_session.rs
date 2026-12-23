//! Integration tests for keeping the open solution during a debugging session (DEBUGRUN-080), with a command that a feature brings.

use std::{cell::Cell, rc::Rc};

use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, check_no_program_is_debugged, keep_solution_during_session};

use crate::debug_service::DebuggedShell;

/// A command that a feature brings and that puts another solution in the place of the open one.
const OPEN_ANOTHER: &str = "test.open-another-solution";

/// Covers DEBUGRUN-080 for a command that is not the shell's own: it is not enabled while a program is being debugged and fails with the reason without doing
/// anything, and it works again once the session has ended.
#[test]
fn keep_solution_during_session_when_a_feature_uses_it_should_hold_its_command_back_until_the_session_has_ended() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    let id = CommandId::new(OPEN_ANOTHER);
    debugged.shell.context.update(|app| {
        let handler = Rc::new(move |_: &_, _: &mut _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, "Open Another Solution"), Some(handler)).expect("the id is new");
        keep_solution_during_session(app, id);
    });
    let look = || {
        let is_enabled = debugged.shell.context.read(|app| CommandDispatcher::is_enabled(app, id));
        (is_enabled, debugged.shell.context.read(check_no_program_is_debugged).is_ok(), debugged.shell.run(OPEN_ANOTHER, &[]), runs.get())
    };
    let before = look();
    let program = debugged.begin_running(1).expect("the program runs");

    // Act
    let during = look();
    program.exit(0);
    let has_ended = debugged.wait_for_state("stopped");

    // Assert
    assert_eq!(before, (true, true, CommandOutcome::Completed, 1));
    assert_eq!((during.0, during.1, during.3), (false, false, 1));
    assert!(matches!(&during.2, CommandOutcome::Failed { message } if message.contains("is being debugged")), "{:?}", during.2);
    assert!(has_ended, "the session goes on: {}", debugged.session());
    assert_eq!(look(), (true, true, CommandOutcome::Completed, 2));
}
