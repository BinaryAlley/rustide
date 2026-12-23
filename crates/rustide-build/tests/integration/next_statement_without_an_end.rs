//! Behavior tests for a debugger that does not tell where the next statement ends (specs/debugger/running-and-stepping.md, DEBUGRUN-044 and DEBUGRUN-045): the
//! Debug Adapter Protocol lets it leave out the end of a frame.

use serde_json::json;

use crate::debugging_shell::DebuggingShell;

/// Covers DEBUGRUN-044 and DEBUGRUN-045: a frame has no `endLine` and no `endColumn`. The session goes on, and the state tells the place without an end.
///
/// What is wrong: the end is required, so the answer counts as no message of the protocol, and the session is ended together with the program.
#[test]
fn pause_when_the_debugger_leaves_out_the_end_of_the_statement_should_tell_the_place_without_an_end() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let path = debugging.shell.path_of("Cart.cs");
    let source = json!({"name": "Cart.cs", "path": path.to_string_lossy()});
    debugging.fake_adapter.set_frames(vec![json!({"id": 10, "name": "Cart.Total()", "line": 3, "column": 5, "moduleId": "m", "source": source})]);
    let program = debugging.start_running().expect("the program runs");

    // Act
    program.pause("breakpoint");
    let is_told = debugging.shell.wait_until_shown(|waiting| waiting.state("debug.next-statement").get("line").is_some());

    // Assert
    let statement = debugging.shell.state("debug.next-statement");
    assert!(is_told, "the place is not told: {statement}, the session is {}", debugging.session());
    assert_eq!((statement.get("line"), statement.get("column")), (Some(&json!(3)), Some(&json!(5))));
    assert_eq!((statement.get("endLine"), statement.get("endColumn")), (None, None));
    assert_eq!(debugging.session().get("state"), Some(&json!("paused")));
}
