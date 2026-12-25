//! The folder for the user's data on Linux.

use std::{ffi::OsString, path::PathBuf};

/// Returns the folder in which programs keep the user's data, with the environment variables that `variable` reads: `XDG_DATA_HOME`, or else `~/.local/share`,
/// or `None` when there is no home. A variable that is empty or a relative path counts as not set, as the XDG base directory specification says.
pub(crate) fn user_data_folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder_in = |name: &str| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    folder_in("XDG_DATA_HOME").or_else(|| folder_in("HOME").map(|home| home.join(".local").join("share")))
}
