//! The folder for what belongs to this user on this computer (ADR 0007).

use std::{env, path::PathBuf};

use crate::user_folder::{Platform, UserFolder};

/// The folder in which programs keep what does not follow the user to another computer.
const LOCAL_STATE: UserFolder = UserFolder { replacing_variable: "XDG_STATE_HOME", windows_variable: "LOCALAPPDATA", names_in_home: &[".local", "state"] };

/// Returns Rustide's folder for what belongs to this computer, whether it exists or not, or `None` when the environment names no such folder.
///
/// It is `Rustide` in `%LOCALAPPDATA%` on Windows and in `~/Library/Application Support` on macOS, and `rustide` in `~/.local/state` elsewhere.
/// `XDG_STATE_HOME` replaces the user's folder on every platform, so that tests and second instances can have one of their own.
pub fn local_state_folder() -> Option<PathBuf> {
    LOCAL_STATE.of_rustide_on(Platform::current(), |name| env::var_os(name))
}

#[cfg(test)]
#[path = "../tests/unit/local_state_folder.rs"]
mod tests;
