//! The [`RemoteAhead`] type.

use crate::ServerCommit;

/// The commits that a branch of a remote has and the checked-out branch does not (GITREMOTE-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAhead {
    /// The remote's name.
    pub remote: String,
    /// The branch's name on the server, without the remote's name before it.
    pub branch: String,
    /// The commits that only the branch on the server has, newest first.
    pub commits: Vec<ServerCommit>,
}
