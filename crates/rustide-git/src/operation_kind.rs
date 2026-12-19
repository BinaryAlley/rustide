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
}

impl OperationKind {
    /// Returns the kind of `operation`.
    pub(crate) const fn of(operation: &GitOperation) -> Self {
        match operation {
            GitOperation::Stage { .. } => Self::Stage,
            GitOperation::Unstage { .. } => Self::Unstage,
            GitOperation::Commit { .. } => Self::Commit,
            GitOperation::SetIdentity { .. } => Self::SetIdentity,
        }
    }

    /// Returns the name that states use.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Unstage => "unstage",
            Self::Commit => "commit",
            Self::SetIdentity => "set-identity",
        }
    }

    /// Returns what goes on while such an operation runs, as the beginning of a sentence.
    pub(crate) const fn activity(self) -> &'static str {
        match self {
            Self::Stage => "Staging files",
            Self::Unstage => "Unstaging files",
            Self::Commit => "Committing",
            Self::SetIdentity => "Setting the name and e-mail address",
        }
    }

    /// Returns what did not work when such an operation failed, as a sentence without its end.
    pub(crate) const fn failure(self) -> &'static str {
        match self {
            Self::Stage => "Could not stage the files",
            Self::Unstage => "Could not unstage the files",
            Self::Commit => "Could not commit",
            Self::SetIdentity => "Could not set the name and e-mail address",
        }
    }

    /// Returns whether an operation of this kind is so short that another one of `following` may wait for its turn behind it (GITBASE-030).
    pub(crate) const fn lets_wait(self, following: Self) -> bool {
        matches!((self, following), (Self::Stage | Self::Unstage, Self::Stage | Self::Unstage))
    }
}
