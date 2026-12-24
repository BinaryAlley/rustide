//! The settings of the breakpoints (BREAKPOINT-057, OPTDEBUG-001).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry, register_statement_highlighting};

/// Whether Delete All Breakpoints asks first (BREAKPOINT-005).
pub(crate) const ASK_BEFORE_DELETING_ALL: Setting<bool> =
    Setting { name: "debug.confirm-delete-all-breakpoints", default: true, description: "Whether Rustide asks before it deletes all breakpoints." };

/// Registers the setting, and the one that the next statement follows too (OPTDEBUG-026).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when it is registered already.
pub(crate) fn register_breakpoint_settings(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &ASK_BEFORE_DELETING_ALL).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    register_statement_highlighting(app)
}
