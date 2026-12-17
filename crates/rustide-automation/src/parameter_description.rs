//! The [`ParameterDescription`] and [`ParameterType`] types.

use serde::{Deserialize, Serialize};

/// One input of a command, as automation shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterDescription {
    /// The name arguments use.
    pub name: String,
    /// What the input is, in a sentence.
    pub description: String,
    /// What the input holds.
    #[serde(rename = "type")]
    pub parameter_type: ParameterType,
    /// Whether the command needs it.
    pub is_required: bool,
}

/// What a command input holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParameterType {
    /// Any text.
    Text,
    /// A path on disk, which must lie inside the folders the agent was given.
    Path,
}
