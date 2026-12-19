//! Whether the system shows a folder to its users.

use std::{fs::Metadata, path::Path};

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
