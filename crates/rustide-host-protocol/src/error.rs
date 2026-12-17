//! The [`ProtocolError`] type.

/// Why a message could not be encoded or decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    /// A line is not a valid message of the expected direction.
    #[error("invalid message: {reason}")]
    InvalidMessage {
        /// What is wrong with the line, as the JSON reader reported it.
        reason: String,
    },
    /// A message could not be written as JSON.
    #[error("message could not be encoded: {reason}")]
    EncodingFailed {
        /// What the JSON writer reported.
        reason: String,
    },
}
