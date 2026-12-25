//! Folders that only the user can look into.

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::{
    fs::{self, DirBuilder},
    io,
    path::Path,
};

/// Creates the folder `path`, into which only this user can look. Its parent must be there.
///
/// # Errors
///
/// Returns an error of the kind [`AlreadyExists`](io::ErrorKind::AlreadyExists) when there is something at `path` already, also a link, which is left as it is,
/// and otherwise the error of the operating system.
pub fn create_new_private_folder(path: &Path) -> io::Result<()> {
    private_folder_builder().create(path)
}

/// Creates the folder `path` and what is missing on the way to it. Only this user can look into the new ones, as the XDG base directory specification asks.
/// Those that are there stay as they are.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
pub fn create_private_folder(path: &Path) -> io::Result<()> {
    private_folder_builder().recursive(true).create(path)
}

/// Returns whether nobody but the owner has rights in the folder `path`, which can be a link to one. On Windows its rights come from the folder that it is
/// in, so there a folder that exists counts as private: whoever asks has to choose one of the user's own.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can say, also when nothing is there.
pub fn is_private_folder(path: &Path) -> io::Result<bool> {
    let metadata = fs::metadata(path)?;
    #[cfg(unix)]
    let has_foreign_rights = metadata.permissions().mode() & 0o077 != 0;
    #[cfg(windows)]
    let has_foreign_rights = false;
    Ok(metadata.is_dir() && !has_foreign_rights)
}

/// Returns what creates folders that only this user can look into.
fn private_folder_builder() -> DirBuilder {
    #[cfg_attr(windows, expect(unused_mut, reason = "on Windows the folder of the parent already decides who can look into the new one"))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}
