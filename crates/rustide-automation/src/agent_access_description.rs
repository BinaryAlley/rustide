//! The [`AgentAccessDescription`] type.

use serde::{Deserialize, Serialize};

use crate::PermissionDescription;

/// Whether agents may run a command, as automation shows it (ADR 0006, point 6).
///
/// Wire format: `{"kind":"harmless"}`, `{"kind":"needsPermissions","permissions":[...]}` or `{"kind":"userOnly","reason":"..."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum AgentAccessDescription {
    /// Agents may always run the command.
    Harmless,
    /// Agents may run the command only while every permission that applies to its arguments is on.
    NeedsPermissions {
        /// The permissions.
        permissions: Vec<PermissionDescription>,
    },
    /// Agents may never run the command, and no permission changes that.
    UserOnly {
        /// Why, in a sentence.
        reason: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/agent_access_description.rs"]
mod tests;
