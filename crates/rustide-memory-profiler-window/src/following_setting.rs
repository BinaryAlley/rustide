//! The setting for following objects through the garbage collections (MEMPROF-044).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};
use rustide_workspace::MemoryProfiler;

/// Whether objects are followed from one snapshot to the next. It is off until it is measured what that costs a program (MEMPROF-132).
const FOLLOW_OBJECTS: Setting<bool> = Setting {
    name: "memory-profiler.follow-objects",
    default: false,
    description: "Whether the Memory Profiler follows the objects of each snapshot through the later garbage collections, so that a comparison tells which have survived, are new and are dead. It is off because the program then works longer at each collection, and how much longer is not measured yet. It holds from the next snapshot on.",
};

/// Registers the setting. It is on no page of the options window yet, so only the user changes it, in the settings file.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when it is registered already.
pub(crate) fn register_following_setting(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &FOLLOW_OBJECTS).map_err(|name| RegistrationError::DuplicateSetting { name })
}

/// Lets `profiler` follow the objects of the next snapshots if the setting says so now.
pub(crate) fn apply_following(profiler: &MemoryProfiler, app: &App) {
    profiler.set_follows_objects(SettingsRegistry::get(app, &FOLLOW_OBJECTS));
}
