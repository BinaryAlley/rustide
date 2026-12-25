//! Folders that only the user can look into.

#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt as _;
use std::{fs::DirBuilder, io, path::Path};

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

/// Returns what creates folders that only this user can look into.
fn private_folder_builder() -> DirBuilder {
    #[cfg_attr(windows, expect(unused_mut, reason = "on Windows the folder of the parent already decides who can look into the new one"))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}
