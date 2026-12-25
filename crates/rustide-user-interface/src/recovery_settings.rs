//! The settings of the copies of unsaved changes (specs/options/pages/environment.md, OPTENV-003; specs/shell/recovering-unsaved-work.md, RECOVER-060).

use std::time::Duration;

use gpui::App;
use rustide_commands::{CommandError, CommandId};

use crate::{Setting, SettingsRegistry, number_within::NumberWithin};

/// Whether documents with unsaved changes are copied.
pub const KEEP_UNSAVED_WORK: Setting<bool> = Setting {
    name: "recovery.keep-unsaved-work",
    default: true,
    description: "Whether Rustide keeps copies of documents with unsaved changes while it runs, so that they can be recovered after a crash.",
};

/// How many minutes pass at most between two copies of a document that is edited all the time.
pub(crate) const COPY_INTERVAL: Setting<NumberWithin<1, 60>> = Setting {
    name: "recovery.interval-minutes",
    default: NumberWithin::nearest(5),
    description: "How many minutes pass at most, from 1 to 60, before the unsaved changes of a document are copied again.",
};

/// How many days a copy is kept that the user decided against.
pub(crate) const DAYS_KEPT: Setting<NumberWithin<1, 365>> = Setting {
    name: "recovery.days-kept",
    default: NumberWithin::nearest(7),
    description: "How many days, from 1 to 365, copies of unsaved changes are kept that were not recovered after a crash.",
};

/// Registers the settings.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_recovery_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &KEEP_UNSAVED_WORK).map_err(duplicate)?;
    SettingsRegistry::register(app, &COPY_INTERVAL).map_err(duplicate)?;
    SettingsRegistry::register(app, &DAYS_KEPT).map_err(duplicate)
}

/// Returns how much time passes at most between two copies of a document.
pub(crate) fn copy_interval(app: &App) -> Duration {
    Duration::from_mins(SettingsRegistry::get(app, &COPY_INTERVAL).get().into())
}
