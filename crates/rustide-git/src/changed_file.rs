//! The [`ChangedFile`] type and what it says about a file.

use crate::RepositoryPath;

/// A file in one section of the changes. A file that was staged and changed again after that is in two sections, so there are two of these for it
/// (GITCHANGES-050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    /// The file's path.
    pub path: RepositoryPath,
    /// The path the file was renamed or copied from.
    pub old_path: Option<RepositoryPath>,
    /// The section that lists it.
    pub section: ChangeSection,
    /// What happened to it.
    pub kind: ChangeKind,
}

/// A section of the changes, in the order the sections are shown (GITCHANGES-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeSection {
    /// Files in conflict (GITCONFLICT-010).
    Unmerged,
    /// What the next commit will hold.
    Staged,
    /// Changes on disk that are not staged, and files Git does not know yet.
    Changes,
}

/// What happened to a changed file (GITCHANGES-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    /// Its content or its type changed.
    Modified,
    /// It is new: staged as new, or not known to Git yet.
    Added,
    /// It was deleted.
    Deleted,
    /// It was renamed or moved, and maybe changed as well.
    Renamed,
    /// It was copied from another file. Git looks for copies only when it is set up to (GITBASE-092).
    Copied,
    /// It is in conflict.
    InConflict(ConflictKind),
}

/// How both sides of a merge or the like disagree about a file (GITCONFLICT-011). "Current" is the side with the user's own commits, in a rebase as well
/// (GITCONFLICT-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    /// Both changed it.
    BothModified,
    /// Both added it.
    BothAdded,
    /// Both deleted it, for example by renaming it differently.
    BothDeleted,
    /// The current side changed it, the incoming one deleted it.
    DeletedByIncoming,
    /// The current side deleted it, the incoming one changed it.
    DeletedByCurrent,
    /// Only the current side added it.
    AddedByCurrent,
    /// Only the incoming side added it.
    AddedByIncoming,
}
