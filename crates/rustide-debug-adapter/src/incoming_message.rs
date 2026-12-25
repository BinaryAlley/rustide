//! The [`IncomingMessage`] type.

use crate::long_message::LongMessage;

/// A message of the debugger as it was read (DEBUGRUN-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IncomingMessage {
    /// All of the message. Of what it holds is known only that it is not nested too deeply.
    Kept(Vec<u8>),
    /// The message was too long to be kept, so it was read past.
    PassedOver {
        /// What it was.
        message: LongMessage,
        /// The length that its header announced, in bytes.
        length: u64,
    },
    /// The lists and objects of the message lay too deep in each other, so only what it was is known.
    NestedTooDeeply(LongMessage),
}
