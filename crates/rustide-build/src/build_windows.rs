//! The tool windows that a build brings forward, and the settings that say whether it does (BUILD-050 to BUILD-052).
//!
//! The windows belong to other features. Building knows them by their identifiers and by the commands that show them, and goes on without them.

use gpui::{App, Entity};
use rustide_commands::CommandId;
use rustide_user_interface::{DockingService, Setting, SettingsRegistry, ToolWindowId};

/// Shows the Output window: View > Output (BUILDBASE-003).
pub(crate) const VIEW_OUTPUT: CommandId = CommandId::new("view.output");

/// Shows the Error List: View > Error List (BUILDBASE-003).
pub(crate) const VIEW_ERROR_LIST: CommandId = CommandId::new("view.error-list");

/// Whether the Output window comes forward when a build starts (BUILD-050, OPTPROJ-001).
pub(crate) const SHOW_OUTPUT_WINDOW_ON_START: Setting<bool> = Setting {
    name: "build.show-output-window-on-start",
    default: true,
    description: "Whether the Output window is shown when a build starts. The keyboard focus stays where it is.",
};

/// Whether the Error List comes forward when a build fails (BUILD-051, OPTPROJ-001).
pub(crate) const SHOW_ERROR_LIST_ON_FAILURE: Setting<bool> = Setting {
    name: "build.show-error-list-on-failure",
    default: true,
    description: "Whether the Error List is shown when a build fails. The keyboard focus stays where it is.",
};

/// The Output window.
const OUTPUT_WINDOW: ToolWindowId = ToolWindowId::new("output");

/// The Error List.
const ERROR_LIST_WINDOW: ToolWindowId = ToolWindowId::new("error-list");

/// Brings the Output window forward because a build starts, if the user wants that.
pub(crate) fn show_output_window(docking: &Entity<DockingService>, app: &mut App) {
    bring_forward_if(&SHOW_OUTPUT_WINDOW_ON_START, OUTPUT_WINDOW, docking, app);
}

/// Brings the Error List forward because a build failed, if the user wants that.
pub(crate) fn show_error_list(docking: &Entity<DockingService>, app: &mut App) {
    bring_forward_if(&SHOW_ERROR_LIST_ON_FAILURE, ERROR_LIST_WINDOW, docking, app);
}

/// Brings the window `id` forward while `setting` is on.
fn bring_forward_if(setting: &Setting<bool>, id: ToolWindowId, docking: &Entity<DockingService>, app: &mut App) {
    if !SettingsRegistry::get(app, setting) {
        return;
    }
    if let Err(error) = docking.update(app, |service, context| service.bring_forward(id, context)) {
        tracing::debug!(%error, "a build has no such window to bring forward");
    }
}
