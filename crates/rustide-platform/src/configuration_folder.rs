//! The folder that keeps the user's configuration (ADR 0004).

use std::{env, ffi::OsString, path::PathBuf};

/// The operating systems as far as the place of the user's configuration differs between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platform {
    /// Windows.
    Windows,
    /// macOS.
    MacOs,
    /// Linux, and everything else that follows the XDG Base Directory specification.
    Other,
}

impl Platform {
    /// Returns the platform Rustide was built for.
    const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// Returns Rustide's folder in the user's configuration folder, whether it exists or not, or `None` when the environment names no such folder.
///
/// It is `Rustide` in `%APPDATA%` on Windows and in `~/Library/Application Support` on macOS, and `rustide` in `~/.config` elsewhere. `XDG_CONFIG_HOME`
/// replaces the user's configuration folder on every platform, so that tests and second instances can have settings of their own.
pub fn configuration_folder() -> Option<PathBuf> {
    folder_on(Platform::current(), |name| env::var_os(name))
}

/// Returns Rustide's configuration folder on `platform` with the environment variables that `variable` reads. A variable that is empty or a relative path
/// counts as not set, as the XDG Base Directory specification says.
fn folder_on(platform: Platform, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder_in = |name: &str| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    let usual_folder = || match platform {
        Platform::Windows => folder_in("APPDATA"),
        Platform::MacOs => folder_in("HOME").map(|home| home.join("Library").join("Application Support")),
        Platform::Other => folder_in("HOME").map(|home| home.join(".config")),
    };
    let name = match platform {
        Platform::Windows | Platform::MacOs => "Rustide",
        Platform::Other => "rustide",
    };
    folder_in("XDG_CONFIG_HOME").or_else(usual_folder).map(|folder| folder.join(name))
}

#[cfg(test)]
#[path = "../tests/unit/configuration_folder.rs"]
mod tests;
