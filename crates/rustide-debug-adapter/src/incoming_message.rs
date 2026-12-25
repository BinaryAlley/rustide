//! The [`IncomingMessage`] type.

use crate::long_message::LongMessage;

/// A message of the debugger as it was read (DEBUGRUN-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IncomingMessage {
    /// All of the message, which has not been looked at.
    Kept(Vec<u8>),
    /// The message was too long to be kept, so it was read past.
    PassedOver {
        /// What it was.
        message: LongMessage,
        /// The length that its header announced, in bytes.
        length: u64,
    },
}
