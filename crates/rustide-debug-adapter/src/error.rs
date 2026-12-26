//! The [`DebugAdapterError`] type.

/// Why the debugger could not be reached, or did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DebugAdapterError {
    /// The debugger's program could not be started.
    #[error("the debugger could not be started: {reason}")]
    StartFailed {
        /// What was tried and what the operating system said.
        reason: String,
    },
    /// The program that is to be debugged is not there, so the debugger was not started for it (DEBUGRUN-150).
    #[error("its program does not exist: {path}")]
    ProgramMissing {
        /// The path of the file that does not exist.
        path: String,
    },
    /// What came before a message is not the header of the Debug Adapter Protocol.
    #[error("the debugger sent a header that is not valid: {reason}")]
    MalformedHeader {
        /// What is wrong with the header.
        reason: String,
    },
    /// A message is longer than Rustide keeps, or than it reads past. The answer to a request fails only that request with this (DEBUGRUN-026).
    #[error("the debugger announced a message of {length} bytes, over the limit of {maximum} bytes")]
    MessageTooLarge {
        /// The length the header announced.
        length: u64,
        /// The longest message that is kept, or that is read past.
        maximum: u64,
    },
    /// The lists and objects of a message lie deeper in each other than Rustide reads. It fails only the request that it answers (DEBUGRUN-026).
    #[error("the debugger sent a message that is nested too deeply: more than {maximum} levels")]
    MessageNestedTooDeeply {
        /// How many levels are read.
        maximum: usize,
    },
    /// A message is not one of the Debug Adapter Protocol as this crate knows it.
    #[error("the debugger sent a message that is not valid: {reason}")]
    MalformedMessage {
        /// What is wrong with the message.
        reason: String,
    },
    /// Reading from the debugger or writing to it failed.
    #[error("the connection to the debugger failed: {reason}")]
    ConnectionFailed {
        /// What the operating system said, or where the stream ended.
        reason: String,
    },
    /// The debugger is no longer there: it ended, broke the protocol, did not answer in time, or was stopped.
    #[error("the debugger stopped: {reason}")]
    AdapterStopped {
        /// Why the debugger stopped.
        reason: String,
    },
    /// The debugger answered that it could not do what the request asked.
    #[error("the debugger refused the request {command}: {message}")]
    RequestRefused {
        /// The command of the refused request, as the protocol names it.
        command: String,
        /// The debugger's own words.
        message: String,
    },
    /// The request was cancelled before its answer came, because whoever sent it wants the answer no longer.
    #[error("the request was cancelled because its answer is no longer wanted")]
    RequestCancelled,
}
