//! The [`LongMessage`] type.

/// What is known of a message of the debugger that was too long to be kept, or nested too deeply to be read (DEBUGRUN-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LongMessage {
    /// It was the answer to a request.
    Answer {
        /// The sequence number of the request it answers.
        request_sequence: u64,
    },
    /// It was an event.
    Event {
        /// The kind of event, as the protocol names it; `None` when the message did not tell it in a few plain words.
        name: Option<String>,
    },
}
