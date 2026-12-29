//! The [`OperationKind`] type.

use crate::GitOperation;

/// What an operation does, without its files and texts, and the words for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationKind {
    /// It stages files.
    Stage,
    /// It unstages files.
    Unstage,
    /// It makes a commit.
    Commit,
    /// It sets the name and the e-mail address of commits.
    SetIdentity,
    /// It undoes changes.
    UndoChanges,
    /// It adds lines to `.gitignore` and maybe stops tracking a file.
    Ignore,
    /// It deletes a new file.
    DeleteFile,
    /// It sets changes aside in a stash.
    Stash,
    /// It brings the changes of a stash back and keeps the stash.
    ApplyStash,
    /// It brings the changes of a stash back and removes the stash.
    PopStash,
    /// It deletes one stash.
    DropStash,
    /// It deletes all stashes.
    DropAllStashes,
    /// It puts a dropped stash back.
    RestoreStash,
    /// It merges a branch into the current one.
    Merge,
    /// It rebases the current branch onto another.
    Rebase,
    /// It checks out a branch.
    Checkout,
    /// It stashes changes and switches branches with them.
    SwitchWithStash,
    /// It makes a branch.
    NewBranch,
    /// It renames a branch.
    RenameBranch,
    /// It deletes a branch.
    DeleteBranch,
    /// It makes a deleted branch again.
    RestoreBranch,
    /// It fetches from a server.
    Fetch,
    /// It pulls from a server.
    Pull,
    /// It pushes to a server.
    Push,
    /// It pushes the tags to a server.
    PushTags,
    /// It syncs with a server.
    Sync,
    /// It force pushes to a server.
    ForcePush,
    /// It commits and then pushes.
    CommitAndPush,
    /// It commits and then syncs.
    CommitAndSync,
    /// It aborts the operation in progress.
    AbortOperation,
    /// It continues the operation in progress.
    ContinueOperation,
    /// It skips the commit that an operation stopped at.
    SkipCommit,
    /// It replaces a file in conflict by one side's version.
    ResolveConflict,
    /// It writes the result of a merge editor into the file in conflict.
    AcceptMerge,
    /// It adds a remote.
    AddRemote,
    /// It changes a remote.
    EditRemote,
    /// It removes a remote.
    RemoveRemote,
    /// It deletes a branch on a server.
    DeleteRemoteBranch,
    /// It checks a commit out without a branch.
    CheckoutCommit,
    /// It reverts a commit.
    RevertCommit,
    /// It resets the branch.
    ResetBranch,
    /// It cherry-picks a commit.
    CherryPick,
    /// It squashes commits into one.
    Squash,
    /// It creates a tag.
    NewTag,
    /// It deletes a tag.
    DeleteTag,
    /// It pushes a tag to the server.
    PushTag,
    /// It stops a branch following one on the server.
    UnsetUpstream,
    /// It replaces the message of the newest commit.
    AmendMessage,
    /// It moves the branch back after a reset, a squash or an amend.
    UndoBranchChange,
}

