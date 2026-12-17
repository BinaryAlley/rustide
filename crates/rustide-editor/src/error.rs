//! The [`EditorError`] type.

use rustide_text::TextError;

/// Why an editing action could not be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditorError {
    /// The buffer rejected the edits the action made.
    #[error("the edit could not be applied: {source}")]
    EditRejected {
        /// The buffer's reason.
        source: TextError,
    },
}

impl From<TextError> for EditorError {
    fn from(source: TextError) -> Self {
        Self::EditRejected { source }
    }
}
