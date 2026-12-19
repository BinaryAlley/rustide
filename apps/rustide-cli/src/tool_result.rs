//! The [`ToolResult`] type.

use rustide_automation::RunOutcome;
use serde_json::{Value, json};

/// The answer to a `tools/call` request: one text, and whether it reports a failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolResult {
    /// The text the tool returns.
    text: String,
    /// Whether the tool failed or did nothing. Only a tool that did its work is not an error (AGENTS.md rule 30).
    is_error: bool,
}

impl ToolResult {
    /// Creates the result of a tool that did its work and returned `text`.
    pub(crate) const fn success(text: String) -> Self {
        Self { text, is_error: false }
    }

    /// Creates the result of a tool that failed or did nothing, for the reason `text`.
    pub(crate) const fn failure(text: String) -> Self {
        Self { text, is_error: true }
    }

    /// Creates the result of running a command that ended with `outcome`, with the outcome as JSON for its text.
    ///
    /// Only [`RunOutcome::Completed`], [`RunOutcome::Started`] and [`RunOutcome::Asked`], which goes on once the question is answered, are no errors.
    pub(crate) fn from_run_outcome(outcome: &RunOutcome) -> Self {
        let is_error = match outcome {
            RunOutcome::Completed { .. } | RunOutcome::Started { .. } | RunOutcome::Asked { .. } => false,
            RunOutcome::NotImplemented { .. } | RunOutcome::Failed { .. } | RunOutcome::UnknownCommand => true,
        };
        match serde_json::to_string(outcome) {
            Ok(text) => Self { text, is_error },
            Err(error) => Self::failure(format!("the command ran, but its outcome cannot be written as JSON: {error}")),
        }
    }

    /// Returns the result object `tools/call` sends.
    pub(crate) fn to_json(&self) -> Value {
        json!({ "content": [{ "type": "text", "text": self.text }], "isError": self.is_error })
    }
}

#[cfg(test)]
#[path = "../tests/unit/tool_result.rs"]
mod tests;