impl OperationKind {
    /// Returns the kind of `operation`.
    pub(crate) const fn of(operation: &GitOperation) -> Self {
        match operation {
            GitOperation::Stage { .. } | GitOperation::StagePart { .. } => Self::Stage,
            GitOperation::Unstage { .. } | GitOperation::UnstagePart { .. } => Self::Unstage,
            GitOperation::Commit { .. } | GitOperation::Amend { .. } => Self::Commit,
            GitOperation::SetIdentity { .. } => Self::SetIdentity,
            GitOperation::UndoChanges { .. } => Self::UndoChanges,
            GitOperation::Ignore { .. } => Self::Ignore,
            GitOperation::DeleteFile { .. } => Self::DeleteFile,
            GitOperation::Stash { .. } => Self::Stash,
            GitOperation::ApplyStash { .. } => Self::ApplyStash,
            GitOperation::PopStash { .. } => Self::PopStash,
            GitOperation::DropStash { .. } => Self::DropStash,
            GitOperation::DropAllStashes => Self::DropAllStashes,
            GitOperation::RestoreStash { .. } => Self::RestoreStash,
            GitOperation::Merge { .. } => Self::Merge,
            GitOperation::Rebase { .. } => Self::Rebase,
            GitOperation::SwitchWithStash { .. } | GitOperation::CheckoutRemoteWithStash { .. } => Self::SwitchWithStash,
            GitOperation::CheckoutBranch { .. } | GitOperation::CheckoutRemoteBranch { .. } => Self::Checkout,
            GitOperation::CreateBranch { .. } => Self::NewBranch,
            GitOperation::RenameBranch { .. } => Self::RenameBranch,
            GitOperation::DeleteBranch { .. } => Self::DeleteBranch,
            GitOperation::RestoreBranch { .. } => Self::RestoreBranch,
            GitOperation::Fetch { .. } => Self::Fetch,
            GitOperation::Pull { .. } => Self::Pull,
            GitOperation::Push { .. } => Self::Push,
            GitOperation::PushTags { .. } => Self::PushTags,
            GitOperation::ForcePush { .. } => Self::ForcePush,
            GitOperation::Sync { .. } => Self::Sync,
            GitOperation::CommitAndPush { .. } => Self::CommitAndPush,
            GitOperation::CommitAndSync { .. } => Self::CommitAndSync,
            GitOperation::AbortOperation { .. } => Self::AbortOperation,
            GitOperation::ContinueOperation { .. } => Self::ContinueOperation,
            GitOperation::SkipCommit { .. } => Self::SkipCommit,
            GitOperation::ResolveConflict { .. } => Self::ResolveConflict,
            GitOperation::AcceptMerge { .. } => Self::AcceptMerge,
            GitOperation::AddRemote { .. } => Self::AddRemote,
            GitOperation::EditRemote { .. } => Self::EditRemote,
            GitOperation::RemoveRemote { .. } => Self::RemoveRemote,
            GitOperation::DeleteRemoteBranch { .. } => Self::DeleteRemoteBranch,
            GitOperation::CheckoutCommit { .. } => Self::CheckoutCommit,
            GitOperation::RevertCommit { .. } => Self::RevertCommit,
            GitOperation::ResetBranch { .. } => Self::ResetBranch,
            GitOperation::CherryPickCommit { .. } => Self::CherryPick,
            GitOperation::SquashCommits { .. } => Self::Squash,
            GitOperation::NewTag { .. } => Self::NewTag,
            GitOperation::DeleteTag { .. } => Self::DeleteTag,
            GitOperation::PushTag { .. } => Self::PushTag,
            GitOperation::UnsetUpstream { .. } => Self::UnsetUpstream,
            GitOperation::AmendMessage { .. } => Self::AmendMessage,
            GitOperation::UndoBranchChange { .. } => Self::UndoBranchChange,
        }
    }

