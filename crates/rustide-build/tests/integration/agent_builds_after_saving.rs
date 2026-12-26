//! Behavior tests for an agent's build whose files are still being saved when the user switches something off (specs/options/mcp-page.md, MCPOPTIONS-066 with
//! MCPOPTIONS-041; specs/build/building.md, BUILD-020 and BUILD-074).

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::build_shell::{BUILD_SOLUTION, BuildShell};

/// Has `origin` build the solution, which first saves the files, with MCP and Run Programs switched on by the user.
fn start_build_of(shell: &BuildShell, origin: CommandOrigin) -> CommandOutcome {
    let outcome = shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
        CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(BUILD_SOLUTION), &CommandArguments::default(), origin_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Covers MCPOPTIONS-066 with BUILD-020 and BUILD-074: whether an agent may build is asked again when its files are saved, right before the process starts.
/// When Run Programs or MCP itself is off by then, no process starts, and the build says that it was not started and why. The file stays saved.
#[test]
fn build_solution_when_the_user_switches_something_off_while_the_files_of_an_agent_are_saved_should_not_start() {
    for (is_mcp, expected_reason) in [(false, RUN_PROGRAMS.name), (true, "MCP was switched off meanwhile")] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let (_path, saved) = shell.open_changed_document("Customer.cs");
        let outcome = start_build_of(&shell, CommandOrigin::Agent(None));

        // Act
        shell.context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]) });
        saved.try_send(Ok(())).expect("the document waits");
        shell.settle();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "MCP is off: {is_mcp}: {outcome:?}");
        assert!(shell.host.try_next_start().is_none(), "MCP is off: {is_mcp}: a process was started");
        let current = shell.current();
        assert_eq!(current.get("state"), Some(&json!("notStarted")), "MCP is off: {is_mcp}: {current}");
        let reason = current.get("reason").and_then(Value::as_str).unwrap_or_default();
        assert!(reason.contains(expected_reason), "MCP is off: {is_mcp}: {current}");
        assert_eq!(shell.is_dirty(), Some(false), "MCP is off: {is_mcp}");
    }
}

/// Covers MCPOPTIONS-066, "a person may always": what the user switches off for agents while the files are being saved does not touch the user's own build,
/// and an agent's build starts when nothing was switched off.
#[test]
fn build_solution_when_nothing_was_taken_from_whoever_builds_should_start_once_the_files_are_saved() {
    for (origin, is_switched_off) in [(CommandOrigin::User, true), (CommandOrigin::Agent(None), false)] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let (_path, saved) = shell.open_changed_document("Customer.cs");
        let outcome = start_build_of(&shell, origin);

        // Act
        if is_switched_off {
            shell.context.update(|app| switch_mcp(app, false));
        }
        saved.try_send(Ok(())).expect("the document waits");
        shell.context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{origin:?}: {outcome:?}");
        assert!(shell.take_started_build().is_ok(), "{origin:?}: the build does not start");
    }
}
