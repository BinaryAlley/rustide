//! The errors of this crate: [`EditorError`] and [`ZoomLevelError`].

use rustide_text::{ByteOffset, TextError};

/// Why the editor did not take something: an edit, or marks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditorError {
    /// The buffer rejected the edits the action made.
    #[error("the edit could not be applied: {source}")]
    EditRejected {
        /// The buffer's reason.
        source: TextError,
    },
    /// The document was edited since the change was worked out, or its regions have changed.
    #[error("the document has changed since the change was worked out")]
    ChangeOutdated,
    /// The ranges are no list of marks.
    #[error("marks overlap or are out of order at {offset}")]
    MarksOutOfOrder {
        /// Where the first mark begins that is not in order.
        offset: ByteOffset,
    },
}

impl From<TextError> for EditorError {
    fn from(source: TextError) -> Self {
        Self::EditRejected { source }
    }
}

/// Why a number is no zoom of the editor (EDITOR-141).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the editor cannot zoom to {percent} percent; write a whole number from {smallest} to {largest}")]
pub struct ZoomLevelError {
    /// The number.
    pub percent: u16,
    /// The smallest zoom, in percent.
    pub smallest: u16,
    /// The largest zoom, in percent.
    pub largest: u16,
}
