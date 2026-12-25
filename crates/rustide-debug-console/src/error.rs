//! The [`ConsoleError`] type.

/// Why there is no connection to a console host or a startup hook, or why one was closed. No text here repeats anything that the other side sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConsoleError {
    /// This system has no console window for a debugged program.
    #[error("this system has no console window for a debugged program")]
    Unsupported,
    /// The operating system did not do what was asked of it.
    #[error("the connection failed: {reason}")]
    ConnectionFailed {
        /// The operating system's words.
        reason: String,
    },
    /// Nobody greeted in time.
    #[error("the console host did not answer in time")]
    NoGreeting,
    /// The greeting had a secret that is not one of this window, was used before, or came from another process than the one it belongs to.
    #[error("the greeting is not from the console host or the program of this window")]
    NotExpected,
    /// The other side speaks another version of the messages.
    #[error("the other side speaks version {version} of the messages")]
    WrongVersion {
        /// The version that it speaks.
        version: u32,
    },
    /// A line is longer than it may be.
    #[error("a message is longer than {limit} bytes")]
    TooLong {
        /// The most bytes that it may have.
        limit: usize,
    },
    /// A line is no message.
    #[error("a line is no message")]
    InvalidMessage,
    /// A message came out of its order, a second time, or from the wrong side.
    #[error("a message came out of its order")]
    UnexpectedMessage,
    /// The connection ended in the middle of a message.
    #[error("the connection ended in the middle of a message")]
    CutOff,
}
