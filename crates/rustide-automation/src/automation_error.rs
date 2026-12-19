//! The [`AutomationError`] type.

/// Why a request could not reach a running Rustide or get an answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AutomationError {
    /// There is no running Rustide to connect to, or the connection was refused.
    #[error("cannot connect to Rustide: {reason}")]
    ConnectionFailed {
        /// Why.
        reason: String,
    },
    /// The connection ended before the answer arrived.
    #[error("the connection to Rustide ended: {reason}")]
    Disconnected {
        /// Why.
        reason: String,
    },
    /// The folders that an agent was given were not accepted.
    #[error("{reason}")]
    FoldersRefused {
        /// Why, with the folder's name when it is about one of them.
        reason: String,
    },
    /// A message could not be encoded or decoded.
    #[error("invalid automation message: {reason}")]
    InvalidMessage {
        /// Why.
        reason: String,
    },
}
