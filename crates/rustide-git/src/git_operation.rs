//! The [`GitOperation`] type and what can come out of one.

use crate::{GitMessage, RepositoryPath};

/// Something that changes the repository or the user's Git configuration (GITBASE-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitOperation {
    /// Puts the present content of files into the next commit (GITCHANGES-060). A file in conflict counts as resolved, unless it still holds conflict markers
    /// (GITCONFLICT-021).
    Stage {
        /// The files, none of them a folder or a pattern. A deleted file is staged as deleted.
        paths: Vec<RepositoryPath>,
    },
    /// Takes files out of the next commit and leaves them on disk as they are (GITCHANGES-061).
    Unstage {
        /// The files, none of them a folder or a pattern. For a renamed file both names are here.
        paths: Vec<RepositoryPath>,
    },
    /// Makes a commit, which also finishes a merge (GITCHANGES-037, GITCONFLICT-025).
    Commit {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
    },
    /// Writes the name and the e-mail address of the user's commits into the user's own Git configuration, for all repositories (GITBASE-096).
    SetIdentity {
        /// The name.
        name: String,
        /// The e-mail address.
        email: String,
    },
}

/// What a commit holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitScope {
    /// What is staged and nothing else.
    Staged,
    /// All changes on disk, new files included. When the commit fails, nothing is staged that was not staged before.
    AllChanges,
    /// As [`CommitScope::AllChanges`], without the files Git does not know yet (GITCHANGES-036).
    ChangesToKnownFiles,
}

/// How an operation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationOutcome {
    /// It did what it was to do.
    Succeeded {
        /// The short id of the commit it made, if it made one.
        commit: Option<String>,
    },
    /// It did not.
    Failed {
        /// Why.
        reason: FailureReason,
        /// Everything that Git and the user's hooks wrote.
        message: GitMessage,
    },
    /// It was cancelled, and the repository is as it was before.
    Cancelled,
}

/// Why an operation failed, as far as it makes a difference to what the user can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FailureReason {
    /// Git does not know who the author of the commit is (GITBASE-043).
    UnknownAuthor,
    /// Another Git program uses the repository, or one left its lock file behind. The message names the file (GITBASE-095).
    Locked,
    /// Anything else.
    Other,
}
