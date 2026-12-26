//! What the dialog for new projects remembers from one time to the next (NEWPROJ-018, NEWPROJ-019, NEWPROJ-030, NEWPROJ-036 and NEWPROJ-037).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};

use crate::kind_filters::KindFilters;

/// The filters over the list of the kinds.
const FILTERS: Setting<KindFilters> = Setting {
    name: "new-project.filters",
    default: KindFilters::none(),
    description: "The filters over the kinds of projects in the dialog for new projects: language, platform and projectType, each a value or null for all.",
};

/// Registers the settings that hold what is remembered.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when one of them is registered already.
pub(crate) fn register_remembered_choices(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &FILTERS).map_err(|name| RegistrationError::DuplicateSetting { name })
}

/// Returns the filters of the last time.
pub(crate) fn remembered_filters(app: &App) -> KindFilters {
    SettingsRegistry::get(app, &FILTERS)
}

/// Remembers `filters` for the next time.
pub(crate) fn remember_filters(filters: KindFilters, app: &mut App) {
    SettingsRegistry::set(app, &FILTERS, filters);
}
