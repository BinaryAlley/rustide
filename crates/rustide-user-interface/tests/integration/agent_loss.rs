//! What an agent can lose while its work waits for its turn, for the tests of FILEOP-218.

use rustide_commands::{AgentConnectionId, AgentPermission};
use rustide_user_interface::{
    AgentConnections, FileChangesError,
    fixtures::{switch_agent_permissions_off, switch_mcp},
    permission_refusal,
};

use crate::global_shell::GlobalShell;

/// Something that an agent loses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentLoss {
    /// The user switches the permission off.
    Permission,
    /// The user switches MCP off.
    Mcp,
    /// Its connection ends.
    Connection,
}

impl AgentLoss {
    /// Everything that it can lose.
    pub(crate) const ALL: [Self; 3] = [Self::Permission, Self::Mcp, Self::Connection];

    /// Takes it away from the agent of `connection` in `shell`, whose work needs `permission`.
    pub(crate) fn happen(self, shell: &GlobalShell, connection: AgentConnectionId, permission: &AgentPermission) {
        shell.context.update(|app| match self {
            Self::Permission => switch_agent_permissions_off(app, &[permission.name]),
            Self::Mcp => switch_mcp(app, false),
            Self::Connection => AgentConnections::end(app, connection),
        });
    }

    /// Returns whether `error` says that it was lost by work that needs `permission`. Nobody hears it when the agent is gone.
    pub(crate) fn is_told_by(self, error: &FileChangesError, permission: &AgentPermission) -> bool {
        match (self, error) {
            (Self::Permission, FileChangesError::Refused { refusal }) => *refusal == permission_refusal(permission),
            (Self::Mcp, FileChangesError::Refused { refusal }) => refusal.contains("MCP was switched off meanwhile"),
            (Self::Connection, _) => true,
            (Self::Permission | Self::Mcp, _) => false,
        }
    }
}
