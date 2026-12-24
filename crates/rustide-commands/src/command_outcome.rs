//! The [`CommandOutcome`] type.

use std::fmt;

/// What running a command did.
///
/// Whoever runs a command may write the outcome into a log in its form for debugging. That form says that a command failed and leaves out why, because the
/// reason can repeat a text that is kept from AI agents (DEBUGRUN-082). The other outcomes have nothing of the kind: only the dispatcher makes
/// [`Self::NotImplemented`], out of the label of the command.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum CommandOutcome {
    /// The command ran. Work it started in the background, such as loading a solution, may still be going on.
    Completed,
    /// The command started an operation, which goes on after the command has returned, such as a build. Whether it succeeds is not known yet (AGENTS.md rule
    /// 30): the state of the feature says how the operation with this number went.
    Started {
        /// The operation's number, which is its own among the operations of the feature.
        operation: u64,
    },
    /// The command asks something first (QUESTION-061) and has done nothing that the question is about. It goes on when the question with this number is
    /// answered, or does nothing more when the answer is the way out.
    Asked {
        /// The number of the question, which is now open.
        question: u64,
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

impl fmt::Debug for CommandOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Completed => formatter.write_str("Completed"),
            Self::Started { operation } => formatter.debug_struct("Started").field("operation", operation).finish(),
            Self::Asked { question } => formatter.debug_struct("Asked").field("question", question).finish(),
            Self::NotImplemented { message } => formatter.debug_struct("NotImplemented").field("message", message).finish(),
            Self::Failed { .. } => formatter.debug_struct("Failed").finish_non_exhaustive(),
            Self::Unknown => formatter.write_str("Unknown"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/command_outcome.rs"]
mod tests;
