//! The registration of the Containers window (specs/containers/containers-window.md).

use gpui::{App, Entity};
use rustide_commands::Command;
use rustide_user_interface::{CommandDispatcher, DockingService, RegistrationError, ToolWindowId};

use crate::{
    containers_permissions::register_containers_permissions,
    window_commands::{show_command, window_commands},
};

/// The Containers window's tool window identifier.
pub const CONTAINERS_WINDOW: ToolWindowId = ToolWindowId::new("containers");

/// Adds the Containers window to `app`: its permissions for AI agents and its commands, each with what an agent needs for it (CONTAINERS-100,
/// CONTAINERS-101). The tool window in `docking`, its states and what the commands do follow; until then every command says that it is not implemented.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_containers_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let _: &Entity<DockingService> = docking;
    register_containers_permissions(app)?;
    for command in window_commands().into_iter().chain([show_command()]).map(Command::not_implemented) {
        CommandDispatcher::register(app, command, None)?;
    }
    Ok(())
}
