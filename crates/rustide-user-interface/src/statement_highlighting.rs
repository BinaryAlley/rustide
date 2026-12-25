//! The settings of the debugger that several features follow: [`HIGHLIGHT_STATEMENTS`] and [`REQUIRE_MATCHING_SOURCE`].

use gpui::App;

use crate::{RegistrationError, Setting, SettingsRegistry};

/// Whether the next statement and the statements with breakpoints have a fill (OPTDEBUG-026). Each feature that marks such a statement follows it, and
/// registers it with [`register_statement_highlighting`] when it is registered itself.
pub const HIGHLIGHT_STATEMENTS: Setting<bool> = Setting {
    name: "debug.highlight-statements",
    default: true,
    description: "Whether the next statement and the statements with breakpoints have a colored background. The signs in the margin are there either way.",
};

/// Whether a source file must be the one that the program was built from (OPTDEBUG-025). The debugger registers it and follows it, and the settings of a
/// breakpoint say it.
pub const REQUIRE_MATCHING_SOURCE: Setting<bool> = Setting {
    name: "debug.require-matching-source",
    default: true,
    description: "Whether the next statement is marked only in a source file that is the same as when the program was built. In a file that was changed since then the mark could stand at another statement. A change counts from the next pause on.",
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
