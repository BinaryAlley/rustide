//! Integration tests for what an agent may do with breakpoints (BREAKPOINT-052, BREAKPOINT-054, BREAKPOINT-055).

use std::path::Path;

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Map, Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// An agent that was given no folders of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Covers BREAKPOINT-052 and BREAKPOINT-055: an agent sets a breakpoint in the solution without a permission, and is refused any other file in the same words,
/// whether it exists, has a breakpoint or neither. The state says nothing of what it keeps back.
#[test]
fn commands_when_an_agent_names_a_file_outside_its_folders_should_refuse_it_without_telling_anything() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let (safe, plain) = (shell.files.write("Outside/Safe.cs", CART), shell.files.write("Outside/Plain.cs", CART));
    let missing = shell.files.path("Outside/Missing.cs");
    shell.run_at("debug.set-breakpoint", &safe, 5);
    let run = |id, path: &Path| shell.run_for(AGENT, id, &[("file", &path.to_string_lossy()), ("line", "5")]);

    for command in ["debug.toggle-breakpoint", "debug.set-breakpoint", "debug.remove-breakpoint", "debug.enable-breakpoint", "debug.disable-breakpoint"] {
        // Act
        let refusals = [&safe, &plain, &missing].map(|path| run(command, path));

        // Assert
        let [first, second, third] = &refusals;
        assert!(matches!(first, CommandOutcome::Failed { .. }), "{command}: {first:?}");
        assert_eq!((first, first), (second, third), "{command}");
    }
    let allowed = run("debug.set-breakpoint", &shell.cart());
    let state = shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| StateRegistry::read(agent_app, "debug.breakpoints")));
    let state = state.unwrap_or_default();
    assert_eq!(allowed, CommandOutcome::Completed);
    assert_eq!(state.pointer("/breakpoints/0/line"), Some(&json!(5)));
    assert_eq!(state.get("breakpoints").and_then(Value::as_array).map(Vec::len), Some(1), "state: {state}");
    assert_eq!(state.as_object().map(Map::len), Some(1), "nothing says that there are others: {state}");
    assert_eq!(shell.lines().len(), 2, "the user's breakpoint is untouched");
}

/// Covers BREAKPOINT-054: what changes the breakpoints of every file is refused to an agent without Run Programs, before anything happens.
#[test]
fn changing_all_when_an_agent_has_no_permission_should_be_refused() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);

    for command in ["debug.delete-all-breakpoints", "debug.disable-all-breakpoints", "debug.enable-all-breakpoints"] {
        // Act
        let outcome = shell.run_for(AGENT, command, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Run Programs")), "{command}: {outcome:?}");
        assert_eq!(shell.lines(), [(5, true)], "{command}");
    }
}
