//! The setting that says whether the editor highlights the statements of the debugger (OPTDEBUG-026).

use gpui::App;

use crate::{RegistrationError, Setting, SettingsRegistry};

/// Whether the next statement and the statements with breakpoints have a fill (OPTDEBUG-026). Each feature that marks such a statement follows it, and
/// registers it with [`register_statement_highlighting`] when it is registered itself.
pub const HIGHLIGHT_STATEMENTS: Setting<bool> = Setting {
    name: "debug.highlight-statements",
    default: true,
    description: "Whether the next statement and the statements with breakpoints have a colored background. The signs in the margin are there either way.",
};

/// Registers [`HIGHLIGHT_STATEMENTS`], unless another feature did so before.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when the settings refuse it.
pub fn register_statement_highlighting(app: &mut App) -> Result<(), RegistrationError> {
    if SettingsRegistry::is_registered(app, HIGHLIGHT_STATEMENTS.name) {
        return Ok(());
    }
    SettingsRegistry::register(app, &HIGHLIGHT_STATEMENTS).map_err(|name| RegistrationError::DuplicateSetting { name })
}
