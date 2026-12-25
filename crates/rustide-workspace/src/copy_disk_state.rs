//! The [`CopyDiskState`] type.

/// How the file on the disk stands to a copy of its unsaved changes that was left behind (RECOVER-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyDiskState {
    /// The file holds the text of the copy already, so the copy is of no use.
    SameAsCopy,
    /// The file is as it was when the changes were made to it.
    Unchanged,
    /// The file holds something else than then, or nobody knows what it held.
    Changed,
    /// The file is gone.
    Missing,
    /// The file cannot be read.
    Unreadable {
        /// Why.
        reason: String,
    },
}
