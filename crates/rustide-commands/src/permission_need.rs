//! The [`PermissionNeed`] type.

use crate::{AgentPermission, CommandArguments};

/// A permission that an agent needs to run a command, and when it needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionNeed {
    /// The command needs the permission whatever its arguments are.
    Always(&'static AgentPermission),
    /// The command needs the permission only when an argument has one of some values, such as the way to reset a branch that
    /// throws changes away.
    ForArgument {
        /// The permission.
        permission: &'static AgentPermission,
        /// The name of the parameter.
        parameter: &'static str,
        /// The values that need the permission, written exactly as the command takes them.
        values: &'static [&'static str],
    },
}

impl PermissionNeed {
    /// Returns the permission.
    pub const fn permission(&self) -> &'static AgentPermission {
        match self {
            Self::Always(permission) | Self::ForArgument { permission, .. } => permission,
        }
    }

    /// Returns whether a command run with `arguments` needs the permission.
    pub fn applies_to(&self, arguments: &CommandArguments) -> bool {
        match self {
            Self::Always(_) => true,
            Self::ForArgument { parameter, values, .. } => arguments.get(parameter).is_some_and(|value| values.contains(&value)),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/permission_need.rs"]
mod tests;
