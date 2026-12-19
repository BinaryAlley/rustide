//! The commands of Git, and the permission that agents need for some of them.

use rustide_commands::{AgentAccess, AgentPermission, CommandId, PermissionNeed};

/// Reads the whole state of the repository again (GITBASE-014).
pub(crate) const REFRESH: CommandId = CommandId::new("git.refresh");

/// Replaces the text of the message box.
pub(crate) const SET_COMMIT_MESSAGE: CommandId = CommandId::new("git.set-commit-message");

/// Closes the message bar (GITBASE-034).
pub(crate) const CLOSE_MESSAGE: CommandId = CommandId::new("git.close-message");

/// Stops the operation that runs (GITBASE-032).
pub(crate) const CANCEL_OPERATION: CommandId = CommandId::new("git.cancel-operation");

/// Making, changing and removing commits (ADR 0006, MCPOPTIONS-022).
pub const COMMIT: AgentPermission = AgentPermission {
    name: "Commit",
    description: "Agents may make, change and remove commits in your name. This includes merging, rebasing, resetting, pulling from a server, and deleting branches and tags on this computer. A removed commit is hard to get back.",
};

/// What agents need for a command that always needs [`COMMIT`].
pub(crate) const NEEDS_COMMIT: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);
