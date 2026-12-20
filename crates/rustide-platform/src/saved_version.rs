//! The [`SavedVersion`] type.

/// One of the two versions of a file between which the user chooses when a save was cut off and something else has changed the file since (FILECMD-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedVersion {
    /// The file as it is.
    Current,
    /// The text that was being saved.
    New,
}
