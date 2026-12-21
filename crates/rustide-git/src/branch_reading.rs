//! The [`BranchListing`] type: what reading the branches of a repository found (GITBRANCH-071, GITBRANCH-072).

use crate::{BranchList, GitMessage};

/// What a read of the branches of a repository found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchListing {
    /// The branches and the commits that are on each local branch only.
    Ready(Box<BranchList>),
    /// Git could not list them.
    Unreadable {
        /// What Git said.
        message: GitMessage,
    },
}