    /// Returns the name that states use.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Unstage => "unstage",
            Self::Commit => "commit",
            Self::SetIdentity => "set-identity",
            Self::UndoChanges => "undo-changes",
            Self::Ignore => "ignore",
            Self::DeleteFile => "delete-file",
            Self::Stash => "stash",
            Self::ApplyStash => "apply-stash",
            Self::PopStash => "pop-stash",
            Self::DropStash => "drop-stash",
            Self::DropAllStashes => "drop-all-stashes",
            Self::RestoreStash => "restore-dropped-stash",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::SwitchWithStash => "switch-with-stash",
            Self::Checkout => "checkout",
            Self::NewBranch => "new-branch",
            Self::RenameBranch => "rename-branch",
            Self::DeleteBranch => "delete-branch",
            Self::RestoreBranch => "restore-branch",
            Self::Fetch => "fetch",
            Self::Pull => "pull",
            Self::Push => "push",
            Self::PushTags => "push-tags",
            Self::ForcePush => "force-push",
            Self::Sync => "sync",
            Self::CommitAndPush => "commit-and-push",
            Self::CommitAndSync => "commit-and-sync",
            Self::AbortOperation => "abort-operation",
            Self::ContinueOperation => "continue-operation",
            Self::SkipCommit => "skip-commit",
            Self::ResolveConflict => "resolve-conflict",
            Self::AcceptMerge => "accept-merge",
            Self::AddRemote => "add-remote",
            Self::EditRemote => "edit-remote",
            Self::RemoveRemote => "remove-remote",
            Self::DeleteRemoteBranch => "delete-remote-branch",
            Self::CheckoutCommit => "checkout-commit",
            Self::RevertCommit => "revert-commit",
            Self::ResetBranch => "reset-branch",
            Self::CherryPick => "cherry-pick",
            Self::Squash => "squash",
            Self::NewTag => "new-tag",
            Self::DeleteTag => "delete-tag",
            Self::PushTag => "push-tag",
            Self::UnsetUpstream => "unset-upstream",
            Self::AmendMessage => "amend-message",
            Self::UndoBranchChange => "undo-branch-change",
        }
    }

    /// Returns what goes on while such an operation runs, as the beginning of a sentence.
    pub(crate) const fn activity(self) -> &'static str {
        match self {
            Self::Stage => "Staging files",
            Self::Unstage => "Unstaging files",
            Self::Commit | Self::CommitAndPush | Self::CommitAndSync => "Committing",
            Self::SetIdentity => "Setting the name and e-mail address",
            Self::UndoChanges => "Undoing changes",
            Self::Ignore => "Updating .gitignore",
            Self::DeleteFile => "Deleting the file",
            Self::Stash => "Stashing changes",
            Self::ApplyStash => "Applying the stash",
            Self::PopStash => "Popping the stash",
            Self::DropStash => "Dropping the stash",
            Self::DropAllStashes => "Dropping all stashes",
            Self::RestoreStash => "Restoring the dropped stash",
            Self::Merge => "Merging",
            Self::Rebase => "Rebasing",
            Self::SwitchWithStash => "Stashing changes and switching",
            Self::Checkout => "Checking out the branch",
            Self::NewBranch => "Creating the branch",
            Self::RenameBranch => "Renaming the branch",
            Self::DeleteBranch => "Deleting the branch",
            Self::RestoreBranch => "Restoring the branch",
            Self::Fetch => "Fetching",
            Self::Pull => "Pulling",
            Self::Push => "Pushing",
            Self::PushTags => "Pushing tags",
            Self::ForcePush => "Force pushing",
            Self::Sync => "Syncing",
            Self::AbortOperation => "Aborting",
            Self::ContinueOperation => "Continuing",
            Self::SkipCommit => "Skipping",
            Self::ResolveConflict => "Resolving the conflict",
            Self::AcceptMerge => "Accepting the merge",
            Self::AddRemote => "Adding the remote",
            Self::EditRemote => "Changing the remote",
            Self::RemoveRemote => "Removing the remote",
            Self::DeleteRemoteBranch => "Deleting the branch on the server",
            Self::CheckoutCommit => "Checking out the commit",
            Self::RevertCommit => "Reverting the commit",
            Self::ResetBranch => "Resetting the branch",
            Self::CherryPick => "Cherry-picking the commit",
            Self::Squash => "Squashing the commits",
            Self::NewTag => "Creating the tag",
            Self::DeleteTag => "Deleting the tag",
            Self::PushTag => "Pushing the tag",
            Self::UnsetUpstream => "Unsetting the upstream branch",
            Self::AmendMessage => "Amending the commit message",
            Self::UndoBranchChange => "Undoing the branch change",
        }
    }

    /// Returns what did not work when such an operation failed, as a sentence without its end.
    pub(crate) const fn failure(self) -> &'static str {
        match self {
            Self::Stage => "Could not stage the files",
            Self::Unstage => "Could not unstage the files",
            Self::Commit | Self::CommitAndPush | Self::CommitAndSync => "Could not commit",
            Self::SetIdentity => "Could not set the name and e-mail address",
            Self::UndoChanges => "Could not undo the changes",
            Self::Ignore => "Could not ignore the files",
            Self::DeleteFile => "Could not delete the file",
            Self::Stash => "Could not stash the changes",
            Self::ApplyStash => "Could not apply the stash",
            Self::PopStash => "Could not pop the stash",
            Self::DropStash => "Could not drop the stash",
            Self::DropAllStashes => "Could not drop the stashes",
            Self::RestoreStash => "Could not restore the dropped stash",
            Self::Merge => "Could not merge",
            Self::Rebase => "Could not rebase",
            Self::SwitchWithStash => "Could not switch with the changes",
            Self::Checkout => "Could not check out the branch",
            Self::NewBranch => "Could not create the branch",
            Self::RenameBranch => "Could not rename the branch",
            Self::DeleteBranch => "Could not delete the branch",
            Self::RestoreBranch => "Could not restore the branch",
            Self::Fetch => "Could not fetch",
            Self::Pull => "Could not pull",
            Self::Push => "Could not push",
            Self::PushTags => "Could not push the tags",
            Self::ForcePush => "Could not force push",
            Self::Sync => "Could not sync",
            Self::AbortOperation => "Could not abort the operation",
            Self::ContinueOperation => "Could not continue the operation",
            Self::SkipCommit => "Could not skip the commit",
            Self::ResolveConflict => "Could not resolve the conflict",
            Self::AcceptMerge => "Could not accept the merge",
            Self::AddRemote => "Could not add the remote",
            Self::EditRemote => "Could not change the remote",
            Self::RemoveRemote => "Could not remove the remote",
            Self::DeleteRemoteBranch => "Could not delete the branch on the server",
            Self::CheckoutCommit => "Could not check out the commit",
            Self::RevertCommit => "Could not revert the commit",
            Self::ResetBranch => "Could not reset the branch",
            Self::CherryPick => "Could not cherry-pick the commit",
            Self::Squash => "Could not squash the commits",
            Self::NewTag => "Could not create the tag",
            Self::DeleteTag => "Could not delete the tag",
            Self::PushTag => "Could not push the tag",
            Self::UnsetUpstream => "Could not unset the upstream branch",
            Self::AmendMessage => "Could not amend the commit message",
            Self::UndoBranchChange => "Could not undo the branch change",
        }
    }

    /// Returns whether an operation of this kind is so short that another one of `following` may wait for its turn behind it (GITBASE-030).
    pub(crate) const fn lets_wait(self, following: Self) -> bool {
        matches!((self, following), (Self::Stage | Self::Unstage, Self::Stage | Self::Unstage))
    }
}

#[cfg(test)]
#[path = "../tests/unit/operation_kind.rs"]
mod tests;
