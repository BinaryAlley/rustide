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
}

impl OperationKind {
    /// Returns the kind of `operation`.
    pub(crate) const fn of(operation: &GitOperation) -> Self {
        match operation {
            GitOperation::Stage { .. } => Self::Stage,
            GitOperation::Unstage { .. } => Self::Unstage,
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
        }
    }

    /// Returns what goes on while such an operation runs, as the beginning of a sentence.
    pub(crate) const fn activity(self) -> &'static str {
        match self {
            Self::Stage => "Staging files",
            Self::Unstage => "Unstaging files",
            Self::Commit => "Committing",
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
        }
    }

    /// Returns what did not work when such an operation failed, as a sentence without its end.
    pub(crate) const fn failure(self) -> &'static str {
        match self {
            Self::Stage => "Could not stage the files",
            Self::Unstage => "Could not unstage the files",
            Self::Commit => "Could not commit",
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
        }
    }

    /// Returns whether an operation of this kind is so short that another one of `following` may wait for its turn behind it (GITBASE-030).
    pub(crate) const fn lets_wait(self, following: Self) -> bool {
        matches!((self, following), (Self::Stage | Self::Unstage, Self::Stage | Self::Unstage))
    }
}
