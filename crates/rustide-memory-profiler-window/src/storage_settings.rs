//! The settings for the snapshots that are kept (MEMPROF-101).

use std::path::PathBuf;

use gpui::App;
use rustide_user_interface::{ClosedFolder, ClosedFolders, RegistrationError, Setting, SettingsRegistry};
use rustide_workspace::{MemoryProfiler, SnapshotStorageLimits};

/// How many gigabytes the kept snapshots have at most.
const STORAGE_LIMIT: Setting<u64> = Setting {
    name: "memory-profiler.storage-limit",
    default: 20,
    description: "How many gigabytes the snapshots that the Memory Profiler keeps have at most together. The ones that were not opened for the longest time go first. 0 keeps none.",
};

/// After how many days a kept snapshot goes.
const STORAGE_DAYS: Setting<u64> = Setting {
    name: "memory-profiler.storage-days",
    default: 30,
    description: "After how many days without being opened a snapshot goes that the Memory Profiler keeps.",
};

/// The folder of the kept snapshots.
const STORAGE_FOLDER: Setting<String> = Setting {
    name: "memory-profiler.storage-folder",
    default: String::new(),
    description: "The folder in which the Memory Profiler keeps snapshots, with its whole path. While it is empty, that is memory-snapshots in Rustide's own folder for local data.",
};

/// What an agent is told that wants a file of the folder (MEMPROF-146).
const REFUSAL: &str = "This did not run. The folder in which the Memory Profiler keeps snapshots is closed to AI agents. Its commands open the snapshots.";

/// Registers the settings. They are on no page of the options window yet, so only the user changes them, in the settings file.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when one is registered already.
pub(crate) fn register_storage_settings(app: &mut App) -> Result<(), RegistrationError> {
    let duplicate = |name| RegistrationError::DuplicateSetting { name };
    SettingsRegistry::register(app, &STORAGE_LIMIT).map_err(duplicate)?;
    SettingsRegistry::register(app, &STORAGE_DAYS).map_err(duplicate)?;
    SettingsRegistry::register(app, &STORAGE_FOLDER).map_err(duplicate)
}

/// Lets `profiler` keep snapshots as the settings say now, and closes their folder to agents.
pub(crate) fn apply_storage(profiler: &MemoryProfiler, app: &mut App) {
    let chosen = PathBuf::from(SettingsRegistry::get(app, &STORAGE_FOLDER));
    let folder = if chosen.is_absolute() { Some(chosen) } else { profiler.default_storage_folder() };
    if let Some(closed) = &folder {
        ClosedFolders::close(app, ClosedFolder::new(closed.clone(), REFUSAL));
    }
    let maximum_bytes = SettingsRegistry::get(app, &STORAGE_LIMIT).saturating_mul(1024 * 1024 * 1024);
    profiler.set_storage(SnapshotStorageLimits { folder, maximum_bytes, maximum_days: SettingsRegistry::get(app, &STORAGE_DAYS) });
}
