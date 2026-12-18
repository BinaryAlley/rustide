//! The [`AutomationRequest`] type.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A request to a running Rustide: list or run commands, list or read state.
///
/// Wire format, one JSON object per line: `{"type":"runCommand","body":{"command":"file.exit","arguments":{}}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum AutomationRequest {
    /// Lists every registered command.
    ListCommands,
    /// Runs a command, as if the user chose it.
    RunCommand {
        /// The command's identifier, such as `file.open-project-solution`.
        command: String,
        /// The arguments, by parameter name.
        #[serde(default)]
        arguments: BTreeMap<String, String>,
    },
    /// Lists every registered state.
    ListStates,
    /// Reads one state, or a part of the list of a long one.
    ReadState {
        /// The state's identifier, such as `solution-explorer.tree`.
        state: String,
        /// The position of the first item to return, counted from 0. Only a long state takes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<usize>,
        /// The most items to return. Only a long state takes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<usize>,
    },
}

#[cfg(test)]
#[path = "../tests/unit/automation_request.rs"]
mod tests;
