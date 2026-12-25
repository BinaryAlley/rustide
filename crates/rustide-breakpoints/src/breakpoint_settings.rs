//! The settings of the breakpoints and of running to a place (BREAKPOINT-057, OPTDEBUG-001, OPTDEBUG-030).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry, register_statement_highlighting};

/// Whether Delete All Breakpoints asks first (BREAKPOINT-005).
pub(crate) const ASK_BEFORE_DELETING_ALL: Setting<bool> =
    Setting { name: "debug.confirm-delete-all-breakpoints", default: true, description: "Whether Rustide asks before it deletes all breakpoints." };

/// Whether the button that runs the program to the statement under the pointer is there while it is paused (DEBUGRUN-122, OPTDEBUG-030).
pub(crate) const SHOW_RUN_TO_CLICK: Setting<bool> = Setting {
    name: "debug.show-run-to-click",
    default: true,
    description: "Whether, while the program is paused, a green arrow beside the statement under the pointer runs the program to it.",
};

/// Registers the settings, and the one that the next statement follows too (OPTDEBUG-026).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when one of them is registered already.
pub(crate) fn register_breakpoint_settings(app: &mut App) -> Result<(), RegistrationError> {
    for setting in [&ASK_BEFORE_DELETING_ALL, &SHOW_RUN_TO_CLICK] {
        SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    register_statement_highlighting(app)
}
