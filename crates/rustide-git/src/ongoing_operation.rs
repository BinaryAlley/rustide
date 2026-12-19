//! The [`OngoingOperation`] type.

/// A merge or the like that was started, by whatever program, and is not finished (GITCONFLICT-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OngoingOperation {
    /// What is in progress.
    pub kind: OngoingOperationKind,
    /// Which commit a rebase is at. Other operations have no steps.
    pub step: Option<OperationStep>,
    /// The side with the user's own commits: the name of the branch, or the short id of the commit when there is no branch (GITCONFLICT-023).
    pub current: String,
    /// The other side: the name of a branch that is at that commit, for a merge or rebase, or else the commit's short id.
    pub incoming: String,
}

/// The operations that can be in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OngoingOperationKind {
    /// Merging a branch or commit.
    Merge,
    /// Putting the commits of the branch on top of other ones.
    Rebase,
    /// Applying the changes of single commits.
    CherryPick,
    /// Taking back the changes of single commits.
    Revert,
}

/// How far a rebase is, such as 2 of 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationStep {
    /// The commit it is at, counted from 1.
    pub number: u64,
    /// How many commits there are.
    pub count: u64,
}
