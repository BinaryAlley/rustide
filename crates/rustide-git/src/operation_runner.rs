//! The [`OperationRunner`] trait.

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use async_channel::Receiver;

use crate::{GitOperation, OperationOutcome, OperationProgress};

/// Runs operations in repositories. [`crate::GitProgram`] does it with the installed Git.
pub trait OperationRunner: fmt::Debug + Send + Sync {
    /// Starts `operation` in the repository whose top folder is `top_folder` and returns at once. Whoever calls it never has two operations running
    /// (GITBASE-030).
    fn start_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation;

    /// Starts `operation`, which the user confirmed after a question, such as staging files that still hold conflict markers (GITCONFLICT-021). Runners that
    /// do not tell the two apart do what [`OperationRunner::start_operation`] does.
    fn start_confirmed_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation {
        self.start_operation(top_folder, operation)
    }

    /// Returns the folder from which the operations take the hooks of the repository whose top folder is `top_folder`, whether it is there or not
    /// (GITBASE-101). This can start a program and wait for it, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why nobody can say where the hooks lie.
    fn hooks_folder(&self, top_folder: &Path) -> Result<PathBuf, String>;

    /// Returns a runner that does the same, only that its operations take the hooks from `folder`, whatever the configuration says by then (GITBASE-101).
    fn with_hooks_from(&self, folder: &Path) -> Arc<dyn OperationRunner>;
}

/// An operation that was started. Unlike a read it goes on when this is dropped, because nothing may be ended halfway (GITBASE-095).
pub struct RunningOperation {
    /// Where the one outcome arrives. It closes without one when the operation could not be followed to its end.
    pub outcome: Receiver<OperationOutcome>,
    /// Asks the operation to stop, or `None` when it cannot be stopped (GITBASE-032). The outcome still arrives, and it can be another one than
    /// [`OperationOutcome::Cancelled`] when the operation had ended before.
    pub canceller: Option<Box<dyn FnOnce() + Send>>,
    /// Where Git's progress arrives while the operation runs (GITBASE-031). It closes when the operation ends.
    pub progress: Receiver<OperationProgress>,
    /// Whether the operation can be stopped right now, for an operation whose later parts write files and cannot be stopped (GITBASE-032).
    pub is_cancellable: Option<Arc<AtomicBool>>,
}

impl fmt::Debug for RunningOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunningOperation")
            .field("outcome", &self.outcome)
            .field("can_cancel", &self.canceller.is_some())
            .field("progress", &self.progress)
            .field("is_cancellable", &self.is_cancellable.is_some())
            .finish_non_exhaustive()
    }
}
