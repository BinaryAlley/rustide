//! The Build menu (BUILD-001), with the commands of its rows that do nothing yet.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandId, MenuItem, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, CommandEnablement, GroupPlace, MenuGroup, PUSH, RUN_PROGRAMS, RegistrationError, register_menu_group};

use crate::build_commands::{BUILD_SOLUTION, CANCEL};

/// Where the rows go.
const BUILD_MENU: &[&str] = &["Build"];

/// What an agent needs to run something that runs programs the solution names (BUILDBASE-055).
pub(crate) const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs to publish, which sends the result somewhere too (BUILDBASE-055).
const PUBLISHES: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&PUSH)]);

/// The commands of the rows that do nothing yet. The rows of projects name none until they follow the selection (BUILD-003).
const LATER_COMMANDS: [Command; 10] = [
    Command::new(CommandId::new("build.rebuild-solution"), "Rebuild Solution").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.clean-solution"), "Clean Solution").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.run-code-analysis"), "Run Code Analysis on Solution").with_shortcut("Alt+F11").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.build-project"), "Build Selection").with_shortcut("Shift+F6").with_icon("build").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.rebuild-project"), "Rebuild Selection").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.clean-project"), "Clean Selection").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.pack"), "Pack Selection").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("build.publish"), "Publish Selection").with_icon("publish").with_agent_access(PUBLISHES),
    Command::new(CommandId::new("build.batch-build"), "Batch Build..."),
    Command::new(CommandId::new("build.configuration-manager"), "Configuration Manager..."),
];

/// The groups of rows between two separators, top to bottom, each with its identifier.
const GROUPS: [(&str, &[CommandId]); 4] = [
    (
        "build.solution",
        &[BUILD_SOLUTION, CommandId::new("build.rebuild-solution"), CommandId::new("build.clean-solution"), CommandId::new("build.run-code-analysis")],
    ),
    (
        "build.project",
        &[
            CommandId::new("build.build-project"),
            CommandId::new("build.rebuild-project"),
            CommandId::new("build.clean-project"),
            CommandId::new("build.pack"),
            CommandId::new("build.publish"),
        ],
    ),
    ("build.dialogs", &[CommandId::new("build.batch-build"), CommandId::new("build.configuration-manager")]),
    ("build.running", &[CANCEL]),
];

/// Adds the rows to the Build menu, and lists the commands that do nothing yet as not implemented. Those can be chosen while `can_build` says that a build
/// could start, and say then that they are not available (BUILD-004).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a placeholder or a group with the same identifier is registered already.
pub(crate) fn register_build_menu(app: &mut App, can_build: &CommandEnablement) -> Result<(), RegistrationError> {
    for command in LATER_COMMANDS {
        let id = command.id;
        CommandDispatcher::register_placeholder(app, command)?;
        CommandDispatcher::set_enablement(app, id, Rc::clone(can_build));
    }
    for (place, (id, commands)) in (1_u32..).zip(GROUPS) {
        let items = commands.iter().copied().map(MenuItem::Command).collect();
        register_menu_group(app, MenuGroup { id, menu: BUILD_MENU, place: GroupPlace::new(place.saturating_mul(100)), items })?;
    }
    Ok(())
}
