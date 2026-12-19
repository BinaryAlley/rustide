//! The [`AutomationResponse`] and [`RunOutcome`] types.

use serde::{Deserialize, Serialize};

use crate::{CommandDescription, StateDescription};

/// The answer to an [`crate::AutomationRequest`].
///
/// Wire format, one JSON object per line: `{"type":"commandRun","body":{"outcome":{"kind":"completed","statusMessage":"Ready"}}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum AutomationResponse {
    /// The registered commands, sorted by identifier.
    Commands {
        /// The commands.
        commands: Vec<CommandDescription>,
    },
    /// What running a command did.
    CommandRun {
        /// The outcome.
        outcome: RunOutcome,
    },
    /// The registered states, sorted by identifier.
    States {
        /// The states.
        states: Vec<StateDescription>,
    },
    /// The current value of one state.
    State {
        /// The state's identifier.
        state: String,
        /// Its value.
        value: serde_json::Value,
    },
    /// The request was refused or could not be understood.
    Error {
        /// Why, in a sentence.
        message: String,
    },
}

/// What running a command did. Only [`RunOutcome::Completed`] means the command did its work, and [`RunOutcome::Started`] that it began
/// it (AGENTS.md rule 30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum RunOutcome {
    /// The command ran. Work it started in the background, such as loading a solution, may still be going on; read
    /// the state to follow it.
    Completed {
        /// The status bar text after the command ran.
        #[serde(rename = "statusMessage")]
        status_message: String,
    },
    /// The command started an operation that goes on; the feature's state says under this number how it went.
    Started {
        /// The operation's number.
        operation: u64,
    },
    /// The command asks something first and has done nothing yet that the question is about. It goes on once the question is answered (QUESTION-064).
    Asked {
        /// The question's number.
        question: u64,
        /// What that means and how to go on, in sentences.
        message: String,
    },
    /// The command does nothing yet.
    NotImplemented {
        /// The message the user would see.
        message: String,
    },
    /// The command could not run: wrong arguments, a refused path, or a state that does not allow it.
    Failed {
        /// Why, in a sentence.
        message: String,
    },
    /// No command has this identifier.
    UnknownCommand,
}

#[cfg(test)]
#[path = "../tests/unit/automation_response.rs"]
mod tests;
