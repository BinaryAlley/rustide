//! The [`SaveTarget`] type.

use std::path::PathBuf;

/// Where a document is saved under another name ([`crate::DocumentView::save_as`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveTarget {
    /// The file, which need not exist. Its folder must.
    pub path: PathBuf,
    /// Whether a file that is there already is replaced: somebody was asked about that, or may do it without being asked (FILECMD-048, FILECMD-052).
    pub may_replace: bool,
}
