//! The settings of the page Environment > General that belong to the shell itself (specs/options/pages/environment.md).

use gpui::App;
use rustide_commands::{CommandError, CommandId};

use crate::{Setting, SettingsRegistry, tooltip_colors::TooltipColors};

/// Whether the titles of the menu strip are written as the menus are named, rather than in capitals (OPTENV-021).
pub(crate) const TITLE_CASE_MENU_BAR: Setting<bool> = Setting {
    name: "environment.title-case-menu-bar",
    default: true,
    description: "Whether the titles of the menu bar are written as the menus are named, such as File. When this is off they are in capitals, such as FILE.",
};

/// The colors of the tooltips (OPTENV-023).
pub(crate) const TOOLTIP_COLORS: Setting<TooltipColors> = Setting {
    name: "environment.tooltip-colors",
    default: TooltipColors::Light,
    description: "The colors of tooltips: light for a light box with dark text, dark for a dark box with light text.",
};

/// Registers the settings of the page Environment > General that belong to the shell itself.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_environment_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &TITLE_CASE_MENU_BAR).map_err(duplicate)?;
    SettingsRegistry::register(app, &TOOLTIP_COLORS).map_err(duplicate)
}

#[cfg(test)]
#[path = "../tests/unit/environment_settings.rs"]
mod tests;
