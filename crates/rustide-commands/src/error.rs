//! The [`CommandError`] type.

use crate::CommandId;

/// Why a command could not be registered or run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// Another command already has this identifier.
    #[error("a command with the id {id} is already registered")]
    DuplicateId {
        /// The identifier.
        id: CommandId,
    },
    /// Another permission already has this name.
    #[error("a permission with the name {name} is already registered")]
    DuplicatePermission {
        /// The name.
        name: &'static str,
    },
    /// The setting of a permission could be changed by agents.
    #[error("the setting {setting} of the permission {name} is not closed to agents, because its name does not begin with mcp.allow-")]
    UnprotectedPermission {
        /// The permission's name.
        name: &'static str,
        /// The setting's name.
        setting: &'static str,
    },
    /// An argument names no parameter of the command.
    #[error("the command {id} takes no argument named {name}")]
    UnknownArgument {
        /// The command.
        id: CommandId,
        /// The argument's name.
        name: String,
    },
    /// A required parameter has no argument.
    #[error("the command {id} needs the argument {name}")]
    MissingArgument {
        /// The command.
        id: CommandId,
        /// The parameter's name.
        name: &'static str,
    },
}
