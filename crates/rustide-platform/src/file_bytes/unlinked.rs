//! Files on Linux and macOS whose name is taken away at once.

use std::{
    fs::{self, File},
    hash::{BuildHasher as _, RandomState},
    io,
    os::unix::fs::OpenOptionsExt as _,
    path::Path,
    process,
};

/// The permission bits of a file that only its owner can read.
const ONLY_OWNER: u32 = 0o600;

/// Creates an empty file in `folder` and takes its name away. Another program of the user can have opened it in between.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
pub(crate) fn create(folder: &Path) -> io::Result<File> {
    let path = folder.join(format!("{:016x}.tmp", RandomState::new().hash_one(process::id())));
    let file = File::options().read(true).write(true).create_new(true).mode(ONLY_OWNER).open(&path)?;
    fs::remove_file(&path)?;
    Ok(file)
}
