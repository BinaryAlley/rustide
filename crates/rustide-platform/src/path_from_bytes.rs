//! Paths that other programs name by their bytes.

use std::path::PathBuf;

/// Returns the path that a program such as Git names with `bytes`, or `None` when no file on this computer can have that name. On Linux and macOS a name can
/// hold any bytes; on Windows it is valid text.
#[cfg(unix)]
pub fn path_from_bytes(bytes: &[u8]) -> Option<PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

    Some(OsStr::from_bytes(bytes).into())
}

/// Returns the path that a program such as Git names with `bytes`, or `None` when no file on this computer can have that name. On Linux and macOS a name can
/// hold any bytes; on Windows it is valid text.
#[cfg(windows)]
pub fn path_from_bytes(bytes: &[u8]) -> Option<PathBuf> {
    str::from_utf8(bytes).ok().map(PathBuf::from)
}

#[cfg(test)]
#[path = "../tests/unit/path_from_bytes.rs"]
mod tests;
