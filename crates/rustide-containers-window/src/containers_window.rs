//! The registration of the Containers window (specs/containers/containers-window.md).

use gpui::{App, AppContext as _, Entity};
use rustide_user_interface::{
    DefaultPlace, DockingService, GroupPlace, RegistrationError, ToolWindowEntry, ToolWindowId, register_column_commands, register_tool_window, tool_window,
};

use crate::{
    containers_permissions::register_containers_permissions,
    containers_questions::register_containers_questions,
    containers_service::ContainersService,
    containers_settings::register_containers_settings,
    containers_view::ContainersView,
    detail_columns::ARRANGED_COLUMNS,
    service_commands::{register_service_commands, register_service_states},
    window_commands::show_command,
};

/// The Containers window's tool window identifier.
pub const CONTAINERS_WINDOW: ToolWindowId = ToolWindowId::new("containers");

/// Where the window's tab stands below the documents: after the windows that are there already (CONTAINERS-002).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(600));

/// Adds the Containers window to `app`: its permissions for AI agents, its questions, its settings with their page of the options window, its commands,
/// each with what an agent needs for it (CONTAINERS-100, CONTAINERS-101), the states `containers.window` and `containers.details`, and the tool window in
/// `docking`. The View menu has the row for the command that shows it, under Other Windows (CONTAINERS-001).
///
/// The window is closed until its command shows it (CONTAINERS-002). It reads nothing before that, and afterwards only with the clients that
/// [`crate::use_container_engine_clients`] named.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_containers_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    register_containers_permissions(app)?;
    register_containers_questions(app)?;
    register_containers_settings(app)?;
    let service = app.new(|context| ContainersService::new(docking, context));
    register_service_commands(app, &service)?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    let view = app.new(|context| ContainersView::new(&service, context));
    register_service_states(app, &service, &view)?;
    let entry = ToolWindowEntry::new("Containers", &view, app);
    register_tool_window(app, docking, CONTAINERS_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}
