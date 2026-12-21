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
/// Closes the branch picker (GITBRANCH-001, GITBRANCH-070).
pub(crate) const CLOSE_BRANCH_PICKER: CommandId = CommandId::new("git.close-branch-picker");

/// Chooses the tab of the branch picker (GITBRANCH-070).
pub(crate) const SELECT_BRANCH_TAB: CommandId = CommandId::new("git.select-branch-tab");

/// Puts text in the filter box of the branch picker (GITBRANCH-008, GITBRANCH-070).
pub(crate) const SET_BRANCH_FILTER: CommandId = CommandId::new("git.set-branch-filter");

/// Checks out a branch (GITBRANCH-020, GITBRANCH-070).
pub(crate) const CHECKOUT_BRANCH: CommandId = CommandId::new("git.checkout-branch");

/// Renames a local branch, or opens the dialog to rename it (GITBRANCH-050, GITBRANCH-070).
pub(crate) const RENAME_BRANCH: CommandId = CommandId::new("git.rename-branch");

/// Deletes a local branch after asking (GITBRANCH-052, GITBRANCH-070).
pub(crate) const DELETE_BRANCH: CommandId = CommandId::new("git.delete-branch");

/// Makes a deleted branch again (GITBRANCH-054, GITBRANCH-070).
pub(crate) const RESTORE_DELETED_BRANCH: CommandId = CommandId::new("git.restore-deleted-branch");

/// Puts text in the name box of the open branch dialog (GITBRANCH-041).
pub(crate) const SET_BRANCH_DIALOG_NAME: CommandId = CommandId::new("git.set-branch-dialog-name");

/// Chooses the branch that the New Branch dialog starts at (GITBRANCH-040).
pub(crate) const SET_BRANCH_DIALOG_BASE: CommandId = CommandId::new("git.set-branch-dialog-base");

/// Ticks or unticks "Checkout branch" in the New Branch dialog (GITBRANCH-040).
pub(crate) const TOGGLE_BRANCH_DIALOG_CHECKOUT: CommandId = CommandId::new("git.toggle-branch-dialog-checkout");

/// Ticks or unticks "Track remote branch" in the New Branch dialog (GITBRANCH-040).
pub(crate) const TOGGLE_BRANCH_DIALOG_TRACK: CommandId = CommandId::new("git.toggle-branch-dialog-track");

/// Opens or closes the "Based on:" list of the New Branch dialog (GITBRANCH-040).
pub(crate) const TOGGLE_BRANCH_DIALOG_BASE_LIST: CommandId = CommandId::new("git.toggle-branch-dialog-base-list");

/// Chooses the tab of the "Based on:" list of the New Branch dialog (GITBRANCH-040).
pub(crate) const SELECT_BRANCH_DIALOG_TAB: CommandId = CommandId::new("git.select-branch-dialog-tab");

/// Puts text in the filter box of the "Based on:" list of the New Branch dialog (GITBRANCH-040).
pub(crate) const SET_BRANCH_DIALOG_FILTER: CommandId = CommandId::new("git.set-branch-dialog-filter");

/// Closes the open branch dialog without doing anything (GITBRANCH-040, GITBRANCH-050).
pub(crate) const CANCEL_BRANCH_DIALOG: CommandId = CommandId::new("git.cancel-branch-dialog");

/// Deletes a branch on a server, which comes in stage 4 (GITBRANCH-053).
pub(crate) const DELETE_REMOTE_BRANCH: CommandId = CommandId::new("git.delete-remote-branch");

/// Compares a branch with the current one, which comes with L1 (GITLINK-016).
pub(crate) const COMPARE_WITH_CURRENT_BRANCH: CommandId = CommandId::new("git.compare-with-current-branch");

/// Pins a branch to the top of the picker, which comes in stage 7 (GITBRANCH-011).
pub(crate) const PIN_BRANCH: CommandId = CommandId::new("git.pin-branch");

/// Merges a branch into the current one, which comes in stage 5 (GITBRANCH-060).
pub(crate) const MERGE_BRANCH: CommandId = CommandId::new("git.merge-branch");

/// Rebases the current branch onto another, which comes in stage 5 (GITBRANCH-061).
pub(crate) const REBASE_ONTO_BRANCH: CommandId = CommandId::new("git.rebase-onto-branch");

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
