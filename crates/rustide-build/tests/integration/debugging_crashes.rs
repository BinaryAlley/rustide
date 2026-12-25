//! Integration tests for a program that an unhandled exception ends under the debugger: what the start of it tells (DEBUGRUN-063, DEBUGRUN-077).

use serde_json::json;

use crate::debugging_shell::{CONTINUE, DebuggingShell};

/// Covers DEBUGRUN-063 and DEBUGRUN-077: after Continue at an unhandled exception the start has ended without an exit code when the debugger says 0, which it
/// says of every such program, and with any other code.
#[test]
fn start_when_an_unhandled_exception_ends_the_program_should_have_no_exit_code_of_zero() {
    for (told_code, expected) in [(0, None), (3, Some(json!(3)))] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        debugging.fake_adapter.set_exception(json!({
            "breakMode": "unhandled", "description": "An unhandled exception", "exceptionId": "CLR/Shop.EmptyCartException",
            "details": {
                "evaluateName": "$exception", "formattedDescription": "**Shop.EmptyCartException**", "fullTypeName": "Shop.EmptyCartException",
                "message": "the cart is empty", "source": "Shop.App", "stackTrace": "", "typeName": "EmptyCartException"
            },
        }));
        let program = debugging.start_running().expect("the program runs");
        program.pause("exception");
        let has_paused = debugging.wait_for_pause(1);
        debugging.shell.settle();
        debugging.shell.run(CONTINUE);
        let has_run_on = debugging.wait_for_session("running");

        // Act
        program.exit(told_code);
        let has_ended = debugging.wait_for_start("ended");

        // Assert
        assert!(has_paused && has_run_on && has_ended, "code {told_code}: {}", debugging.newest_start());
        assert_eq!(debugging.newest_start().get("exitCode"), expected.as_ref(), "code {told_code}: {}", debugging.newest_start());
    }
}
