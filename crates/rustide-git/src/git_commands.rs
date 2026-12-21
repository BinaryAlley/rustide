//! The commands of Git, and the permission that agents need for some of them.

use rustide_commands::{AgentAccess, AgentPermission, CommandId, PermissionNeed};
use rustide_user_interface::{AgentPermissionEntry, GroupPlace};

/// Reads the whole state of the repository again (GITBASE-014).
pub(crate) const REFRESH: CommandId = CommandId::new("git.refresh");

/// Replaces the text of the message box.
pub(crate) const SET_COMMIT_MESSAGE: CommandId = CommandId::new("git.set-commit-message");

/// Reads the files of a commit or stash (GITHISTORY-091, GITSTASH-030).
pub(crate) const COMMIT_FILES: CommandId = CommandId::new("git.commit-files");

/// Opens the details of a stash in their tool window (GITSTASH-026).
pub(crate) const VIEW_STASH_CHANGES: CommandId = CommandId::new("git.view-stash-changes");

/// Closes the message bar (GITBASE-034).
pub(crate) const CLOSE_MESSAGE: CommandId = CommandId::new("git.close-message");

/// Stops the operation that runs (GITBASE-032).
pub(crate) const CANCEL_OPERATION: CommandId = CommandId::new("git.cancel-operation");

/// Shows the Git Changes window, which registers it with itself (GITBAR-010).
pub(crate) const VIEW_GIT_CHANGES: CommandId = CommandId::new("view.git-changes");

/// Shows the Git Repository window, which registers it with itself (GITBAR-012).
pub(crate) const VIEW_GIT_REPOSITORY: CommandId = CommandId::new("view.git-repository");

/// Opens the list of the branches above the status bar (GITBAR-011).
pub(crate) const SHOW_BRANCH_PICKER: CommandId = CommandId::new("git.show-branch-picker");

/// Opens the list of the repositories that Rustide knows above the status bar (GITBAR-013).
pub(crate) const SHOW_REPOSITORY_PICKER: CommandId = CommandId::new("git.show-repository-picker");

/// Closes the repository picker (GITBAR-013).
pub(crate) const CLOSE_REPOSITORY_PICKER: CommandId = CommandId::new("git.close-repository-picker");

/// Switches the Git parts to one of the repositories that Rustide knows (GITBAR-013).
pub(crate) const SWITCH_REPOSITORY: CommandId = CommandId::new("git.switch-repository");

/// The command of Git > Local Repositories... (GITMENU-005).
pub(crate) const SHOW_LOCAL_REPOSITORIES: CommandId = CommandId::new("git.show-local-repositories");

/// The label of Git > Local Repositories... and of its command (GITMENU-001).
pub(crate) const LOCAL_REPOSITORIES_LABEL: &str = "Local Repositories...";

/// Making, changing and removing commits (ADR 0006, MCPOPTIONS-022).
pub const COMMIT: AgentPermission = AgentPermission {
    name: "Commit",
    description: "Agents may make, change and remove commits in your name. This includes merging, rebasing, resetting, pulling from a server, and deleting branches and tags on this computer. A removed commit is hard to get back.",
};

/// [`COMMIT`] with its place in the options window, before the permission Push.
pub(crate) const COMMIT_ENTRY: AgentPermissionEntry = AgentPermissionEntry {
    permission: COMMIT,
    group: "Git",
    place: GroupPlace::new(100),
    setting: "mcp.allow-commit",
    risk: "make, change and remove commits in your name",
};

/// What agents need for a command that always needs [`COMMIT`].
pub(crate) const NEEDS_COMMIT: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);
