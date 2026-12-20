//! Folders that the system does not show to its users.

use std::{fs::Metadata, io, path::Path};

/// Returns whether the folder at `path`, whose `metadata` the caller has read, is hidden or belongs to the system. Windows marks such folders; elsewhere their
/// names begin with a dot.
#[cfg(windows)]
pub fn is_hidden_folder(_path: &Path, metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;

    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};

    metadata.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

/// Returns whether the folder at `path`, whose `metadata` the caller has read, is hidden or belongs to the system. Windows marks such folders; elsewhere their
/// names begin with a dot.
#[cfg(not(windows))]
pub fn is_hidden_folder(path: &Path, _metadata: &Metadata) -> bool {
    path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
}

/// Hides the folder at `path`, whose name begins with a dot, on Windows as well, where the name alone does not.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
#[cfg(windows)]
#[expect(unsafe_code, reason = "giving a folder an attribute is a call into kernel32, which Rust can only make as unsafe code")]
pub fn hide_folder(path: &Path) -> io::Result<()> {
    use std::{iter, os::windows::ffi::OsStrExt as _, path::absolute};

    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};

    let name: Vec<u16> = absolute(path)?.as_os_str().encode_wide().chain(iter::once(0)).collect();
    // SAFETY: the name ends with a zero, lives during the call and is only read.
    if unsafe { SetFileAttributesW(name.as_ptr(), FILE_ATTRIBUTE_HIDDEN) } == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Hides the folder at `path`, whose name begins with a dot, on Windows as well, where the name alone does not.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
#[cfg(not(windows))]
pub fn hide_folder(_path: &Path) -> io::Result<()> {
    Ok(())
}
