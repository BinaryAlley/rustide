//! The [`RepositoryReading`] type.

use crate::{GitMessage, GitVersion, RepositorySnapshot};

/// What a read of the solution's repository found (GITBASE-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepositoryReading {
    /// The repository and its state.
    Ready(Box<RepositorySnapshot>),
    /// The folder is in no repository, or the repository above it ignores it.
    NoRepository,
    /// There is no Git program on this computer.
    GitNotFound,
    /// The Git program is older than Rustide needs.
    GitTooOld {
        /// Its version.
        installed: GitVersion,
        /// The oldest version that will do.
        needed: GitVersion,
    },
    /// There is a repository, and Git cannot read it, or refuses to (GITBASE-006).
    Unreadable {
        /// What Git said.
        message: GitMessage,
    },
}

impl RepositoryReading {
    /// Returns the repository, when it is there and can be read.
    pub(crate) const fn snapshot(&self) -> Option<&RepositorySnapshot> {
        match self {
            Self::Ready(snapshot) => Some(snapshot),
            Self::NoRepository | Self::GitNotFound | Self::GitTooOld { .. } | Self::Unreadable { .. } => None,
        }
    }
}
