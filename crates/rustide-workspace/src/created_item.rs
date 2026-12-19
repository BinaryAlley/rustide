//! The [`CreatedItem`] type.

use std::path::PathBuf;

/// What was made on the disk for one [`NewItem`](crate::NewItem).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedItem {
    /// The folders that did not exist before, from the outermost to the innermost one.
    pub folders: Vec<PathBuf>,
    /// The file, unless only folders were to be made.
    pub file: Option<PathBuf>,
}
