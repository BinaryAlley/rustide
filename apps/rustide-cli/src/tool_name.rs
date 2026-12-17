//! The [`ToolName`] type.

/// The start of the name of every tool that runs a command.
const COMMAND_PREFIX: &str = "command_";
/// The start of the name of every tool that reads a state.
const STATE_PREFIX: &str = "state_";

/// What an MCP tool stands for: a command to run or a state to read.
///
/// A tool's name is its prefix followed by the identifier with every `.` replaced by `_`. Identifiers use only
/// lowercase letters, digits, `-` and `.`, so the name maps back to exactly one identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToolName {
    /// The tool runs a command.
    Command {
        /// The command's identifier, such as `file.open-project-solution`.
        command_id: String,
    },
    /// The tool reads a state.
    State {
        /// The state's identifier, such as `workspace.solution`.
        state_id: String,
    },
}

impl ToolName {
    /// Creates the tool name of the command `command_id`, or returns `None` when the identifier has a character no
    /// identifier may have, so that no name could map back to it.
    pub(crate) fn for_command(command_id: &str) -> Option<Self> {
        is_valid_id(command_id).then(|| Self::Command { command_id: command_id.to_owned() })
    }

    /// Creates the tool name of the state `state_id`, or returns `None` when the identifier has a character no
    /// identifier may have, so that no name could map back to it.
    pub(crate) fn for_state(state_id: &str) -> Option<Self> {
        is_valid_id(state_id).then(|| Self::State { state_id: state_id.to_owned() })
    }

    /// Returns what the tool named `name` stands for, or `None` when no command or state could have that name.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        if let Some(encoded_id) = name.strip_prefix(COMMAND_PREFIX) {
            return decode_id(encoded_id).map(|command_id| Self::Command { command_id });
        }
        name.strip_prefix(STATE_PREFIX).and_then(decode_id).map(|state_id| Self::State { state_id })
    }

    /// Returns the name MCP clients see.
    pub(crate) fn to_name(&self) -> String {
        match self {
            Self::Command { command_id } => format!("{COMMAND_PREFIX}{}", command_id.replace('.', "_")),
            Self::State { state_id } => format!("{STATE_PREFIX}{}", state_id.replace('.', "_")),
        }
    }
}

/// Returns whether `id` is non-empty and has only lowercase letters, digits, `-` and `.`.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-' || character == '.')
}

/// Returns the identifier `encoded_id` stands for, or `None` when it is empty or has a character other than lowercase
/// letters, digits, `-` and `_`.
fn decode_id(encoded_id: &str) -> Option<String> {
    let is_encoded_id = !encoded_id.is_empty()
        && encoded_id.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-' || character == '_');
    is_encoded_id.then(|| encoded_id.replace('_', "."))
}

#[cfg(test)]
#[path = "../tests/unit/tool_name.rs"]
mod tests;
