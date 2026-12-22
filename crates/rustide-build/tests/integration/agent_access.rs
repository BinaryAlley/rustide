//! Tests for what an agent may run without a permission (BUILDBASE-054, BUILDBASE-055, STARTBAR-041, ADR 0006). That a missing permission stops a command
//! before anything happens is tested where the dispatcher is.

use rustide_commands::{AgentAccess, CommandId, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, PUSH, RUN_PROGRAMS};

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL};

#[test]
fn register_build_when_called_should_say_what_each_command_needs_from_an_agent() {
    // Arrange
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    let cases = [
        (BUILD_SOLUTION, runs_programs),
        ("build.rebuild-solution", runs_programs),
        ("build.clean-solution", runs_programs),
        ("build.run-code-analysis", runs_programs),
        ("build.build-project", runs_programs),
        ("build.rebuild-project", runs_programs),
        ("build.clean-project", runs_programs),
        ("build.pack", runs_programs),
        ("build.publish", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&PUSH)])),
        ("build.batch-build", AgentAccess::Harmless),
        ("build.configuration-manager", AgentAccess::Harmless),
        (CANCEL, AgentAccess::Harmless),
        ("output.select-source", AgentAccess::Harmless),
        ("output.go-to-message", AgentAccess::Harmless),
        ("error-list.open-entry", AgentAccess::Harmless),
        ("error-list.select-entry", AgentAccess::Harmless),
        ("error-list.toggle-errors", AgentAccess::Harmless),
        ("error-list.toggle-warnings", AgentAccess::Harmless),
        ("error-list.toggle-messages", AgentAccess::Harmless),
        ("debug.start", runs_programs),
        ("debug.start-without-debugging", runs_programs),
        ("debug.hot-reload", runs_programs),
        ("debug.refresh-linked-browsers", runs_programs),
        ("debug.open-linked-browsers-dashboard", runs_programs),
        ("debug.select-startup-item", AgentAccess::Harmless),
        ("debug.select-web-browser", AgentAccess::Harmless),
        ("debug.toggle-script-debugging", AgentAccess::Harmless),
        ("debug.toggle-linked-browsers", AgentAccess::Harmless),
        ("debug.toggle-css-hot-reload", AgentAccess::Harmless),
        ("debug.close-startup-item-list", AgentAccess::Harmless),
    ];
    let shell = BuildShell::new().expect("the shell can be set up");

    for (id, expected) in cases {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.map(|registered| registered.agent_access), Some(expected), "command: {id}");
    }
}
