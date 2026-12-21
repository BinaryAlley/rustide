//! The [`GitOperation`] type and what can come out of one.

use std::path::{Path, PathBuf};

use rustide_platform::path_from_bytes;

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
    /// Writes the name and the e-mail address of the user's commits into Git's own configuration (GITBASE-043, GITBASE-096).
    SetIdentity {
        /// The name.
        name: String,
        /// The e-mail address.
        email: String,
        /// Where Git keeps them: for all repositories, or for this one only.
        scope: IdentityScope,
    },
    /// Puts files of the Changes section back to their staged content or, when they have none, to their content in the last commit, and deletes new files
    /// (GITCHANGES-062).
    UndoChanges {
        /// Files that Git knows: their content goes back to the index or the last commit.
        restore: Vec<RepositoryPath>,
        /// New files that Git does not know yet: they are deleted, into the recycle bin where there is one.
        delete: Vec<RepositoryPath>,
    },
    /// Adds lines to `.gitignore` and, when `untrack` names a file, stops Git from tracking it without deleting it (GITCHANGES-065, GITCHANGES-083).
    Ignore {
        /// The lines to add, as `.gitignore` patterns.
        entries: Vec<String>,
        /// The file whose index entry is removed, keeping it on disk.
        untrack: Option<RepositoryPath>,
    },
    /// Deletes a new file that Git does not know yet (GITCHANGES-083).
    DeleteFile {
        /// The file's path.
        path: RepositoryPath,
    },
    /// Makes a commit that replaces the last one (GITCHANGES-070).
    Amend {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
    },
    /// Sets changes aside in a stash (GITSTASH-010, GITSTASH-011).
    Stash {
        /// The message of the stash; empty lets Git write its own description (GITSTASH-011).
        message: String,
        /// What goes into the stash and what stays.
        kind: StashKind,
    },
    /// Brings the changes of a stash back and keeps the stash (GITSTASH-021).
    ApplyStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
        /// How what was staged comes back.
        mode: StashApplyMode,
    },
    /// Brings the changes of a stash back and removes the stash afterwards (GITSTASH-021).
    PopStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
        /// How what was staged comes back.
        mode: StashApplyMode,
    },
    /// Deletes one stash (GITSTASH-024).
    DropStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
    },
    /// Deletes all stashes (GITSTASH-024).
    DropAllStashes,
    /// Puts a dropped stash back into the list (GITSTASH-024).
    RestoreStash {
        /// The commit id of the stash that was dropped.
        id: String,
        /// The reflog subject that Git kept for it.
        subject: String,
    },
    /// Merges a branch into the current one (GITBRANCH-060).
    Merge {
        /// The branch to merge.
        branch: String,
        /// Whether Git makes the commit by itself when the merge has no conflict (GITBRANCH-060).
        is_commit_made: bool,
    },
    /// Puts the current branch's own commits on top of another branch (GITBRANCH-061).
    Rebase {
        /// The branch to rebase onto.
        branch: String,
    },
    /// Checks out a branch (GITBRANCH-020).
    Checkout {
        /// The branch to check out.
        branch: String,
    },
    /// Stashes the changes, checks a branch out or rebases onto one, and applies the changes again or leaves them in the stash (GITBRANCH-022,
    /// GITBRANCH-063).
    SwitchWithStash {
        /// The branch to check out or rebase onto.
        branch: String,
        /// Which of the two happens.
        kind: SwitchKind,
        /// Whether the changes are applied again afterwards.
        reapply: StashReapply,
    },
}

/// What a stash puts aside and what stays (GITSTASH-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashKind {
    /// Staged, unstaged and new files go into the stash, and the new ones leave the folder (--include-untracked).
    All,
    /// Staged changes stay in the files and in the index; new files that are not staged stay where they are (--keep-index).
    KeepStaged,
}

/// How applying a stash deals with what was staged (GITSTASH-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashApplyMode {
    /// Brings back staged what was staged (--index).
    RestoreStaged,
    /// Brings everything back unstaged.
    AllUnstaged,
}

/// Which switch stashed changes make way for (GITBRANCH-022, GITBRANCH-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchKind {
    /// Checking out a branch.
    Checkout,
    /// Rebasing the current branch onto another.
    Rebase,
}

/// Whether stashed changes are applied again after the switch (GITBRANCH-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashReapply {
    /// Applies them on the other branch.
    Reapply,
    /// Leaves them in the stash.
    Leave,
}

impl GitOperation {
    /// Returns the files on disk that the operation changes, as paths below `top_folder`, so that open documents can follow them (GITBASE-052).
    pub(crate) fn changed_paths(&self, top_folder: &Path) -> Vec<PathBuf> {
        let path_of = |path: &RepositoryPath| path_from_bytes(path.as_bytes()).map(|relative| top_folder.join(relative));
        let paths: Vec<Option<PathBuf>> = match self {
            Self::UndoChanges { restore, delete } => restore.iter().chain(delete).map(path_of).collect(),
            Self::Ignore { .. } => vec![Some(top_folder.join(".gitignore"))],
            Self::DeleteFile { path } => vec![path_of(path)],
            Self::Stage { .. }
            | Self::Unstage { .. }
            | Self::Commit { .. }
            | Self::SetIdentity { .. }
            | Self::Amend { .. }
            | Self::Stash { .. }
            | Self::ApplyStash { .. }
            | Self::PopStash { .. }
            | Self::DropStash { .. }
            | Self::DropAllStashes
            | Self::RestoreStash { .. }
            | Self::Merge { .. }
            | Self::Rebase { .. }
            | Self::Checkout { .. }
            | Self::SwitchWithStash { .. } => Vec::new(),
        };
        paths.into_iter().flatten().collect()
    }
}

/// Where Git keeps the name and the e-mail address of commits (GITBASE-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentityScope {
    /// Every repository: the user's own Git configuration, `git config --global`.
    AllRepositories,
    /// Only the repository that is open: its own Git configuration, `git config --local`.
    ThisRepository,
}

impl IdentityScope {
    /// Returns the name that comments, states and agents use: `all` or `repository`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AllRepositories => "all",
            Self::ThisRepository => "repository",
        }
    }

    /// Returns the scope that `name` names, with spaces around it aside, or `None` when it names none.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "all" => Some(Self::AllRepositories),
            "repository" => Some(Self::ThisRepository),
            _ => None,
        }
    }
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
    /// The operation stopped because changes do not fit: files are in conflict (GITCONFLICT-002, GITSTASH-022).
    Conflicts,
    /// Git refused to check out or rebase because uncommitted changes are in the way (GITBRANCH-022, GITBRANCH-063).
    ChangesInTheWay,
    /// Anything else.
    Other,
}
