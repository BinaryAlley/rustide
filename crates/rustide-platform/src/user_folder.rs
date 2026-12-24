//! Rustide's folder in one of the folders that the operating system has for each user.

use std::{ffi::OsString, path::PathBuf};

/// The operating systems as far as the places of the user's files differ between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    /// Windows.
    Windows,
    /// macOS.
    MacOs,
    /// Linux, and everything else that follows the XDG Base Directory specification.
    Other,
}

impl Platform {
    /// Returns the platform Rustide was built for.
    pub(crate) const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// Which of the user's folders it is: the variables and names that lead to it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UserFolder {
    /// The variable that replaces the folder on every platform.
    pub(crate) replacing_variable: &'static str,
    /// The variable that names the folder on Windows.
    pub(crate) windows_variable: &'static str,
    /// The names that lead to the folder from the user's home on Linux.
    pub(crate) names_in_home: &'static [&'static str],
}

impl UserFolder {
    /// Returns Rustide's folder in this one on `platform`, with the environment variables that `variable` reads. A variable that is empty or a relative path
    /// counts as not set, as the XDG Base Directory specification says.
    pub(crate) fn of_rustide_on(self, platform: Platform, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let folder_in = |name: &str| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
        let usual_folder = || match platform {
            Platform::Windows => folder_in(self.windows_variable),
            Platform::MacOs => folder_in("HOME").map(|home| home.join("Library").join("Application Support")),
            Platform::Other => folder_in("HOME").map(|home| home.join(self.names_in_home.iter().collect::<PathBuf>())),
        };
        let name = match platform {
            Platform::Windows | Platform::MacOs => "Rustide",
            Platform::Other => "rustide",
        };
        folder_in(self.replacing_variable).or_else(usual_folder).map(|folder| folder.join(name))
    }
}
