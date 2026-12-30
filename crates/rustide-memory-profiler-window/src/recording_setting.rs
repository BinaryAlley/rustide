//! The setting for recording the allocations of each session (MEMPROF-097).

use gpui::App;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};
use rustide_workspace::MemoryProfiler;

/// Whether each session records from its beginning on what the program allocates. It is off because that can halve the speed of a program that does nothing but
/// allocate (MEMPROF-132).
const RECORD_ALLOCATIONS: Setting<bool> = Setting {
    name: "memory-profiler.record-allocations",
    default: false,
    description: "Whether the Memory Profiler records from the beginning of each session which code allocates how much memory of which type, from samples. It is off because a program that allocates all the time can take twice as long then. It holds from the next session on; in a running one the command memory-profiler.record-allocations does the same.",
};

/// Registers the setting. It is on no page of the options window yet, so only the user changes it, in the settings file.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when it is registered already.
pub(crate) fn register_recording_setting(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &RECORD_ALLOCATIONS).map_err(|name| RegistrationError::DuplicateSetting { name })
}

/// Lets `profiler` record the allocations of the next sessions if the setting says so now.
pub(crate) fn apply_recording(profiler: &MemoryProfiler, app: &App) {
    profiler.set_records_allocations(SettingsRegistry::get(app, &RECORD_ALLOCATIONS));
}
