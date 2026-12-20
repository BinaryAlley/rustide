//! The [`DiskState`] type.

/// How the content of a document's file on disk stands to the document (OUTSIDE-022, OUTSIDE-030, OUTSIDE-100).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DiskState {
    /// The file on disk is as it was last read or written for the document.
    #[default]
    Same,
    /// The file on disk differs from what the document was last read or written from, while the document has unsaved edits (OUTSIDE-022).
    Differs,
    /// The file is gone from the disk (OUTSIDE-030).
    Missing,
}

impl DiskState {
    /// Returns the name that the state `shell.documents` shows for it (OUTSIDE-100).
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Differs => "differs",
            Self::Missing => "missing",
        }
    }
}
