//! Folders that only the user can look into.

#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt as _;
use std::{fs::DirBuilder, io, path::Path};

/// Creates the folder `path` and what is missing on the way to it. Only this user can look into the new ones, as the XDG base directory specification asks.
/// Those that are there stay as they are.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
pub(crate) fn create_private_folder(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)
}
