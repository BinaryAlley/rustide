//! The [`CommandOutcome`] type.

/// What running a command did.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommandOutcome {
    /// The command ran. Work it started in the background, such as loading a solution, may still be going on.
    Completed,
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
