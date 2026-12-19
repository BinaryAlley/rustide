//! Tests for what an agent may run without a permission (BUILDBASE-054, BUILDBASE-055, ADR 0006). That a missing permission stops a command before anything
//! happens is tested where the dispatcher is.

use rustide_commands::{AgentAccess, CommandId, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS};

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL};

#[test]
fn register_build_when_called_should_say_what_each_command_needs_from_an_agent() {
    // Arrange
    let cases = [
        (BUILD_SOLUTION, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)])),
        (CANCEL, AgentAccess::Harmless),
        ("output.select-source", AgentAccess::Harmless),
        ("output.go-to-message", AgentAccess::Harmless),
        ("error-list.open-entry", AgentAccess::Harmless),
        ("error-list.select-entry", AgentAccess::Harmless),
        ("error-list.toggle-errors", AgentAccess::Harmless),
        ("error-list.toggle-warnings", AgentAccess::Harmless),
        ("error-list.toggle-messages", AgentAccess::Harmless),
    ];
    let shell = BuildShell::new().expect("the shell can be set up");

    for (id, expected) in cases {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.map(|registered| registered.agent_access), Some(expected), "command: {id}");
    }
}
