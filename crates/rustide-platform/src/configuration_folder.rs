//! The folder that keeps the user's configuration (ADR 0004).

use std::{env, ffi::OsString, path::PathBuf};

use crate::user_folder::{Platform, UserFolder};

/// The folder in which programs keep the user's configuration.
const CONFIGURATION: UserFolder = UserFolder { replacing_variable: "XDG_CONFIG_HOME", windows_variable: "APPDATA", names_in_home: &[".config"] };

/// Returns Rustide's folder in the user's configuration folder, whether it exists or not, or `None` when the environment names no such folder.
///
/// It is `Rustide` in `%APPDATA%` on Windows and in `~/Library/Application Support` on macOS, and `rustide` in `~/.config` elsewhere. `XDG_CONFIG_HOME`
/// replaces the user's configuration folder on every platform, so that tests and second instances can have settings of their own.
pub fn configuration_folder() -> Option<PathBuf> {
    folder_on(Platform::current(), |name| env::var_os(name))
}

/// Returns Rustide's configuration folder on `platform` with the environment variables that `variable` reads.
fn folder_on(platform: Platform, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    CONFIGURATION.of_rustide_on(platform, variable)
}

#[cfg(test)]
#[path = "../tests/unit/configuration_folder.rs"]
mod tests;
