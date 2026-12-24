//! The settings of the breakpoints (BREAKPOINT-057, OPTDEBUG-001).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};

/// Whether Delete All Breakpoints asks first (BREAKPOINT-005).
pub(crate) const ASK_BEFORE_DELETING_ALL: Setting<bool> =
    Setting { name: "debug.ask-before-deleting-all-breakpoints", default: true, description: "Whether Rustide asks before it deletes all breakpoints." };

/// Whether statements with breakpoints have a fill or a border.
pub(crate) const HIGHLIGHT_BREAKPOINTS: Setting<bool> = Setting {
    name: "debug.highlight-breakpoints",
    default: true,
    description: "Whether the editor highlights the statements that have breakpoints. The dots in the margin show either way.",
};

/// Registers the settings.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when one of them is registered already.
pub(crate) fn register_breakpoint_settings(app: &mut App) -> Result<(), RegistrationError> {
    [&ASK_BEFORE_DELETING_ALL, &HIGHLIGHT_BREAKPOINTS]
        .into_iter()
        .try_for_each(|setting| SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name }))
}
