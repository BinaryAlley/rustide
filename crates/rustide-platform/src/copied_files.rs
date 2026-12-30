//! The [`CopiedFiles`] type.

use std::path::PathBuf;

/// Files and folders on the clipboard, as file managers put them there (FILEOP-120).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedFiles {
    /// Their full paths.
    pub paths: Vec<PathBuf>,
    /// Whether they were cut, so that pasting moves them.
    pub is_cut: bool,
}
