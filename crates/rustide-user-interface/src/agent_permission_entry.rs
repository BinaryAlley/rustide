//! The [`AgentPermissionEntry`] type.

use rustide_commands::AgentPermission;

use crate::GroupPlace;

/// A permission for AI agents with what the options window shows of it (MCPOPTIONS-022). [`crate::AgentPermissions`] documents the extension point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentPermissionEntry {
    /// The permission.
    pub permission: AgentPermission,
    /// The name of the group it is in: one of Rustide's own, or the feature's name.
    pub group: &'static str,
    /// Where it stands in the group, lower places first.
    pub place: GroupPlace,
    /// The name of its setting: `mcp.allow-` and the name in small letters, with a hyphen for each space.
    pub setting: &'static str,
    /// What an agent can do with it, in a few words that go on after the name, such as "close Rustide while you are working" (MCPOPTIONS-030).
    pub risk: &'static str,
}
