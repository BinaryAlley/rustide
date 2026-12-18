//! The [`CommandOutcome`] type.

/// What running a command did.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommandOutcome {
    /// The command ran. Work it started in the background, such as loading a solution, may still be going on.
    Completed,
    /// The command started an operation, which goes on after the command has returned, such as a build. Whether it succeeds is not known yet (AGENTS.md rule
    /// 30): the state of the feature says how the operation with this number went.
    Started {
        /// The operation's number, which is its own among the operations of the feature.
        operation: u64,
    },
    /// The command does nothing yet; the message says so.
    NotImplemented {
        /// The message shown to the user.
        message: String,
    },
    /// The command could not run with these arguments in the current state.
    Failed {
        /// Why, in a sentence.
        message: String,
    },
    /// No command has this identifier.
    Unknown,
}
