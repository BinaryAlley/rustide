//! The [`RepositoryReader`] trait.

use std::{fmt, path::Path};

use async_channel::Receiver;

use crate::{BranchListing, CommitFile, GitMessage, RepositoryPath, RepositoryReading};

/// Reads the state of repositories. [`crate::GitProgram`] does it with the installed Git.
pub trait RepositoryReader: fmt::Debug + Send + Sync {
    /// Starts reading the repository that `folder` is in and returns at once. Whoever calls it never has two reads running (GITBASE-013).
    fn start_read(&self, folder: &Path) -> RunningRead;

    /// Starts reading the local and remote branches of the repository whose top folder is `top_folder` (GITBRANCH-072). Whoever calls it never has two
    /// branch reads running at once.
    fn start_branch_read(&self, top_folder: &Path) -> RunningBranchRead;

    /// Reads the text of the file at `path` in `commit` of the repository at `top_folder`, with the conversions of a checkout, or returns `None` when it
    /// has no version there, Git cannot read it, or it is not text within the size that change marks cover (GITLINK-030, GITLINK-032, GITLINK-034). Where
    /// file names ignore letter case, another spelling of `path` names the committed file too. Blocks, so it is called on a background thread (AGENTS.md
    /// rule 24).
    fn read_committed_file(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String>;

    /// Reads the files that the commit or stash `commit` changes in the repository at `top_folder`, with what happened to each (GITHISTORY-091,
    /// GITSTASH-026). Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what Git wrote when it could not list the files.
    fn read_commit_files(&self, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage>;
}

/// A read that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there. A closure or task that only uses [`RunningRead::result`] takes only that field with it, and the rest is
/// dropped where the closure is made, which ends the read at once.
pub struct RunningRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<RepositoryReading>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningRead").field("result", &self.result).finish_non_exhaustive()
    }
}

/// A branch read that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there, as for [`RunningRead`].
pub struct RunningBranchRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<BranchListing>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningBranchRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningBranchRead").field("result", &self.result).finish_non_exhaustive()
    }
}
